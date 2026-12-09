"""Run a 16-task graph whose every executed task is a fresh XSH worker process."""

import argparse
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import random
import re
import shlex
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / 'dev/performance/worker_dag'
MOD = 1_000_003
SEED = 48
ITEMS = 8
FUNCTIONS = 6
LEAVES = 8
MIDS = 16
TOPS = 8
SALTS = {'A': 11, 'B': 13}
TASKS = tuple([f'L{i}' for i in range(8)] + [f'P{i}' for i in range(4)]
              + ['Q0', 'Q1', 'F', 'I'])
DEPS = {**{f'L{i}': () for i in range(8)}, 'I': (),
        **{f'P{j}': (f'L{2 * j}', f'L{2 * j + 1}') for j in range(4)},
        'Q0': ('P0', 'P1'), 'Q1': ('P2', 'P3'), 'F': ('Q0', 'Q1')}
MIXED_MISSING = ('L0', 'P0', 'Q0', 'F')


@dataclass(frozen=True)
class Module:
    name: str
    imports: tuple[str, ...]
    constants: tuple[tuple[int, int], ...]
    weight: int


def closure_modules() -> tuple[Module, ...]:
    rng = random.Random(SEED)
    def constants():
        return tuple((rng.randrange(3, 9973), rng.randrange(1, 104729)) for _ in range(FUNCTIONS))
    leaves = [Module(f'leaf{k}', (), constants(), k % 5 + 1) for k in range(LEAVES)]
    mids = [Module(f'mid{m}', (f'leaf{m % LEAVES}', f'leaf{(m * 3 + 1) % LEAVES}'), constants(), m % 5 + 1)
            for m in range(MIDS)]
    tops = [Module(f'top{t}', (f'mid{2 * t}', f'mid{2 * t + 1}'), constants(), t % 5 + 1) for t in range(TOPS)]
    return tuple(leaves + mids + tops)


def module_source(module: Module) -> str:
    uses = ''.join(f'use {name}\n' for name in ('version',) + module.imports)
    functions = ''.join(f'pure f{i}(x: Int) -> Int {{\n  (x * {mul} + {add}) % MOD\n}}\n\n'
                        for i, (mul, add) in enumerate(module.constants))
    chain = ''.join(f'  let a{i + 1} = f{i}(a{i})\n' for i in range(FUNCTIONS))
    if module.imports:
        seed = ' + '.join(f'{name}.apply(x)' for name in module.imports)
        start = f'({seed}) % MOD'
    else:
        start = '(x + version.SALT) % MOD'
    return (f'##! Generated worker-dag closure module {module.name}.\n\n{uses}\n## A step result.\nexport type Cell = {{key: Int, weight: Int, tag: Str}}\n\n'
            f'const MOD = {MOD}\nconst WEIGHT = {module.weight}\n\n{functions}'
            f'pure cell(x: Int) -> Cell {{\n  let a0 = x\n{chain}  Cell(key: a{FUNCTIONS}, weight: x % WEIGHT + 1, tag: "{module.name}")\n}}\n\n'
            f'## Applies this module and its imports to one item.\nexport pure apply(x: Int) -> Int {{\n  let c = cell({start})\n  (c.key * c.weight + c.tag.byte_len()) % MOD\n}}\n')


def closure_source(modules: tuple[Module, ...]) -> str:
    tops = [module.name for module in modules if module.name.startswith('top')]
    uses = ''.join(f'use {name}\n' for name in ['version'] + tops)
    total = ' + '.join(f'{name}.apply(x)' for name in tops)
    return (f'##! Generated worker-dag closure entry.\n\n{uses}\n## The item modulus.\nexport const MOD = {MOD}\n'
            f'## The closure version.\nexport const VERSION = version.VERSION\n\n'
            f'## Applies the whole closure to one item.\nexport pure apply(x: Int) -> Int {{\n  ({total}) % MOD\n}}\n')


def version_source(version: str) -> str:
    return (f'##! Generated worker-dag closure version.\n\n## The version every output names.\n'
            f'export const VERSION = "{version}"\n## The salt this version adds to every leaf.\nexport const SALT = {SALTS[version]}\n')


