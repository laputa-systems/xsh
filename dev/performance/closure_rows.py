"""Measure the short-command closure under each prepared-cache state.

Every sample applies its row's cache policy at the launch call, checks the
exact output against the closure oracle, and proves the cache state from the
cache directory before and after the run and from the runtime's own receipt
(XSH_PREPARED_CACHE_RECEIPT); an executable that writes no receipt is recorded
as proven by the directory alone. Raw samples keep wall time, CPU,
peak RSS of the single XSH process, user instructions when the kernel allows
counting, the pair, executable digest, revision, profile, target and host load.
"""

import argparse
import ctypes
from dataclasses import dataclass
import enum
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import signal
import subprocess
import tempfile
import time

from dev.performance import closure_fixture, core_bench, fresh_source

ROOT = Path(__file__).resolve().parents[2]
VARIANTS = ('static', 'dynamic')
ROWS = ('off', 'miss', 'hit', 'edited', 'comment')
ENTRY_SUFFIX = '.xshprep'
RECEIPT_ENV = 'XSH_PREPARED_CACHE_RECEIPT'
TEMPORARY_SUFFIX = '.tmp'
RSS_SCOPE = 'single XSH process: wait4 ru_maxrss of the measured child, which starts no children'
CPU_SCOPE = 'user plus system time of the measured child from wait4'
INSTRUCTION_SCOPE = 'user-mode instructions of the measured child and its threads, counted from exec to exit'


class State(enum.Enum):
    DISABLED = 'disabled'
    STORED = 'stored'
    REUSED = 'reused'
    UNSTORED = 'unstored'


EXPECTED = {'off': State.DISABLED, 'miss': State.STORED, 'hit': State.REUSED,
            'edited': State.STORED, 'comment': State.STORED}
EDITS = {'edited': closure_fixture.Edit.VALUE, 'comment': closure_fixture.Edit.COMMENT}


class SampleRejected(ValueError):
    pass


@dataclass(frozen=True)
class FileIdentity:
    inode: int
    size: int
    mtime_ns: int


type Snapshot = dict[str, FileIdentity]


def snapshot(directory: Path | None) -> Snapshot:
    if directory is None or not directory.exists():
        return {}
    result = {}
    for entry in os.scandir(directory):
        info = entry.stat(follow_symlinks=False)
        result[entry.name] = FileIdentity(info.st_ino, info.st_size, info.st_mtime_ns)
    return result


def observed_state(row: str, before: Snapshot, after: Snapshot, default_before: Snapshot,
                   default_after: Snapshot) -> State:
    if default_before or default_after:
        raise SampleRejected(f'{row}: the run wrote the default cache location: {sorted(default_after)}')
    leftovers = sorted(name for name in after if name.endswith(TEMPORARY_SUFFIX))
    if leftovers:
        raise SampleRejected(f'{row}: unpublished temporary files remain: {leftovers}')
    images_before = {name: value for name, value in before.items() if name.endswith(ENTRY_SUFFIX)}
    images_after = {name: value for name, value in after.items() if name.endswith(ENTRY_SUFFIX)}
    removed = sorted(images_before.keys() - images_after.keys())
    if removed:
        raise SampleRejected(f'{row}: prepared entries disappeared: {removed}')
    if any(images_after[name] != images_before.get(name) for name in images_after):
        return State.STORED
    if images_before:
        return State.REUSED
    return State.DISABLED if row == 'off' else State.UNSTORED


def read_receipt(path: Path) -> dict | None:
    """The one receipt line the measured process appended, or None when the executable writes none."""
    try:
        lines = path.read_text().splitlines()
    except FileNotFoundError:
        return None
    if len(lines) != 1:
        raise SampleRejected(f'expected one runtime receipt, found {len(lines)}')
    return json.loads(lines[0])


