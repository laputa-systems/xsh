"""Run matched compression operations on the host. See README.md in this directory."""

import argparse
from collections import defaultdict
from dataclasses import asdict, dataclass
import hashlib
import json
import os
from pathlib import Path
import platform
import stat
import statistics
import subprocess
import tempfile
import time
import zlib

from dev.performance import core_bench, fresh_source
from dev.performance.compression import corpus, reference

HERE = Path(__file__).resolve().parent
LEVELS = {'gzip': (1, 4, 5, 6, 9), 'zstd': (1, 3, 6, 9)}
REFERENCE_LEVEL = {'gzip': 6, 'zstd': 3}
ITERATIONS = 6
PUBLICATION_MODE = 0o640
PUBLICATION_ATIME_NS = 2_140_000_000_000_000_000
PUBLICATION_MTIME_NS = 1_700_000_000_000_000_000


@dataclass(frozen=True)
class Case:
    fixture: str
    codec: str
    action: str
    mode: str
    level: str
    source: str = 'plain'


def file_digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def identity(binary):
    return dict(path=str(binary), sha256=file_digest(binary), bytes=binary.stat().st_size)


def timestamp_file(path: Path, contents: bytes) -> None:
    path.write_bytes(contents)
    path.chmod(PUBLICATION_MODE)
    os.utime(path, ns=(PUBLICATION_ATIME_NS, PUBLICATION_MTIME_NS))


def check_publication(path: Path) -> dict[str, int]:
    published = path.stat()
    actual = (stat.S_IMODE(published.st_mode), published.st_atime_ns, published.st_mtime_ns)
    expected = (PUBLICATION_MODE, PUBLICATION_ATIME_NS, PUBLICATION_MTIME_NS)
    if actual != expected:
        raise ValueError(f'published mode, atime or mtime differs: expected {expected}, got {actual}')
    return dict(mode=actual[0], atime_ns=actual[1], mtime_ns=actual[2])