def write_program(directory: Path, version: str) -> None:
    library = directory / 'lib'
    library.mkdir(parents=True)
    for name in ('driver.xsh', 'worker.xsh'):
        shutil.copyfile(FIXTURES / name, directory / name)
    modules = closure_modules()
    for module in modules:
        (library / f'{module.name}.xsh').write_text(module_source(module))
    (library / 'closure.xsh').write_text(closure_source(modules))
    (library / 'version.xsh').write_text(version_source(version))


def edit_version(directory: Path, version: str) -> None:
    (directory / 'lib/version.xsh').write_text(version_source(version))


def input_items(task: str) -> list[int]:
    rng = random.Random(f'{SEED}:{task}')
    return [rng.randrange(MOD) for _ in range(ITEMS)]


def write_inputs(work: Path) -> None:
    for name in ('inputs', 'outputs', 'receipts', 'traces', 'logs'):
        (work / name).mkdir(parents=True)
    graph = [{'name': task, 'deps': list(DEPS[task]), 'input': f'inputs/{task}.txt' if not DEPS[task] else None}
             for task in TASKS]
    (work / 'graph.json').write_text(json.dumps(graph))
    for task in TASKS:
        if not DEPS[task]:
            (work / f'inputs/{task}.txt').write_text(''.join(f'{item}\n' for item in input_items(task)))


class Oracle:
    """Independent model of every task's output and receipt bytes for one closure version."""

    def __init__(self, version: str):
        self.version = version
        self.modules = {module.name: module for module in closure_modules()}
        self.outputs: dict[str, bytes] = {}
        self.receipts: dict[str, bytes] = {}
        values: dict[str, list[int]] = {}
        for task in TASKS:
            if DEPS[task]:
                inputs = [sum(column) % MOD for column in zip(*(values[dep] for dep in DEPS[task]))]
            else:
                inputs = input_items(task)
            values[task] = [self.apply(x) for x in inputs]
            output = '\n'.join([f'{task} {version}'] + [str(value) for value in values[task]]) + '\n'
            self.outputs[task] = output.encode()
            receipt = {'deps': {dep: sha256(self.receipts[dep]) for dep in DEPS[task]},
                       'input': '' if DEPS[task] else sha256(''.join(f'{x}\n' for x in inputs).encode()),
                       'output': sha256(self.outputs[task]), 'task': task, 'version': version}
            self.receipts[task] = json.dumps(receipt, sort_keys=True, separators=(',', ':')).encode()

    def module(self, name: str, x: int) -> int:
        module = self.modules[name]
        if module.imports:
            value = sum(self.module(child, x) for child in module.imports) % MOD
        else:
            value = (x + SALTS[self.version]) % MOD
        weight = value % module.weight + 1
        for mul, add in module.constants:
            value = (value * mul + add) % MOD
        return (value * weight + len(name)) % MOD

    def apply(self, x: int) -> int:
        return sum(self.module(f'top{t}', x) for t in range(TOPS)) % MOD


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


@dataclass(frozen=True)
class Row:
    name: str
    cache: str
    current: tuple[str, ...]
    edit: bool = False

    @property
    def launched(self) -> tuple[str, ...]:
        return tuple(task for task in TASKS if task not in self.current)

    @property
    def version(self) -> str:
        return 'B' if self.edit else 'A'


ROWS = (Row('source-preparation', 'off', ()),
        Row('empty-shared-cache', 'empty', ()),
        Row('prepared-hit', 'primed', ()),
        Row('application-hit', 'primed', TASKS),
        Row('mixed-application', 'primed', tuple(task for task in TASKS if task not in MIXED_MISSING)),
        Row('edited-import', 'primed', (), edit=True))
ROW_NAMES = {row.name: row for row in ROWS}
IMAGE_SUFFIX = '.xshprep'
MANIFEST_SUFFIX = '.manifest.xshprep'
RECEIPT_ENV = 'XSH_PREPARED_CACHE_RECEIPT'


@dataclass(frozen=True)
class Observed:
    status: int
    stderr: str
    summary: dict
    outputs: dict[str, bytes]
    receipts: dict[str, bytes]
    traces: dict[str, dict]