def receipt_state(row: str, receipt: dict) -> State:
    if receipt.get('receipt') != 'xsh-prepared-cache' or receipt.get('version') != 1:
        raise SampleRejected(f'{row}: unknown runtime receipt {receipt}')
    policy = 'off' if row == 'off' else 'directory'
    if receipt['policy'] != policy:
        raise SampleRejected(f'{row}: runtime receipt policy {receipt["policy"]}, expected {policy}')
    entry, modules = receipt['entry'], receipt['modules']
    if entry['lookup'] == 'rejected' or modules['rejected']:
        raise SampleRejected(f'{row}: runtime receipt reports a rejected prepared entry: {receipt}')
    if entry['store'] == 'store_failed' or modules['store_failed']:
        raise SampleRejected(f'{row}: runtime receipt reports a failed store: {receipt}')
    if entry['store'] == 'stored' or modules['stored']:
        return State.STORED
    loads = sum(modules[name] for name in ('disabled', 'hit', 'hit_checked', 'miss', 'rejected'))
    if entry['lookup'] == 'disabled' and modules['disabled'] == loads:
        return State.DISABLED
    if entry['lookup'] == 'hit' and modules['hit'] + modules['hit_checked'] == loads:
        return State.REUSED
    return State.UNSTORED


def effective_state(row: str, observed: State, receipt: State | None) -> State:
    if receipt is not None and receipt is not observed:
        raise SampleRejected(f'{row}: runtime receipt {receipt.value} contradicts the cache directory ({observed.value})')
    if observed is not EXPECTED[row]:
        raise SampleRejected(f'{row}: expected {EXPECTED[row].value} but the cache directory shows {observed.value}')
    return observed


def check_preconditions(row: str, before: Snapshot) -> None:
    images = [name for name in before if name.endswith(ENTRY_SUFFIX)]
    if row in ('off', 'miss') and before:
        raise SampleRejected(f'{row}: the cache directory was not empty before the run')
    if row in ('hit', 'edited', 'comment') and not images:
        raise SampleRejected(f'{row}: no primed prepared entry before the run')


def check_output(label: str, status: int, stdout: bytes, stderr: bytes, expected: bytes) -> None:
    problems = []
    if status != 0:
        problems.append(f'exit {status}')
    if stdout != expected:
        expected_lines, actual_lines = expected.splitlines(), stdout.splitlines()
        missing = len(expected_lines) - len(actual_lines)
        first = next((index for index, (want, got) in enumerate(zip(expected_lines, actual_lines)) if want != got), None)
        if first is not None:
            problems.append(f'record {first} differs: expected {expected_lines[first]!r}, got {actual_lines[first]!r}')
        if missing:
            problems.append(f'{abs(missing)} records {"missing" if missing > 0 else "extra"}')
        if first is None and not missing:
            problems.append('stdout bytes differ')
    if stderr:
        problems.append(f'stderr {stderr[:200]!r}')
    if problems:
        raise SampleRejected(f'{label}: observation differs from the closure oracle: {"; ".join(problems)}')


class _Attributes(ctypes.Structure):
    _fields_ = [('type', ctypes.c_uint32), ('size', ctypes.c_uint32), ('config', ctypes.c_uint64),
                ('sample_period', ctypes.c_uint64), ('sample_type', ctypes.c_uint64),
                ('read_format', ctypes.c_uint64), ('flags', ctypes.c_uint64), ('wakeup_events', ctypes.c_uint32),
                ('bp_type', ctypes.c_uint32), ('config1', ctypes.c_uint64)]


_PERF_EVENT_OPEN = {'x86_64': 298, 'aarch64': 241}
_FLAGS = (1 << 0) | (1 << 1) | (1 << 5) | (1 << 6) | (1 << 12)


def _open_instruction_counter() -> int | None:
    number = _PERF_EVENT_OPEN.get(platform.machine())
    if number is None:
        return None
    attributes = _Attributes(type=0, size=ctypes.sizeof(_Attributes), config=1, flags=_FLAGS)
    libc = ctypes.CDLL(None, use_errno=True)
    descriptor = libc.syscall(number, ctypes.byref(attributes), 0, -1, -1, 8)
    return descriptor if descriptor >= 0 else None


@dataclass(frozen=True)
class Launch:
    status: int
    stdout: bytes
    stderr: bytes
    wall: float
    cpu: float
    max_rss_bytes: int
    instructions: int | None