class Shootout:
    def __init__(self, args, directory):
        self.args = args
        self.dir = directory
        self.inputs = directory / 'inputs'
        self.manifest = corpus.materialize(self.inputs, args.xsh_source, args.laputa)
        self.products = {'xsh': (args.xsh, HERE / 'xsh/adapter.xsh', '--'),
                         'bun': (args.bun, HERE / 'bun/adapter.mjs')}
        self.validated = {}
        self.frozen = {}
        self.budgets = {}
        self.tune = defaultdict(list)

    def freeze(self):
        for name in self.manifest:
            path = self.inputs / name
            for codec in LEVELS:
                ref = reference.reference_stream(codec, path, self.args.ruzstd, self.dir)
                reference.validate(codec, ref, path.read_bytes(), self.args.ruzstd, self.dir)
                self.frozen[name, codec, 'reference'] = ref
                standard = ref if codec == 'gzip' else reference.checked(
                    [self.args.zstd, '-q', '-T1', '-3', '--check', '-c', path])
                self.budgets[name, codec] = (len(standard) * 105 + 99) // 100 + 32
                case = Case(name, codec, 'compress', 'stream', 'default')
                for product in self.products:
                    encoded, _ = self.observe(product, case, False, measure=False)
                    self.frozen[name, codec, product] = encoded

    def observe(self, product, case, rss, *, measure=True, cpu=None):
        origin = self.inputs / case.fixture
        plain = origin.read_bytes()
        data = plain if case.source == 'plain' else self.frozen[case.fixture, case.codec, case.source]
        argv = [*self.products[product], case.mode, case.action, case.codec, case.level]
        repeats = case.mode.startswith('repeat')
        stream = case.mode.endswith('stream')
        with tempfile.TemporaryDirectory(dir=self.dir) as temp:
            wd = Path(temp)
            inp, out = wd / 'input', wd / 'output'
            if stream:
                argv.extend(('-', '-'))
            else:
                timestamp_file(inp, data)
                out.write_bytes(b'old destination\n')
                argv.extend((str(inp), str(out)))
            if repeats:
                argv.append(str(ITERATIONS))
            rss_file = self.dir / 'rss-kib'
            if rss:
                rss_file.unlink(missing_ok=True)
                argv = ['/usr/bin/time', '-f', '%M', '-o', rss_file, *argv]
            env = {**fresh_source.child_environment(), 'LC_ALL': 'C', 'XSH_MODULE_PATH': str(self.args.xsh_source / 'core')}
            with core_bench.pin_cpu(cpu):
                start = time.monotonic_ns() if measure and not rss else None
                done = subprocess.run(argv, cwd=wd, env=env, input=data if stream else b'',
                                      capture_output=True, timeout=180)
                elapsed = None if start is None else time.monotonic_ns() - start
            if done.returncode or done.stderr:
                raise ValueError(f'{product} {case}: exit {done.returncode}, stderr {done.stderr[:500]!r}')
            publication = None
            if stream:
                result = done.stdout
                if list(wd.iterdir()):
                    raise ValueError('stream created filesystem entries')
            else:
                if {p.name for p in wd.iterdir()} != {'input', 'output'} or inp.read_bytes() != data:
                    raise ValueError('file operation modified input or left temporary files')
                if case.mode != 'repeat-buffer':
                    publication = check_publication(out)
                result = out.read_bytes()
                if not repeats and done.stdout:
                    raise ValueError('unexpected file operation stdout')
            phases = []
            if repeats:
                for i, line in enumerate(done.stdout.splitlines()):
                    index, duration = map(int, line.split(b'\t'))
                    if index != i or duration <= 0:
                        raise ValueError('invalid operation timing')
                    phases.append(duration)
                if len(phases) != ITERATIONS:
                    raise ValueError('missing completed operations')
            row = {'output_bytes': len(result), 'output_sha256': reference.digest(result)}
            if publication is not None:
                row['publication'] = publication
            if case.action == 'decompress':
                if result != plain:
                    raise ValueError('decompression differs from original bytes')
            else:
                key = (case.fixture, case.codec, row['output_sha256'])
                if key not in self.validated:
                    self.validated[key] = reference.validate(case.codec, result, plain, self.args.ruzstd, self.dir)
                row['header'] = self.validated[key]
                if case.codec == 'zstd' and (product == 'xsh' or (case.level != 'default' and 'buffer' not in case.mode)):
                    if not row['header']['checksum']:
                        raise ValueError('explicit checksum contract differs')
            if rss:
                row['rss_kib'] = int(rss_file.read_text())
            elif elapsed is not None:
                row['wall_ns'] = elapsed
                if phases:
                    row['first_ns'], row['warm_ns'] = phases[0], phases[1:]
            return result, row

    def cases(self, held, choices):
        for name, fixture in self.manifest.items():
            if fixture['held_out'] != held:
                continue
            for codec, levels in LEVELS.items():
                selected = set(choices.get((product, codec)) for product in self.products) - {None}
                points = sorted(selected | {REFERENCE_LEVEL[codec]}) if held else levels
                for level in (*map(str, points), 'default'):
                    yield Case(name, codec, 'compress', 'stream', level)
                for source in ('reference', 'xsh', 'bun'):
                    yield Case(name, codec, 'decompress', 'stream', 'default', source)
                if name in ('mixed-logs', 'source-package'):
                    for mode in ('file', 'repeat-file'):
                        yield Case(name, codec, 'compress', mode, str(REFERENCE_LEVEL[codec]))
                        yield Case(name, codec, 'decompress', mode, 'default', 'reference')
                if name == 'tiny-recipe' and codec == 'zstd':
                    for mode in ('file', 'repeat-file'):
                        yield Case(name, codec, 'compress', mode, str(REFERENCE_LEVEL[codec]))
                if name == 'mixed-logs':
                    for mode in ('buffer-stream', 'repeat-buffer'):
                        yield Case(name, codec, 'compress', mode, 'default')
                        yield Case(name, codec, 'decompress', mode, 'default', 'reference')
                if name == 'mixed-logs' and codec == 'zstd':
                    yield Case(name, codec, 'compress', 'stream', 'applet-default')

    def series(self, cases, stream, measure):
        for case in cases:
            products = ['bun'] if 'buffer' in case.mode else list(self.products)
            for rep in range(self.args.pairs + 1 if measure else 1):
                for product in products if rep % 2 == 0 else products[::-1]:
                    _, row = self.observe(product, case, False, measure=measure)
                    sample = {'product': product, **asdict(case), **row}
                    kind = ('sample' if rep else 'warmup') if measure else 'parity'
                    print(json.dumps(dict(kind=kind, rep=rep, **sample)), file=stream, flush=True)
                    if rep and case.mode == 'stream' and case.action == 'compress' and case.level.isdigit():
                        self.tune[product, case.codec, int(case.level), case.fixture].append(row)
            if measure:
                for rep in range(3):
                    for product in products if rep % 2 == 0 else products[::-1]:
                        _, row = self.observe(product, case, True)
                        print(json.dumps(dict(kind='rss', rep=rep, product=product, **asdict(case), **row)),
                              file=stream, flush=True)

    def level_costs(self, product, codec):
        costs = {}
        for level in LEVELS[codec]:
            total = 0
            for name, fixture in self.manifest.items():
                if fixture['held_out']:
                    continue
                rows = self.tune[product, codec, level, name]
                if not rows or any(row['output_bytes'] > self.budgets[name, codec] for row in rows):
                    break
                total += statistics.median(row['wall_ns'] for row in rows)
            else:
                costs[level] = total
        return costs

    def select(self):
        selected = {}
        for product in self.products:
            for codec in LEVELS:
                costs = self.level_costs(product, codec)
                selected[product, codec] = min(costs, key=costs.get) if costs else None
        return selected


def readiness(out, name):
    run = subprocess.run(['perf-gate-ready', '-1'], capture_output=True)
    (out / f'{name}.log').write_bytes(run.stdout + run.stderr)
    return run.returncode