def observe(work: Path, status: int, stdout: str, stderr: str) -> Observed:
    def files(directory: str, suffix: str) -> dict[str, bytes]:
        return {path.name.removesuffix(suffix): path.read_bytes()
                for path in sorted((work / directory).iterdir()) if path.name.endswith(suffix)}
    try:
        summary = json.loads(stdout)
    except json.JSONDecodeError as error:
        raise ValueError(f'driver summary is not JSON: {stdout!r}') from error
    return Observed(status, stderr, summary, files('outputs', '.txt'), files('receipts', '.json'),
                    {name: json.loads(data) for name, data in files('traces', '.json').items()})


def max_overlap(intervals: list[tuple[int, int]]) -> int:
    events = sorted([(end, 0) for _, end in intervals] + [(start, 1) for start, _ in intervals])
    live = peak = 0
    for _, starting in events:
        live += 1 if starting else -1
        peak = max(peak, live)
    return peak


def verify(observed: Observed, version: str, jobs: int, launched: tuple[str, ...], current: tuple[str, ...],
           require_overlap: bool) -> dict:
    """Check one completed run against the independent model; return its concurrency observations."""
    if observed.status or observed.stderr:
        raise ValueError(f'driver exit {observed.status}: {observed.stderr.strip()}')
    oracle = Oracle(version)
    for task in TASKS:
        if observed.outputs.get(task) != oracle.outputs[task]:
            raise ValueError(f'{task}: output missing or different')
        if observed.receipts.get(task) != oracle.receipts[task]:
            raise ValueError(f'{task}: receipt missing or different')
    extra = (set(observed.outputs) | set(observed.receipts)) - set(TASKS)
    if extra:
        raise ValueError(f'unexpected outputs: {sorted(extra)}')
    launches = observed.summary['launches']
    names = [launch['task'] for launch in launches]
    if len(names) != len(set(names)) or set(names) != set(launched):
        raise ValueError(f'launched {sorted(names)}, expected {sorted(launched)} ({len(launched)} workers)')
    if sorted(observed.summary['current']) != sorted(current):
        raise ValueError(f'current {sorted(observed.summary["current"])}, expected {sorted(current)}')
    if observed.summary['failed'] or observed.summary['blocked'] or any(launch['status'] for launch in launches):
        raise ValueError('a worker failed')
    if set(observed.traces) != set(launched):
        raise ValueError(f'worker traces for {sorted(observed.traces)}, expected {sorted(launched)}')
    return check_schedule(launches, observed.traces, jobs, require_overlap)


def check_schedule(launches: list[dict], traces: dict[str, dict], jobs: int, require_overlap: bool) -> dict:
    by_task = {launch['task']: launch for launch in launches}
    for task, launch in by_task.items():
        trace = traces[task]
        if not launch['spawned'] <= trace['start'] <= trace['end'] <= launch['reaped']:
            raise ValueError(f'{task}: worker ran outside its launch interval')
        for dep in DEPS[task]:
            if dep in by_task and (launch['spawned'] <= by_task[dep]['reaped'] or trace['start'] <= traces[dep]['end']):
                raise ValueError(f'{task} started before its input {dep} finished')
    launched_peak = max_overlap([(launch['spawned'], launch['reaped']) for launch in launches])
    running_peak = max_overlap([(trace['start'], trace['end']) for trace in traces.values()])
    if launched_peak > jobs:
        raise ValueError(f'{launched_peak} workers live at once with jobs {jobs}')
    if require_overlap and running_peak < 2:
        raise ValueError(f'jobs {jobs} never ran two workers at once')
    return {'launched_peak': launched_peak, 'running_peak': running_peak}


def snapshot(directory: Path) -> dict[str, tuple[int, int, int]]:
    if not directory.exists():
        return {}
    return {entry.name: (entry.stat(follow_symlinks=False).st_size, entry.inode(),
                         entry.stat(follow_symlinks=False).st_mtime_ns)
            for entry in os.scandir(directory)}


def images(entries: dict[str, tuple[int, int, int]]) -> dict[str, tuple[int, int, int]]:
    return {name: entry for name, entry in entries.items()
            if name.endswith(IMAGE_SUFFIX) and not name.endswith(MANIFEST_SUFFIX)}