def launch(argv: list[str], cwd: Path, env: dict[str, str], *, timeout: float) -> Launch:
    with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        counter = _open_instruction_counter()
        process = None
        try:
            started = time.monotonic()
            process = subprocess.Popen(argv, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr,
                                       start_new_session=True)
            deadline = started + timeout
            while True:
                pid, status, usage = os.wait4(process.pid, os.WNOHANG)
                if pid:
                    break
                if time.monotonic() > deadline:
                    os.killpg(process.pid, signal.SIGKILL)
                    os.wait4(process.pid, 0)
                    process.returncode = -signal.SIGKILL
                    raise SampleRejected(f'{argv[1]}: exceeded {timeout} seconds')
                time.sleep(0.001)
            wall = time.monotonic() - started
            process.returncode = os.waitstatus_to_exitcode(status)
            instructions = int.from_bytes(os.read(counter, 8), 'little') if counter is not None else None
        finally:
            if counter is not None:
                os.close(counter)
            if process is not None and process.returncode is None:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()
        stdout.seek(0)
        stderr.seek(0)
        return Launch(process.returncode, stdout.read(), stderr.read(), wall, usage.ru_utime + usage.ru_stime,
                      usage.ru_maxrss * 1024, instructions)


@dataclass(frozen=True)
class Arm:
    name: str
    xsh: Path
    revision: str


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        while chunk := stream.read(1 << 20):
            digest.update(chunk)
    return digest.hexdigest()


def environment(policy: Path | None, default_root: Path) -> dict[str, str]:
    base = {name: value for name, value in os.environ.items() if name not in ('XSH_PREPARED_CACHE', 'XSH_MODULE_PATH')}
    base['XDG_CACHE_HOME'] = str(default_root)
    if policy is None:
        return fresh_source.child_environment(base)
    if not policy.is_absolute():
        raise ValueError(f'cache rows need an absolute cache directory: {policy}')
    return {**base, 'XSH_PREPARED_CACHE': str(policy)}


def directory_bytes(directory: Path | None) -> int:
    return sum(identity.size for identity in snapshot(directory).values())


