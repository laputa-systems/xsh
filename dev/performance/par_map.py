"""Measure observable par-map setup, capture, and nested-worker costs."""

import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import resource
import statistics
import subprocess
import tempfile
import time

from dev.performance import core_bench, fresh_source, workloads


ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / 'dev/performance/par_map'
MAIN = ROOT
PAIRS = (('setup-5', 'setup-five-one', 'setup-five'),
         ('setup-20', 'setup-one', 'setup-many'),
         ('capture', 'capture-small', 'capture-large'),
         ('nested-2', 'flat-four', 'nested-two'),
         ('nested-4', 'flat', 'nested'),
         ('retention', 'retention-small', 'retention-large'),
         ('ordered-buffering', 'ordered-take', 'ordered-full'))


@dataclass(frozen=True)
class Sample:
    output: str
    wall: float
    cpu: float
    report: dict


def stage_totals(report):
    stages = report['stages']
    return {'workers': sum(s['workers'] for s in stages),
            'items': sum(s['items'] for s in stages),
            'setup_ns': sum(w['setup_ns'] for s in stages for w in s['worker']),
            'start_delay_ns': sum(w['start_delay_ns'] for s in stages for w in s['worker']),
            'busy_ns': sum(w['busy_ns'] for s in stages for w in s['worker']),
            'buffered_results': sum(s['buffered_results'] for s in stages),
            'buffered_bytes': sum(s['buffered_bytes'] for s in stages),
            'input_bytes': sum(s['input_bytes'] for s in stages),
            'site_alloc_bytes': sum(s['alloc_bytes'] for s in report['sites'])}


def verdict(name, a, b):
    if name == 'retention':
        return 'confirmed: buffered bytes scale with payload' if b['buffered_bytes'] > a['buffered_bytes'] * 1.8 else 'refuted: buffered bytes do not scale with payload'
    if name == 'ordered-buffering':
        return 'confirmed: take(1) buffers the full result' if a['buffered_bytes'] == b['buffered_bytes'] and a['buffered_bytes'] > 0 else 'refuted: buffered bytes differ'
    if name.startswith('nested'):
        return 'inconclusive: extra workers observed but concurrent oversubscription is unmeasured'
    if name.startswith('setup'):
        return 'confirmed: repeated worker creation' if b['workers'] > a['workers'] else 'refuted: no extra workers'
    return 'inconclusive: parent cloning and per-worker allocation bytes are unobserved'


def evaluate(name, a, b):
    if not a or len(a) != len(b):
        raise ValueError('expected equal nonempty samples')
    if len({s.output for s in a + b}) != 1:
        raise ValueError(f'{name}: output mismatch')
    if any(not s.report['complete'] or not s.report['stages'] for s in a + b):
        raise ValueError(f'{name}: incomplete or absent stage profile')
    def aggregate(samples):
        totals = [stage_totals(s.report) for s in samples]
        return {key: statistics.median(row[key] for row in totals) for key in totals[0]}
    left, right = aggregate(a), aggregate(b)
    return {'name': name, 'output': a[0].output.strip(), 'a': left, 'b': right,
            'cpu_ratios': [y.cpu / x.cpu for x, y in zip(a, b)],
            'wall_ratios': [y.wall / x.wall for x, y in zip(a, b)],
            'verdict': verdict(name, left, right)}


def command(argv):
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = time.monotonic()
    done = subprocess.run(argv, cwd=ROOT, env=fresh_source.child_environment(), capture_output=True, text=True)
    wall = time.monotonic() - start
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    if done.returncode:
        raise RuntimeError(f'{argv}: exit {done.returncode}: {done.stderr}')
    return done.stdout, wall, after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime


def measure(xsh, xsht, fixture, report_path):
    output, wall, cpu = command([xsh, str(fixture)])
    profiled, _, _ = command([xsht, 'profile', '--json', str(report_path), str(fixture)])
    if profiled.split('profile: complete:', 1)[0] != output:
        raise ValueError(f'{fixture}: profile output differs')
    return Sample(output, wall, cpu, json.loads(report_path.read_text()))


def run(xsh, xsht, repeats):
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    rows = []
    with tempfile.TemporaryDirectory(dir=scratch, prefix='par-map-') as temp:
        report = Path(temp) / 'profile.json'
        for name, first, second in PAIRS:
            samples = [[], []]
            for index in range(repeats):
                for side in ((0, 1) if index % 2 == 0 else (1, 0)):
                    samples[side].append(measure(xsh, xsht, FIXTURES / ((first if side == 0 else second) + '.xsh'), report))
            rows.append(evaluate(name, *samples))
    return rows


def artifact_hashes(xsh: Path, repeats: int, shape: str):
    blocks = {'small': [1] * 16, 'uniform': [256] * 16, 'skewed': [1024] + [4] * 15}[shape]
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch, prefix='artifact-hashes-') as temp:
        root = Path(temp)
        execution = root / 'execution'
        execution.mkdir()
        files = []
        digests = []
        for index, count in enumerate(blocks):
            path = root / f'package-{index}'
            block = bytes([index]) * 65536
            digest = hashlib.sha256()
            with path.open('wb') as output:
                for _ in range(count):
                    output.write(block)
                    digest.update(block)
            files.append(str(path))
            digests.append(digest.hexdigest())
        expected = ('\n'.join(digests) + '\n').encode()
        samples = {1: [], 8: []}
        for index in range(repeats + 1):
            for jobs in ((1, 8) if index % 2 == 0 else (8, 1)):
                case = workloads.Workload('artifact-hashes', 'parallel work', shape,
                                          FIXTURES / 'artifact-hashes.xsh', (str(jobs), *files), expected, 0)
                sample = core_bench.measure(xsh, case, execution)
                if index:
                    samples[jobs].append(sample)
        return {'shape': shape, 'bytes': 65536 * sum(blocks), 'files': len(files),
                'samples': {jobs: [{'wall': s.wall, 'cpu': s.cpu} for s in rows] for jobs, rows in samples.items()},
                'wall_speedup': core_bench.describe([one.wall / eight.wall for one, eight in zip(samples[1], samples[8])])}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--xsh', default=str(MAIN / 'target/verification/xsh'))
    parser.add_argument('--xsht', default=str(MAIN / 'target/verification/xsht'))
    parser.add_argument('--repeats', type=int, default=5)
    parser.add_argument('--artifact-hashes', choices=('small', 'uniform', 'skewed'))
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error('--repeats must be positive')
    if args.artifact_hashes:
        print(json.dumps(artifact_hashes(Path(args.xsh).resolve(), args.repeats, args.artifact_hashes)))
        return 0
    for row in run(args.xsh, args.xsht, args.repeats):
        print(f"{row['name']}: {row['verdict']}; output {row['output']}")
        print(f"  profile medians: {row['a']} -> {row['b']}")
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