def read_receipts(path: Path) -> list[dict] | None:
    """Every receipt line the driver and its workers appended, or None when the executable writes none."""
    if not path.exists():
        return None
    return [json.loads(line) for line in path.read_text().splitlines()]


def receipt_summary(cache: str, receipts: list[dict], processes: int) -> dict:
    """Check the per-process runtime receipts against the sample's label and summarize their outcomes."""
    if len(receipts) != processes:
        raise ValueError(f'{len(receipts)} runtime receipts for {processes} XSH processes')
    policy = 'off' if cache == 'off' else 'directory'
    entries: dict[str, int] = {}
    for receipt in receipts:
        if receipt.get('receipt') != 'xsh-prepared-cache' or receipt.get('version') != 1:
            raise ValueError(f'unknown runtime receipt {receipt}')
        if receipt['policy'] != policy:
            raise ValueError(f'runtime receipt policy {receipt["policy"]} under the {cache} cache')
        entry = receipt['entry']
        if entry['lookup'] == 'rejected' or entry['store'] == 'store_failed':
            raise ValueError(f'runtime receipt reports {entry["lookup"]} and {entry["store"]}')
        key = f'{entry["lookup"]}/{entry["store"]}'
        entries[key] = entries.get(key, 0) + 1
    stored = entries.get('miss/stored', 0)
    allowed = {'off': {'disabled/none'}, 'empty': {'miss/stored', 'hit/none'}, 'primed': {'hit/none'},
               'edited': {'miss/stored', 'hit/none'}}[cache]
    if set(entries) - allowed or (cache in ('empty', 'edited')) != (stored > 0):
        raise ValueError(f'runtime receipts {entries} contradict the {cache} cache')
    return {'processes': len(receipts), 'entries': dict(sorted(entries.items()))}


def cache_evidence(cache: str, before: dict, after: dict, leaked: dict, receipts: list[dict] | None = None,
                   processes: int = 0) -> dict:
    """Prove the sample's effective cache state from the cache directory and, when the executable writes
    them, from the per-process runtime receipts (XSH-238), which must agree with the label."""
    if leaked:
        raise ValueError(f'a launch wrote the default cache directory: {sorted(leaked)}')
    temporary = [name for name in after if name.endswith('.tmp')]
    if temporary:
        raise ValueError(f'cache keeps partial entries: {temporary}')
    kept = {name: entry for name, entry in after.items() if before.get(name) == entry}
    if len(kept) != len(before):
        raise ValueError('a prepared entry was replaced or removed')
    added = sorted(images(after).keys() - before.keys())
    expected = {'off': (0, 0), 'empty': (0, 2), 'primed': (2, 0), 'edited': (2, 1)}[cache]
    if (len(images(before)), len(added)) != expected:
        raise ValueError(f'{cache} cache: {len(images(before))} images before and {len(added)} added, '
                         f'expected {expected[0]} and {expected[1]}')
    return {'state': cache, 'images_before': len(images(before)), 'images_added': added,
            'bytes_after': sum(size for size, _, _ in after.values()), 'entries_after': sorted(after),
            'runtime_receipt': None if receipts is None else receipt_summary(cache, receipts, processes),
            'evidence': 'directory only: the executable wrote no runtime receipt' if receipts is None
                        else 'directory and runtime receipts'}


def owned_processes(marker: str) -> list[int]:
    owned = []
    for entry in Path('/proc').iterdir():
        if not entry.name.isdigit():
            continue
        try:
            command = (entry / 'cmdline').read_bytes()
        except OSError:
            continue
        if marker.encode() in command:
            owned.append(int(entry.name))
    return owned


@dataclass(frozen=True)
class Launch:
    status: int
    stdout: str
    stderr: str
    wall: float
    cpu: float
    max_rss_kib: int
    instructions: int | None
    stray: tuple[int, ...]
    receipts: list[dict] | None


