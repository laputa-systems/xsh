"""Measure an explicit gzip-only level sweep over the registered shipping cases."""

import argparse
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from dev.performance import core_bench
from dev.performance.compression import reference, shootout


def sweep(args: argparse.Namespace) -> None:
    levels = shootout.LEVELS['gzip']
    products = ('xsh', 'bun')
    tool_ids = {name: shootout.identity(getattr(args, name)) for name in products}
    for name in products:
        if tool_ids[name]['sha256'] != getattr(args, name + '_sha256'):
            raise ValueError(f'{name} differs from its pinned product')
    revision = subprocess.check_output(
        ['git', '-C', args.xsh_source, 'rev-parse', 'HEAD'], text=True,
    ).strip()
    if revision != args.xsh_revision:
        raise ValueError('XSH source differs from product revision')
    host_affinity = sorted(core_bench.available_cpus(args.cpu))
    args.out.mkdir()
    with core_bench.window(args.lock), TemporaryDirectory(dir=args.out) as temporary:
        args.ruzstd = None
        suite = shootout.Shootout(args, Path(temporary))
        budgets = {}
        refs = {}
        for name in suite.manifest:
            data = reference.reference_stream('gzip', suite.inputs / name, None, suite.dir)
            refs[name] = reference.digest(data)
            budgets[name] = (len(data) * 105 + 99) // 100 + 32
            suite.budgets[name, 'gzip'] = budgets[name]
        with (args.out / 'samples.jsonl').open('x') as rows:
            def record(row: dict) -> None:
                print(json.dumps(row), file=rows, flush=True)

            record(dict(kind='protocol', tools=tool_ids, revision=revision, cpu=args.cpu,
                        host_affinity=host_affinity,
                        levels=levels, samples_per_case=args.pairs, fixture_manifest=suite.manifest,
                        size_budgets=budgets, reference_gzip_sha256=refs,
                        registration_sha256={
                            name: shootout.file_digest(shootout.HERE / name)
                            for name in ('xsh/adapter.xsh', 'bun/adapter.mjs', 'shootout.py', 'gzip_levels.py')
                        }))
            def observe(name: str, level: int, product: str, *, measure: bool) -> dict:
                case = shootout.Case(name, 'gzip', 'compress', 'stream', str(level))
                _, report = suite.observe(product, case, False, measure=measure, cpu=args.cpu)
                header = report['header']
                if header['flags'] != 0 or header['mtime'] != 0 or header['has_filename']:
                    raise ValueError(f'{product} changed the streaming gzip metadata')
                return dict(report, fixture=name, product=product, level=level,
                            held_out=suite.manifest[name]['held_out'], codec='gzip',
                            action='compress', mode='stream')

            for name in suite.manifest:
                for level in levels:
                    for product in products:
                        record(dict(kind='parity', **observe(name, level, product, measure=False)))
            record(dict(kind='parity-complete'))
            if args.parity_only:
                return

            before = shootout.readiness(args.out, 'ready-start')
            record(dict(kind='readiness', start=before))
            if before:
                raise ValueError(f'host unavailable for timing (status {before}); parity recorded')
            try:
                for held_out in (False, True):
                    if held_out:
                        metrics = {product: suite.level_costs(product, 'gzip') for product in products}
                        selected = {product: min(sums, key=sums.get) if sums else None
                                    for product, sums in metrics.items()}
                        record(dict(kind='frozen-selection', winners=selected,
                                    summed_training_median_wall_ns=metrics))
                        points = tuple(sorted({6, *[point for point in selected.values() if point is not None]}))
                    else:
                        points = levels

                    for name, fixture in suite.manifest.items():
                        if fixture['held_out'] != held_out:
                            continue
                        for rep in range(args.pairs + 1):
                            offset = rep % len(points)
                            order = points[offset:] + points[:offset]
                            for level in order if rep % 2 == 0 else order[::-1]:
                                for product in products if rep % 2 == 0 else products[::-1]:
                                    row = observe(name, level, product, measure=True)
                                    record(dict(kind='sample' if rep else 'warmup', rep=rep, **row))
                                    if rep:
                                        suite.tune[product, 'gzip', level, name].append(row)
            finally:
                after = shootout.readiness(args.out, 'ready-end')
                record(dict(kind='readiness', end=after))
            if after:
                raise ValueError(f'host became busy (status {after}); unqualified samples retained')
            record(dict(kind='completion'))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, epilog=core_bench.INTERRUPT_HELP)
    for name in ('bun', 'xsh', 'xsh-source', 'laputa', 'out', 'lock'):
        parser.add_argument('--' + name, type=lambda value: Path(value).resolve(), required=True)
    for name in ('bun-sha256', 'xsh-sha256', 'xsh-revision'):
        parser.add_argument('--' + name, required=True)
    parser.add_argument('--cpu', type=int, required=True, help='physical CPU for the benchmark children')
    parser.add_argument('--pairs', type=int, default=7)
    parser.add_argument('--parity-only', action='store_true', help='validate all registered cases without timing')
    if len(sys.argv) == 1:
        parser.print_help()
        return 0
    args = parser.parse_args()
    if args.pairs < 5:
        parser.error('at least five paired samples are required')
    sweep(args)
    return 0


if __name__ == '__main__':
    raise SystemExit(core_bench.cli(main))
