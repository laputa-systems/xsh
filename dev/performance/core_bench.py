"""Time the core command workloads against their correctness oracles.

Each round runs every selected case once, alternating the order between
rounds. Each run must meet the shared output, status, timeout and working-directory oracle.
"""

import argparse
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from dataclasses import dataclass
import fcntl
import json
from pathlib import Path
import os
import resource
import signal
import shutil
import sys
import statistics
import subprocess
import tempfile
import time

from bench.consolidation.fixtures import matches_expected, snapshot
from dev.performance.core_cases import prepare_case
from dev.performance import fresh_source, owned_containers as owned
from dev.performance.workloads import Workload


ROOT = Path(__file__).resolve().parents[2]
FAMILIES = ('wc', 'sort', 'awk', 'traversal', 'json')
SHAPES = ('small', 'medium', 'large')
CASES = tuple(f'core-{family}-{shape}' for family in FAMILIES for shape in SHAPES)
INTERRUPT_HELP = ('Ctrl-C cancels the run and cleans temporary work; a second Ctrl-C forces exit. '
                  'SIGINT exits 130; other handled signals exit 128 plus the signal number.')
_starting = False
_pending_signal: int | None = None
_stopping = False


@dataclass(frozen=True)
class Sample:
    wall: float
    cpu: float
    cycles: int | None


def describe(values):
    return {'median': statistics.median(values), 'min': min(values), 'max': max(values)}


def evaluate(samples):
    if not samples:
        raise ValueError('no cases measured')
    counts = {len(rows) for rows in samples.values()}
    if len(counts) != 1 or 0 in counts:
        raise ValueError('every case needs the same nonzero sample count')
    cycles = [row.cycles for rows in samples.values() for row in rows]
    if any(value is None for value in cycles) and not all(value is None for value in cycles):
        raise ValueError('incomplete cycle measurements')
    results = {}
    for name, rows in samples.items():
        result = {'wall': describe([row.wall for row in rows]), 'cpu': describe([row.cpu for row in rows])}
        if cycles[0] is not None:
            result['cycles'] = describe([row.cycles for row in rows])
        results[name] = result
    return {'samples': counts.pop(), 'cycles': cycles[0] is not None, 'cases': results}


def measure(xsh, workload, directory, *, timeout=60, window_lock=None):
    initial = snapshot(directory)
    with window(window_lock):
        sample, done = execute(xsh, workload, directory, timeout)
    effects = initial != snapshot(directory)
    if not matches_expected(status=done.returncode, stdout=done.stdout, stderr=done.stderr, timed_out=False,
                            effects=effects, expected=workload.expected_stdout):
        differences = []
        if done.returncode != 0:
            differences.append(f'exit {done.returncode}')
        if done.stdout != workload.expected_stdout:
            differences.append('stdout differs')
        if done.stderr:
            differences.append(f'stderr {done.stderr[:200]!r}')
        if effects:
            differences.append('working directory changed')
        raise ValueError(f'{workload.name}: observation differs from the oracle: {", ".join(differences)}')
    return sample


def execute(xsh, workload, directory, timeout):
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    started = time.monotonic()
    global _starting, _pending_signal
    _starting = True
    try:
        process = subprocess.Popen(workload.argv(xsh), cwd=directory, stdout=subprocess.PIPE,
                                   stderr=subprocess.PIPE, start_new_session=True)
    except BaseException:
        _starting = False
        if _pending_signal is not None:
            raise owned.SignalReceived(_pending_signal)
        raise
    try:
        _starting = False
        if _pending_signal is not None:
            raise owned.SignalReceived(_pending_signal)
        stdout, stderr = process.communicate(timeout=timeout)
    except BaseException as exc:
        with owned.cleanup_window():
            cleanup = owned.terminate_process_group(process)
        if process.stdout is not None:
            process.stdout.close()
        if process.stderr is not None:
            process.stderr.close()
        if not cleanup['resolved']:
            raise RuntimeError(f'{workload.name}: process cleanup failed') from exc
        if isinstance(exc, subprocess.TimeoutExpired):
            raise ValueError(f'{workload.name}: timeout violates the oracle') from exc
        raise
    done = subprocess.CompletedProcess(process.args, process.returncode, stdout, stderr)
    wall = time.monotonic() - started
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime
    return Sample(wall, cpu, None), done


def run(xsh, cases, repeats):
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch, prefix='core-bench-') as temp:
        fixtures = Path(temp).resolve()
        workloads = {name: prepare_case(name, fixtures=fixtures) for name in cases}
        for workload in workloads.values():
            measure(xsh, workload, fixtures / workload.name)
        samples = {name: [] for name in cases}
        for index in range(repeats):
            for name in (cases if index % 2 == 0 else tuple(reversed(cases))):
                samples[name].append(measure(xsh, workloads[name], fixtures / name))
    return evaluate(samples)