def launch_driver(xsh: Path, program: Path, work: Path, jobs: int, policy: str, xdg: Path,
                  perf: bool, barrier: tuple[str, ...] = (), wrapper: tuple[str, ...] = (),
                  worker: Path | None = None, timeout: float = 600) -> Launch:
    env = {**os.environ, 'XSH_PREPARED_CACHE': policy, 'XDG_CACHE_HOME': str(xdg),
           RECEIPT_ENV: str(work.parent / f'{work.name}-cache-receipts.jsonl')}
    Path(env[RECEIPT_ENV]).unlink(missing_ok=True)
    command = [str(xsh), str(program / 'driver.xsh'), str(work), str(jobs), str(worker or xsh), policy, *barrier]
    counter = work.parent / 'perf.csv'
    if perf:
        command = ['perf', 'stat', '-x,', '-e', 'instructions:u', '-o', str(counter), '--', *command]
    stdout_path, stderr_path = work.parent / 'driver.out', work.parent / 'driver.err'
    with stdout_path.open('wb') as stdout, stderr_path.open('wb') as stderr:
        started = time.monotonic()
        child = subprocess.Popen([*wrapper, *command], cwd=work, env=env, stdout=stdout, stderr=stderr)
        try:
            _, status, usage = wait(child, timeout)
        finally:
            stray = tuple(owned_processes(str(program)))
            for pid in stray:
                os.kill(pid, 9)
        wall = time.monotonic() - started
    instructions = None
    if perf:
        rows = [line.split(',') for line in counter.read_text().splitlines() if 'instructions:u' in line]
        instructions = int(rows[0][0])
    return Launch(os.waitstatus_to_exitcode(status), stdout_path.read_text(), stderr_path.read_text(), wall,
                  usage.ru_utime + usage.ru_stime, usage.ru_maxrss, instructions, stray, read_receipts(Path(env[RECEIPT_ENV])))


def wait(child: subprocess.Popen, timeout: float):
    deadline = time.monotonic() + timeout
    while True:
        pid, status, usage = os.wait4(child.pid, os.WNOHANG)
        if pid:
            child.returncode = os.waitstatus_to_exitcode(status)
            return pid, status, usage
        if time.monotonic() > deadline:
            child.kill()
            raise TimeoutError(f'driver exceeded {timeout} seconds')
        time.sleep(0.005)


def private_directory(path: Path) -> Path:
    path.mkdir(mode=0o700)
    return path


def prepare(root: Path, row: Row, xsh: Path) -> dict[str, Path]:
    """Build one sample outside timing: program, inputs, cache and current outputs for the row.

    The primed cache is filled from the sample's own work directory, because prepared-program keys include the
    working directory; the priming run's results then move aside and the row starts from fresh inputs."""
    program, work, xdg = root / 'program', root / 'work', private_directory(root / 'xdg')
    write_program(program, 'A')
    write_inputs(work)
    cache = root / 'cache'
    if row.cache == 'primed':
        private_directory(cache)
        prime = root / 'prime'
        done = launch_driver(xsh, program, work, 1, str(cache), xdg, False)
        verify(observe(work, done.status, done.stdout, done.stderr), 'A', 1, TASKS, (), False)
        work.rename(prime)
        write_inputs(work)
        for task in row.current:
            for directory, suffix in (('outputs', '.txt'), ('receipts', '.json')):
                shutil.copyfile(prime / directory / f'{task}{suffix}', work / directory / f'{task}{suffix}')
        if row.edit:
            edit_version(program, 'B')
    elif row.cache == 'empty':
        private_directory(cache)
    return {'program': program, 'work': work, 'xdg': xdg, 'cache': cache}


def sample(scratch: Path, row: Row, jobs: int, xsh: Path, perf: bool) -> dict:
    root = Path(tempfile.mkdtemp(dir=scratch, prefix=f'{row.name}-j{jobs}-'))
    paths = prepare(root, row, xsh)
    policy = 'off' if row.cache == 'off' else str(paths['cache'])
    before = snapshot(paths['cache'])
    done = launch_driver(xsh, paths['program'], paths['work'], jobs, policy, paths['xdg'], perf)
    if done.stray:
        raise ValueError(f'workers outlived the driver: {done.stray}')
    after = snapshot(paths['cache'])
    cache_state = 'edited' if row.edit else row.cache
    evidence = cache_evidence(cache_state, before, after, snapshot(paths['xdg']),
                              done.receipts, 1 + len(row.launched))
    observed = observe(paths['work'], done.status, done.stdout, done.stderr)
    schedule = verify(observed, row.version, jobs, row.launched, row.current,
                      require_overlap=jobs > 1 and len(row.launched) == len(TASKS))
    shutil.rmtree(root)
    return {'row': row.name, 'jobs': jobs, 'workers': len(row.launched), 'wall': done.wall, 'cpu': done.cpu,
            'max_rss_kib': done.max_rss_kib, 'instructions': done.instructions, 'cache': evidence, **schedule}