class Runner:
    def __init__(self, spec: closure_fixture.Spec, arms: list[Arm], scratch: Path, *, timeout: float,
                 window_lock: Path | None):
        self.spec = spec
        self.arms = arms
        self.scratch = scratch
        self.timeout = timeout
        self.window_lock = window_lock
        self.stable = scratch / 'fixture'
        self.edited = scratch / 'edited-fixture'
        self.default_root = scratch / 'default-cache-home'
        self.receipts = scratch / 'receipts'
        self.primed: dict[tuple[str, str], Path] = {}
        self.digests = {arm.name: sha256(arm.xsh) for arm in arms}
        closure_fixture.generate(self.stable, spec)
        closure_fixture.generate(self.edited, spec)
        self.default_root.mkdir(mode=0o700)
        self.receipts.mkdir(mode=0o700)

    def command(self, arm: Arm, variant: str, root: Path) -> list[str]:
        if variant == 'static':
            return [str(arm.xsh), str(root / closure_fixture.STATIC_ENTRY), *closure_fixture.static_arguments(self.spec)]
        return [str(arm.xsh), str(root / closure_fixture.DYNAMIC_ENTRY), *closure_fixture.dynamic_arguments(self.spec)]

    def expected(self, variant: str, edit: closure_fixture.Edit) -> bytes:
        if variant == 'static':
            return closure_fixture.static_expected(self.spec, edit)
        return closure_fixture.dynamic_expected(self.spec, edit)

    def fresh_cache(self, label: str) -> Path:
        return Path(tempfile.mkdtemp(prefix=f'{label}-', dir=self.scratch)).resolve()

    def run(self, arm: Arm, variant: str, row: str, root: Path, cache: Path | None,
            edit: closure_fixture.Edit) -> tuple[Launch, State, dict | None, Snapshot, Snapshot]:
        label = f'{arm.name}/{variant}/{row}'
        before = snapshot(cache)
        default_before = snapshot(self.default_root)
        receipt_path = self.receipts / f'{label.replace("/", "-")}.jsonl'
        receipt_path.unlink(missing_ok=True)
        with core_bench.window(self.window_lock):
            result = launch(self.command(arm, variant, root), root,
                            {**environment(cache, self.default_root), RECEIPT_ENV: str(receipt_path)},
                            timeout=self.timeout)
        after = snapshot(cache)
        check_output(label, result.status, result.stdout, result.stderr, self.expected(variant, edit))
        state = observed_state(row, before, after, default_before, snapshot(self.default_root))
        receipt = read_receipt(receipt_path)
        return result, state, receipt, before, after

    def prime(self, arm: Arm, variant: str, root: Path, cache: Path, edit: closure_fixture.Edit) -> None:
        _, state, _, _, _ = self.run(arm, variant, 'miss', root, cache, edit)
        if state is not State.STORED:
            raise SampleRejected(f'{arm.name}/{variant}: priming stored no prepared entry ({state.value})')

    def sample(self, arm: Arm, variant: str, row: str, pair: str) -> dict[str, object]:
        root = self.stable
        edit = closure_fixture.Edit.NONE
        cache: Path | None
        if row == 'off':
            cache = None
        elif row == 'miss':
            cache = self.fresh_cache(f'{pair}-{arm.name}')
        elif row == 'hit':
            key = (arm.name, variant)
            if key not in self.primed:
                self.primed[key] = self.fresh_cache(f'primed-{arm.name}-{variant}')
                self.prime(arm, variant, root, self.primed[key], edit)
            cache = self.primed[key]
        else:
            root = self.edited
            cache = self.fresh_cache(f'{pair}-{arm.name}')
            closure_fixture.apply_edit(root, self.spec, closure_fixture.Edit.NONE)
            self.prime(arm, variant, root, cache, edit)
            edit = EDITS[row]
            closure_fixture.apply_edit(root, self.spec, edit)
        check_preconditions(row, snapshot(cache))
        load = os.getloadavg()
        result, observed, receipt, before, after = self.run(arm, variant, row, root, cache, edit)
        receipted = None if receipt is None else receipt_state(row, receipt)
        state = effective_state(row, observed, receipted)
        record = {
            'pair': pair, 'arm': arm.name, 'variant': variant, 'row': row,
            'executable': str(arm.xsh), 'executable_sha256': self.digests[arm.name], 'revision': arm.revision,
            'status': result.status, 'oracle': 'passed',
            'wall_seconds': result.wall, 'cpu_seconds': result.cpu, 'peak_rss_bytes': result.max_rss_bytes,
            'user_instructions': result.instructions,
            'cache': {'policy': 'off' if cache is None else 'explicit absolute directory',
                      'observed': observed.value, 'receipt': receipt,
                      'receipt_state': None if receipted is None else receipted.value,
                      'evidence': 'directory and runtime receipt' if receipt is not None else
                                  'directory only: the executable wrote no runtime receipt',
                      'effective': state.value,
                      'entries_before': len(before), 'entries_after': len(after),
                      'bytes_after': directory_bytes(cache)},
            'host_load': list(load),
        }
        if row in EDITS:
            closure_fixture.apply_edit(root, self.spec, closure_fixture.Edit.NONE)
        if row in ('miss', 'edited', 'comment'):
            shutil.rmtree(cache)
        return record

    def measure(self, repeats: int, variants: tuple[str, ...], rows: tuple[str, ...]) -> list[dict[str, object]]:
        cells = [(variant, row) for variant in variants for row in rows]
        samples = []
        for index in range(repeats):
            ordered = cells if index % 2 == 0 else cells[::-1]
            for variant, row in ordered:
                arms = self.arms if (index + cells.index((variant, row))) % 2 == 0 else self.arms[::-1]
                pair = f'{variant}-{row}-{index}'
                for order, arm in enumerate(arms):
                    record = self.sample(arm, variant, row, pair)
                    record['order'] = order
                    samples.append(record)
        if any(sha256(arm.xsh) != self.digests[arm.name] for arm in self.arms):
            raise ValueError('an executable changed during the window')
        return samples


def balanced(samples: list[dict[str, object]], arms: list[Arm]) -> bool:
    if len(arms) < 2:
        return True
    first = {}
    for record in samples:
        if record['order'] == 0:
            first.setdefault((record['variant'], record['row']), []).append(record['arm'])
    return all(names.count(arms[0].name) == names.count(arms[1].name) for names in first.values())


def summarize(samples: list[dict[str, object]]) -> dict[str, object]:
    groups: dict[tuple[str, str, str], list[dict[str, object]]] = {}
    for record in samples:
        groups.setdefault((record['arm'], record['variant'], record['row']), []).append(record)
    summary = {}
    for (arm, variant, row), records in groups.items():
        metrics = {'wall_seconds': [record['wall_seconds'] for record in records],
                   'cpu_seconds': [record['cpu_seconds'] for record in records],
                   'peak_rss_bytes': [record['peak_rss_bytes'] for record in records],
                   'cache_bytes_after': [record['cache']['bytes_after'] for record in records]}
        instructions = [record['user_instructions'] for record in records]
        if all(value is not None for value in instructions):
            metrics['user_instructions'] = instructions
        summary[f'{arm}/{variant}/{row}'] = {
            'samples': len(records), 'effective_cache_state': records[0]['cache']['effective'],
            'receipted_samples': sum(record['cache']['receipt'] is not None for record in records),
            **{name: core_bench.describe(values) for name, values in metrics.items()}}
    return summary


