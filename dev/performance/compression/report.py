"""Render each qualified operation from a completed compression shootout."""

from collections import defaultdict
import argparse
import json
from pathlib import Path
import statistics


def print_report(directory):
    if not (directory / 'complete.json').is_file():
        raise ValueError('report requires a complete run with both readiness checks')
    inputs = json.loads((directory / 'inputs.json').read_text())
    choices = json.loads((directory / 'choices.json').read_text())
    rows = defaultdict(list)
    for line in (directory / 'samples.jsonl').read_text().splitlines():
        sample = json.loads(line)
        if sample['kind'] in ('sample', 'rss'):
            group = tuple(sample[k] for k in ('fixture', 'action', 'codec', 'mode', 'source', 'level', 'product'))
            rows[group].append(sample)
    print('| File | Action | Codec | API / I/O | Input | Level | Product | n | Wall ms, median [min, max] | Output B | Budget B | Peak RSS KiB, median | First / warm ms |')
    print('|---|---|---|---|---|---|---|---:|---:|---:|---:|---:|---:|')
    for (fixture, action, codec, mode, source, level, product), samples in rows.items():
        regular = [r for r in samples if r['kind'] == 'sample']
        elapsed = [r['wall_ns'] / 1e6 for r in regular]
        rss = [r['rss_kib'] for r in samples if r['kind'] == 'rss']
        sizes = {r['output_bytes'] for r in samples}
        sizes_text = ', '.join(map(str, sorted(sizes)))
        first = [r['first_ns'] / 1e6 for r in regular if 'first_ns' in r]
        warm = [v / 1e6 for r in regular for v in r.get('warm_ns', ())]
        phase = '—'
        if first:
            phase = ' / '.join(f'{statistics.median(values):.3f} [{min(values):.3f}, {max(values):.3f}], n={len(values)}'
                               for values in (first, warm))
        budget = inputs['size_budgets'][fixture][codec] if action == 'compress' else '—'
        timings = f'{statistics.median(elapsed):.3f} [{min(elapsed):.3f}, {max(elapsed):.3f}]'
        print(f'| {fixture} | {action} | {codec} | {mode} | {source} | {level} | {product} | {len(elapsed)} | {timings} | {sizes_text} | {budget} | {statistics.median(rss):g} | {phase} |')
    print('\nSelected explicit levels from the tuning files\n')
    for product, by_codec in choices.items():
        print(f'- {product} gzip {by_codec["gzip"]}, zstd {by_codec["zstd"]}')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('directory', type=Path)
    print_report(parser.parse_args().directory)