def run(xsh: Path, rows: list[Row], repeats: int, perf: bool) -> list[dict]:
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    samples = []
    with tempfile.TemporaryDirectory(dir=scratch, prefix='worker-dag-') as temp:
        for index in range(repeats):
            for row in rows:
                for jobs in ((1, 4) if index % 2 == 0 else (4, 1)):
                    samples.append(sample(Path(temp), row, jobs, xsh, perf))
    return samples


def publishes(trace: Path) -> dict[str, set[int]]:
    """Map each prepared image name to the processes that renamed a complete entry into it."""
    published: dict[str, set[int]] = {}
    for line in trace.read_text().splitlines():
        match = re.match(r'(\d+) +rename\w*\(.*"([^"/]+' + re.escape(IMAGE_SUFFIX) + r')"(?:, \w+)?\) += 0$', line)
        if match:
            published.setdefault(match[2], set()).add(int(match[1]))
    return published


GATE = '''#!/bin/sh
set -eu
: > {gate}/$$
while [ "$(ls {gate} | wc -l)" -lt 4 ]; do sleep 0.01; done
exec {xsh} "$@"
'''


def barrier_control(scratch: Path, xsh: Path) -> dict:
    """Untimed: the first four workers start preparing together against the empty cache, then meet at a
    barrier inside XSH, so their misses are concurrent and the workers provably overlap."""
    root = Path(tempfile.mkdtemp(dir=scratch, prefix='barrier-'))
    paths = prepare(root, ROW_NAMES['empty-shared-cache'], xsh)
    arrivals = private_directory(root / 'arrivals')
    gate = root / 'gate.sh'
    gate.write_text(GATE.format(gate=shlex.quote(str(private_directory(root / 'gate'))), xsh=shlex.quote(str(xsh))))
    gate.chmod(0o700)
    trace = root / 'renames.strace'
    wrapper = ('strace', '-f', '-qq', '-e', 'trace=rename,renameat,renameat2', '-o', str(trace))
    done = launch_driver(xsh, paths['program'], paths['work'], 4, str(paths['cache']), paths['xdg'], False,
                         barrier=(str(arrivals), '4'), wrapper=wrapper, worker=gate)
    if done.stray:
        raise ValueError(f'workers outlived the driver: {done.stray}')
    schedule = verify(observe(paths['work'], done.status, done.stdout, done.stderr), 'A', 4, TASKS, (), True)
    if sorted(os.listdir(arrivals)) != sorted(TASKS):
        raise ValueError(f'barrier arrivals {sorted(os.listdir(arrivals))}')
    evidence = cache_evidence('empty', {}, snapshot(paths['cache']), snapshot(paths['xdg']), done.receipts, 1 + len(TASKS))
    published = publishes(trace)
    worker_image = max(published, key=lambda name: len(published[name]))
    if len(published[worker_image]) < 2:
        raise ValueError(f'no concurrent same-key misses: {published}')
    reuse = root / 'reuse'
    write_inputs(reuse)
    before = snapshot(paths['cache'])
    again = launch_driver(xsh, paths['program'], reuse, 4, str(paths['cache']), paths['xdg'], False)
    verify(observe(reuse, again.status, again.stdout, again.stderr), 'A', 4, TASKS, (), False)
    cache_evidence('primed', before, snapshot(paths['cache']), snapshot(paths['xdg']), again.receipts, 1 + len(TASKS))
    shutil.rmtree(root)
    return {'control': 'barrier', 'concurrent_misses': len(published[worker_image]),
            'publishers': {name: len(pids) for name, pids in published.items()}, 'cache': evidence, **schedule}