def readiness() -> dict[str, object] | None:
    command = shutil.which('perf-gate-ready')
    if command is None:
        return None
    done = subprocess.run([command], capture_output=True, text=True, timeout=120)
    return {'exit_code': done.returncode, 'output': (done.stdout + done.stderr)[-2000:]}


def arm(text: str, label: str) -> Arm:
    path, separator, revision = text.rpartition('@')
    if not separator or not path or not revision:
        raise argparse.ArgumentTypeError(f'{label}: expected PATH@REVISION')
    return Arm(label, Path(path).resolve(), revision)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0], epilog=
        'Example: python3 -B -m dev.performance.closure_rows --baseline target/xsh@REV --profile verification '
        '--target x86_64-unknown-linux-musl --json closure.json. ' + core_bench.INTERRUPT_HELP)
    parser.add_argument('--baseline', required=True, type=lambda text: arm(text, 'baseline'), help='XSH executable PATH@REVISION')
    parser.add_argument('--candidate', type=lambda text: arm(text, 'candidate'), help='XSH executable PATH@REVISION')
    parser.add_argument('--profile', required=True, help='build profile of both executables')
    parser.add_argument('--target', required=True, help='target triple of both executables')
    parser.add_argument('--repeats', type=int, default=6)
    parser.add_argument('--variant', action='append', choices=VARIANTS)
    parser.add_argument('--row', action='append', choices=ROWS)
    parser.add_argument('--helpers', type=int, default=closure_fixture.Spec.helpers)
    parser.add_argument('--timeout', type=float, default=600)
    parser.add_argument('--json', type=Path)
    parser.add_argument('--window-lock', type=Path, help='serialize each measured child with this lock')
    args = parser.parse_args(argv)
    if args.repeats < 1:
        parser.error('--repeats must be positive')
    arms = [args.baseline] + ([args.candidate] if args.candidate else [])
    if len(arms) == 2 and args.repeats % 2:
        parser.error('a baseline and candidate need an even --repeats to balance their order')
    spec = closure_fixture.Spec(helpers=args.helpers)
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    host_before = readiness()
    with tempfile.TemporaryDirectory(dir=scratch, prefix='closure-rows-') as temporary:
        runner = Runner(spec, arms, Path(temporary).resolve(), timeout=args.timeout, window_lock=args.window_lock)
        samples = runner.measure(args.repeats, tuple(args.variant or VARIANTS), tuple(args.row or ROWS))
    if not balanced(samples, arms):
        raise ValueError('baseline and candidate order is unbalanced')
    for record in samples:
        record.update(profile=args.profile, target=args.target)
    result = {
        'spec': {'seed': spec.seed, 'helpers': spec.helpers, 'plugin_helpers': spec.plugin_helpers,
                 'command': spec.command_name, 'argument': spec.argument, 'edited_leaf': closure_fixture.edited_leaf(spec)},
        'identity': {'arms': [{'name': item.name, 'executable': str(item.xsh), 'sha256': runner.digests[item.name],
                               'revision': item.revision} for item in arms],
                     'profile': args.profile, 'target': args.target, 'host': platform.node(),
                     'cpus': len(os.sched_getaffinity(0)), 'python': platform.python_version()},
        'scopes': {'rss': RSS_SCOPE, 'cpu': CPU_SCOPE, 'instructions': INSTRUCTION_SCOPE},
        'host_readiness': {'before': host_before, 'after': readiness()},
        'samples': samples,
        'summary': summarize(samples),
    }
    if args.json:
        core_bench.write_json(args.json, result)
    for name, row in result['summary'].items():
        line = f"{name}: {row['effective_cache_state']} (receipts {row['receipted_samples']}/{row['samples']}); CPU {row['cpu_seconds']['median']:.4f} s"
        if 'user_instructions' in row:
            line += f"; instructions:u {row['user_instructions']['median']:.6g}"
        line += f"; RSS {row['peak_rss_bytes']['median'] / 1048576:.1f} MiB; cache {row['cache_bytes_after']['median']} B"
        print(line)
    return 0


if __name__ == '__main__':
    raise SystemExit(core_bench.cli(main))