@dataclass(frozen=True)
class Command:
    name: str
    expected_stdout: bytes
    arguments: tuple[str, ...]

    def argv(self, _binary):
        return self.arguments


def comparators(case: Workload, xsh: str) -> dict[str, Command]:
    family = case.name.split('-')[1]
    if family not in ('wc', 'sort', 'awk'):
        raise ValueError(f'{case.name}: comparators only support wc, sort and awk')
    executable = shutil.which(family)
    if executable is None:
        raise ValueError(f'{family}: native comparator is unavailable')
    native_args = ('-l', *case.arguments[1:]) if family == 'wc' else case.arguments
    commands = {
        'xsh': Command(case.name, case.expected_stdout, tuple(case.argv(xsh))),
        'native': Command(case.name, case.expected_stdout, (executable, *native_args)),
        'python': Command(case.name, case.expected_stdout,
                          (sys.executable, '-B', str(ROOT / 'dev/performance/core_reference.py'), family, case.arguments[-1])),
    }
    if family == 'awk':
        direct_script = ROOT / 'dev/performance/fixtures/core-cases/direct-aggregate.xsh'
        commands['xsh_direct'] = Command(case.name, case.expected_stdout,
                                         (xsh, str(direct_script), '--', case.arguments[-1]))
    return commands


def native_identity(executable: str, family: str, window_lock: Path | None = None) -> str:
    resolved = str(Path(executable).resolve())
    if family != 'awk':
        return resolved
    for arguments in (('--version',), ('-W', 'version')):
        try:
            with window(window_lock):
                _, probe = execute('', Command('native-version', b'', (executable, *arguments)), Path.cwd(), timeout=5)
        except ValueError:
            continue
        output = (probe.stdout + probe.stderr).decode('utf-8', errors='replace')
        lines = [line.strip() for line in output.splitlines() if line.strip()]
        busybox = next((line for line in lines if 'BusyBox v' in line), '')
        if busybox:
            return f'{busybox} awk applet'
        identity = next((line for line in lines if any(signature in line for signature in ('GNU Awk ', 'mawk '))), '')
        if not identity:
            identity = next((line for line in lines if not line.lower().startswith(('awk:', 'usage:'))), '')
        if probe.returncode == 0 and identity:
            return identity
    return resolved


def run_comparators(xsh: str, cases: tuple[str, ...], repeats: int, source_root: Path = ROOT,
                    on_result: Callable[[dict[str, object]], None] | None = None,
                    window_lock: Path | None = None) -> dict[str, object]:
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    result = {}
    with tempfile.TemporaryDirectory(dir=scratch, prefix='core-comparators-') as temp:
        fixtures = Path(temp).resolve()
        for name in cases:
            case = prepare_case(name, fixtures=fixtures, source_root=source_root)
            commands = comparators(case, xsh)
            directory = fixtures / name
            first = {key: measure(xsh, command, directory, window_lock=window_lock) for key, command in commands.items()}
            samples = {key: [] for key in commands}
            for index in range(repeats):
                keys = list(commands)
                keys = keys[index % len(keys):] + keys[:index % len(keys)]
                if index % 2:
                    keys.reverse()
                for key in keys:
                    samples[key].append(measure(xsh, commands[key], directory, window_lock=window_lock))
            ratios = {key: {metric: describe([getattr(xsh_row, metric) / getattr(other, metric)
                for xsh_row, other in zip(samples['xsh'], rows, strict=True)]) for metric in ('wall', 'cpu')}
                for key, rows in samples.items() if key != 'xsh'}
            row = {
                'commands': {key: list(command.arguments) for key, command in commands.items()},
                'executables': {key: str(Path(command.arguments[0]).resolve()) for key, command in commands.items()},
                'native_identity': native_identity(commands['native'].arguments[0], case.name.split('-')[1], window_lock),
                'python_version': sys.version,
                'environment': {name: os.environ.get(name) for name in ('LC_ALL', 'LC_CTYPE', 'LANG')},
                'first': {key: {'wall': row.wall, 'cpu': row.cpu} for key, row in first.items()},
                'samples': {key: [{'wall': row.wall, 'cpu': row.cpu} for row in rows] for key, rows in samples.items()},
                'summary': {key: {'wall': describe([row.wall for row in rows]),
                                  'cpu': describe([row.cpu for row in rows])} for key, rows in samples.items()},
                'xsh_to_comparator_ratio': ratios,
            }
            if 'xsh_direct' in samples:
                row['xsh_direct_to_python_ratio'] = {
                    metric: describe([getattr(direct, metric) / getattr(python, metric)
                        for direct, python in zip(samples['xsh_direct'], samples['python'], strict=True)])
                    for metric in ('wall', 'cpu')}
            result[name] = row
            if on_result is not None:
                on_result(result)
    return result