def verify_failed_leaf(observed: Observed, stray: tuple[int, ...], leaf: str = 'L3') -> dict:
    """A failed leaf blocks its dependents, independent work completes and the driver names the failure."""
    blocked = {task for task in TASKS if task != leaf and leaf in closure_of(task)}
    if observed.status != 1 or f'failed: {leaf}' not in observed.stderr:
        raise ValueError(f'driver exit {observed.status}, stderr {observed.stderr!r}')
    if observed.summary['failed'] != [leaf] or set(observed.summary['blocked']) != blocked:
        raise ValueError(f'failed {observed.summary["failed"]}, blocked {observed.summary["blocked"]}')
    launches = observed.summary['launches']
    if {launch['task'] for launch in launches} != set(TASKS) - blocked or stray:
        raise ValueError('launched set differs or a worker outlived the driver')
    completed = [task for task in TASKS if task != leaf and task not in blocked]
    oracle = Oracle('A')
    for task in completed:
        if observed.outputs.get(task) != oracle.outputs[task] or observed.receipts.get(task) != oracle.receipts[task]:
            raise ValueError(f'{task}: output or receipt differs')
    if set(observed.outputs) != set(completed) or set(observed.receipts) != set(completed):
        raise ValueError('a failed or blocked task published output')
    check_schedule([launch for launch in launches if launch['task'] != leaf], observed.traces, 4, False)
    return {'control': 'failed-leaf', 'failed': leaf, 'blocked': sorted(blocked), 'completed': completed}


def closure_of(task: str) -> set[str]:
    return {task}.union(*(closure_of(dep) for dep in DEPS[task]))


def failed_leaf_control(scratch: Path, xsh: Path) -> dict:
    root = Path(tempfile.mkdtemp(dir=scratch, prefix='failed-leaf-'))
    paths = prepare(root, ROW_NAMES['source-preparation'], xsh)
    with (paths['work'] / 'inputs/L3.txt').open('a') as damaged:
        damaged.write('not-a-number\n')
    done = launch_driver(xsh, paths['program'], paths['work'], 4, 'off', paths['xdg'], False)
    result = verify_failed_leaf(observe(paths['work'], done.status, done.stdout, done.stderr), done.stray)
    shutil.rmtree(root)
    return result


def describe(samples: list[dict]) -> list[str]:
    lines = ['row                  jobs workers  instructions:u   wall s   cpu s  rss MiB  cache KiB  peaks']
    for item in samples:
        count = f"{item['instructions']:>15,}" if item['instructions'] is not None else f"{'-':>15}"
        lines.append(f"{item['row']:<20} {item['jobs']:>4} {item['workers']:>7} {count} {item['wall']:>8.3f} "
                     f"{item['cpu']:>7.3f} {item['max_rss_kib'] / 1024:>8.1f} {item['cache']['bytes_after'] / 1024:>10.1f}  "
                     f"{item['launched_peak']}/{item['running_peak']}")
    return lines


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--xsh', type=Path, default=ROOT / 'target/x86_64-unknown-linux-musl/verification/xsh',
                        help='XSH executable for the driver and every worker')
    parser.add_argument('--row', action='append', choices=list(ROW_NAMES), help='row to run; repeat; default all')
    parser.add_argument('--repeats', type=int, default=1, help='samples per row and job count (default 1)')
    parser.add_argument('--part', choices=('rows', 'controls', 'all'), default='all',
                        help='timed rows, the two untimed controls, or both (default all)')
    parser.add_argument('--perf', action='store_true', help='count instructions:u over the process tree with perf stat')
    parser.add_argument('--json', type=Path, help='write every sample and control result here')
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error('--repeats must be positive')
    xsh = args.xsh.resolve()
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    result: dict = {'xsh': str(xsh), 'xsh_sha256': sha256(xsh.read_bytes()), 'controls': [], 'samples': []}
    if args.part in ('controls', 'all'):
        result['controls'] = [barrier_control(scratch, xsh), failed_leaf_control(scratch, xsh)]
        for control in result['controls']:
            print(json.dumps(control, sort_keys=True))
    if args.part in ('rows', 'all'):
        result['samples'] = run(xsh, [ROW_NAMES[name] for name in args.row or ROW_NAMES], args.repeats, args.perf)
        print('\n'.join(describe(result['samples'])))
    if args.json:
        args.json.write_text(json.dumps(result, indent=1, sort_keys=True) + '\n')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