def campaign(args):
    args.out.mkdir()
    tools = {name: identity(getattr(args, name)) for name in ('bun', 'xsh', 'ruzstd', 'zstd')}
    if tools['bun']['sha256'] != args.bun_sha256 or tools['xsh']['sha256'] != args.xsh_sha256:
        raise ValueError('selected product digest differs from expected product')
    revision = subprocess.check_output(['git', '-C', args.xsh_source, 'rev-parse', 'HEAD'], text=True).strip()
    if revision != args.xsh_revision:
        raise ValueError('XSH source checkout differs from the requested product revision')
    revision_marker = args.xsh.parent / 'revision'
    product_revision = revision_marker.read_text().strip() if revision_marker.is_file() else None
    if product_revision is not None and product_revision != args.xsh_revision:
        raise ValueError('XSH product revision marker differs from the requested product revision')
    core_id = subprocess.check_output(['git', '-C', args.xsh_source, 'rev-parse', 'HEAD:core'], text=True).strip()
    if subprocess.check_output(['git', '-C', args.xsh_source, 'status', '--porcelain', '--', 'core']):
        raise ValueError('matching core source has local changes')
    host = platform.uname()
    cpu_data = subprocess.check_output(['lscpu'], text=True, env=dict(os.environ, LC_ALL='C'))
    libc = subprocess.run(['ldd', '--version'], capture_output=True, text=True)
    metadata = dict(tools=tools, xsh_revision=revision, xsh_product_revision=product_revision,
                    xsh_product_revision_marker=str(revision_marker) if product_revision is not None else None,
                    core_git_tree=core_id,
                    system=host.system, kernel=host.release, machine=host.machine, lscpu=cpu_data,
                    os_release=Path('/etc/os-release').read_text(), host_libc=(libc.stdout + libc.stderr).strip(),
                    publication_input={'mode': format(PUBLICATION_MODE, '04o'),
                                       'atime': PUBLICATION_ATIME_NS // 1_000_000_000,
                                       'mtime': PUBLICATION_MTIME_NS // 1_000_000_000},
                    affinity=sorted(os.sched_getaffinity(0)), cpu=args.cpu, pairs=args.pairs,
                    python=platform.python_version(), python_zlib=zlib.ZLIB_RUNTIME_VERSION,
                    scripts={str(path.relative_to(HERE)): file_digest(path) for path in
                             (HERE / 'xsh/adapter.xsh', HERE / 'bun/adapter.mjs', HERE / 'corpus.py',
                              HERE / 'reference.py', HERE / 'shootout.py')})
    core_bench.write_json(args.out / 'identity.json', metadata)
    with core_bench.window(args.lock), tempfile.TemporaryDirectory(dir=args.out) as tmp:
        shootout = Shootout(args, Path(tmp))
        original_affinity = os.sched_getaffinity(0)
        os.sched_setaffinity(0, [args.cpu])
        shootout.freeze()
        points = [(name, codec, origin, len(data), reference.digest(data))
                  for (name, codec, origin), data in shootout.frozen.items()]
        core_bench.write_json(args.out / 'inputs.json', {
            'fixtures': shootout.manifest, 'decoder_streams': points,
            'size_budgets': {name: {c: shootout.budgets[name, c] for c in LEVELS} for name in shootout.manifest}})
        primary = list(shootout.cases(False, {}))
        with (args.out / 'samples.jsonl').open('x') as stream:
            shootout.series(primary, stream, False)
            if not args.measure:
                shootout.series(shootout.cases(True, {}), stream, False)
                return
            os.sched_setaffinity(0, original_affinity)
            before = readiness(args.out, 'ready-start')
            if before:
                raise ValueError(f'host unavailable for timing (status {before}); parity recorded')
            try:
                os.sched_setaffinity(0, [args.cpu])
                shootout.series(primary, stream, True)
                choices = shootout.select()
                core_bench.write_json(args.out / 'choices.json', {
                    p: {c: choices[p, c] for c in LEVELS} for p in shootout.products})
                held = list(shootout.cases(True, choices))
                shootout.series(held, stream, False)
                shootout.series(held, stream, True)
            finally:
                os.sched_setaffinity(0, original_affinity)
                after = readiness(args.out, 'ready-end')
                core_bench.write_json(args.out / 'readiness.json', {'start': before, 'end': after})
            if after:
                raise ValueError(f'host became busy (status {after}); unqualified samples retained')
        core_bench.write_json(args.out / 'complete.json', {'repetitions': args.pairs, 'rss_repetitions': 3})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('bun', 'xsh', 'xsh-source', 'laputa', 'ruzstd', 'zstd', 'out', 'lock'):
        parser.add_argument('--' + name, type=lambda v: Path(v).resolve(), required=True)
    for name in ('bun-sha256', 'xsh-sha256', 'xsh-revision'):
        parser.add_argument('--' + name, required=True)
    parser.add_argument('--cpu', type=int, required=True)
    parser.add_argument('--pairs', type=int, default=7)
    parser.add_argument('--measure', action='store_true')
    args = parser.parse_args()
    if args.pairs < 5:
        parser.error('at least five matched pairs required')
    if args.cpu not in os.sched_getaffinity(0):
        parser.error('requested CPU outside allowed set')
    campaign(args)


if __name__ == '__main__':
    main()