def available_cpus(cpu: int) -> set[int]:
    if not hasattr(os, 'sched_getaffinity'):
        raise ValueError('the performance driver requires Linux CPU affinity')
    available = os.sched_getaffinity(0)
    if cpu not in available:
        raise ValueError(f'CPU {cpu} is outside the available affinity mask')
    return available


@contextmanager
def pin_cpu(cpu: int | None) -> Iterator[None]:
    if cpu is None:
        yield
        return
    previous = available_cpus(cpu)
    try:
        os.sched_setaffinity(0, {cpu})
        yield
    finally:
        os.sched_setaffinity(0, previous)


@contextmanager
def window(path: Path | None) -> Iterator[None]:
    if path is None:
        yield
    else:
        with path.open('a') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            try:
                yield
            finally:
                fcntl.flock(lock, fcntl.LOCK_UN)


def write_json(path: Path, value: object) -> None:
    data = json.dumps(value, indent=2) + '\n'
    with tempfile.NamedTemporaryFile(mode='w', dir=path.parent, prefix=f'.{path.name}.', delete=False) as target:
        temporary = Path(target.name)
        try:
            target.write(data)
            target.flush()
            os.replace(temporary, path)
        finally:
            temporary.unlink(missing_ok=True)


def main(argv: list[str] | None = None) -> int:
    os.environ.update(fresh_source.ENVIRONMENT)
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0], epilog=
        'Example: python3 -m dev.performance.core_bench --xsh target/xsh --comparators --case core-wc-small. ' + INTERRUPT_HELP)
    parser.add_argument('--xsh', required=True, type=Path)
    parser.add_argument('--case', action='append', choices=CASES)
    parser.add_argument('--repeats', type=int, default=7)
    parser.add_argument('--json', type=Path)
    parser.add_argument('--source-root', type=Path, help='source checkout for comparator runs')
    parser.add_argument('--window-lock', type=Path, help='serialize each measured child with this lock')
    parser.add_argument('--comparators', action='store_true', help='compare XSH with native and Python core text commands')
    args = parser.parse_args(argv)
    if args.repeats < 1:
        parser.error('--repeats must be positive')
    cases = tuple(args.case or (tuple(f'core-{family}-{shape}' for family in ('wc', 'sort', 'awk') for shape in SHAPES) if args.comparators else CASES))
    if args.comparators:
        if args.json:
            write_json(args.json, {})
        result = run_comparators(str(args.xsh.resolve()), cases, args.repeats, (args.source_root or ROOT).resolve(),
                                 (lambda value: write_json(args.json, value)) if args.json else None, args.window_lock)
        print(json.dumps(result, indent=2))
        return 0
    if args.source_root or args.window_lock:
        parser.error('--source-root and --window-lock require --comparators')
    result = run(str(args.xsh.resolve()), cases, args.repeats)
    print(f"{result['samples']} interleaved rounds; every run matched its oracle")
    for name, row in result['cases'].items():
        wall, cpu = row['wall'], row['cpu']
        line = (f"{name}: wall {wall['median']:.4f} [{wall['min']:.4f}, {wall['max']:.4f}] s; "
                f"CPU {cpu['median']:.4f} [{cpu['min']:.4f}, {cpu['max']:.4f}] s")
        if 'cycles' in row:
            cycles = row['cycles']
            line += f"; cycles:u {cycles['median']:.4g} [{cycles['min']:.4g}, {cycles['max']:.4g}]"
        print(line)
    if args.json:
        write_json(args.json, result)
    return 0


def cli(entry: Callable[[], int]) -> int:
    global _starting, _pending_signal, _stopping
    _starting = False
    _pending_signal = None
    _stopping = False
    previous = {}
    def cancel(signum: int, _frame: object) -> None:
        global _pending_signal, _stopping
        if _stopping:
            signal.signal(signum, signal.SIG_DFL)
            os.kill(os.getpid(), signum)
            return
        _stopping = True
        if _starting:
            _pending_signal = signum
            return
        raise owned.SignalReceived(signum)
    for signum in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP, signal.SIGQUIT):
        previous[signum] = signal.signal(signum, cancel)
    try:
        return entry()
    except (ValueError, OSError, RuntimeError) as error:
        print(f'measurement failed: {error}', file=sys.stderr)
        return 1
    except owned.SignalReceived as error:
        print('measurement interrupted; temporary work was removed', file=sys.stderr)
        signal.signal(error.signum, signal.SIG_DFL)
        os.kill(os.getpid(), error.signum)
        raise
    finally:
        owned.restore_signal_handlers(previous)


if __name__ == '__main__':
    raise SystemExit(cli(main))
