"""Milestone M1: profile Laputa's parallel source fetch and judge the profile.

The workload is `pm.xsh -- sources fetch --all` over a warm source cache, whose
`fetch_sources` stage runs `par-map(jobs: 4)`. Plain and profiled runs are
interleaved. The profile fails the milestone when the profiled run's output
differs from the plain run's, when it claims completeness after dropping data,
or when no parallel-worker region shows that the stage kept its parallel route.
"""

import argparse
from collections import Counter
from dataclasses import dataclass
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time


FETCH_ARGS = ('pm.xsh', '--', 'sources', 'fetch', '--repo', '.', '--all')


@dataclass(frozen=True)
class Run:
    status: int
    stdout: str
    stderr: str
    seconds: float


def summary_lines(stdout):
    return [line for line in stdout.splitlines() if line.startswith('sources summary ')]


def evaluate(plain, profiled, reports):
    if not plain or len(plain) != len(profiled) or len(plain) != len(reports):
        return ['expected one plain run, profiled run and report per repetition']
    failures = []
    for index, (baseline, observed, report) in enumerate(zip(plain, profiled, reports, strict=True), 1):
        start = len(failures)
        for kind, sample in (('plain', baseline), ('profiled', observed)):
            if sample.status != 0:
                failures.append(f'{kind} run exited {sample.status}')
        summaries = summary_lines(baseline.stdout)
        if len(summaries) != 1 or summaries != summary_lines(observed.stdout):
            failures.append('profiled summary differs from the plain run')
        if not observed.stdout.startswith(baseline.stdout):
            failures.append('profiled stdout differs from the plain run')
        elif not profile_failures(report) and observed.stdout[len(baseline.stdout):] != profile_suffix(report):
            failures.append('profiled stdout differs from the plain run or profile report')
        if Counter(baseline.stderr.splitlines(keepends=True)) != Counter(observed.stderr.splitlines(keepends=True)):
            failures.append('profiled progress lines differ from the plain run')
        failures.extend(profile_failures(report))
        if len(plain) > 1:
            failures[start:] = [f'repetition {index}: {failure}' for failure in failures[start:]]
    return failures


def profile_failures(report):
    failures = []
    if not isinstance(report, dict) or report.get('format') != 'xsht-profile/1':
        return ['missing or unsupported profile report']
    completeness = report.get('completeness')
    if not isinstance(completeness, dict):
        return ['invalid profile completeness metadata']
    regions = completeness.get('opaque_regions')
    if not isinstance(regions, list) or any(not isinstance(region, dict) or
            not nonnegative_integer(region.get('count')) or not nonnegative_integer(region.get('wall_ns')) or
            not isinstance(region.get('kind'), str) or type(region.get('overlapping')) is not bool
            for region in regions):
        return ['invalid opaque regions']

    dropped = completeness.get('dropped')
    if not nonnegative_integer(dropped):
        failures.append('missing or invalid dropped record count')
    if report.get('complete') is True and dropped:
        failures.append(f'profile claims completeness after dropping {dropped} records')
    if report.get('complete') is not True:
        failures.append(f'profile is incomplete: dropped {dropped}')
    workers = [region for region in regions
               if region.get('kind') == 'parallel-workers' and region.get('overlapping')]
    if not workers or max(region.get('count', 0) for region in workers) < 2:
        failures.append('no parallel-worker region: the fetch stage did not run in parallel')
    if not report.get('stages'):
        failures.append('no parallel stages in profile')
    if not valid_attribution(report):
        failures.append('invalid profile attribution rows')
    return failures


def nonnegative_integer(value: object) -> bool:
    return type(value) is int and 0 <= value <= 2**64 - 1


def valid_attribution(report):
    def rows_valid(key, strings, integers):
        rows = report.get(key)
        return isinstance(rows, list) and all(
            isinstance(row, dict) and
            all(isinstance(row.get(field), str) for field in strings) and
            all(nonnegative_integer(row.get(field)) for field in integers)
            for row in rows)

    if not rows_valid('sites', ('kind', 'name', 'file'), ('line', 'exclusive_ns', 'alloc_bytes', 'calls')):
        return False
    if not rows_valid('critical_path', ('kind', 'name', 'file'), ('line', 'inclusive_ns')):
        return False
    if not rows_valid('stages', ('file',), ('line', 'items', 'buffered_results')):
        return False
    return all((nonnegative_integer(row.get('imbalance')) or
                (type(row.get('imbalance')) is float and math.isfinite(row['imbalance']) and row['imbalance'] >= 0))
               for row in report['stages'])


def top_sites(report, limit):
    sites = sorted(report.get('sites', []), key=lambda site: site['exclusive_ns'], reverse=True)
    return [f"{site['exclusive_ns'] / 1e9:8.3f}s {site['alloc_bytes'] / 1e6:9.1f}MB {site['calls']:6} "
            f"{site['kind']} {site['name']} {Path(site['file']).name}:{site['line']}"
            for site in sites[:limit]]


def report_details(report, limit):
    rows = top_sites(report, limit)
    for site in report.get('critical_path', []):
        rows.append(f"dominant stack {site['kind']} {site['name']}: {site['inclusive_ns'] / 1e9:.3f}s")
    for stage in report.get('stages', []):
        rows.append(f"stage {stage['file']}:{stage['line']}: {stage['items']} items, imbalance {stage['imbalance']:.2f}, buffered {stage['buffered_results']}")
    for region in report.get('completeness', {}).get('opaque_regions', []):
        rows.append(f"opaque {region['kind']}: {region['wall_ns'] / 1e9:.3f}s over {region['count']}, "
              f"overlapping={region['overlapping']}")
    return rows


def profile_suffix(report):
    rows = [f"profile: complete: {str(report['complete']).lower()}\n",
            'profile: exclusive ns  calls  site\n']
    sites = sorted(report['sites'], key=lambda site: site['exclusive_ns'], reverse=True)
    for site in sites[:20]:
        rows.append(f"{site['exclusive_ns']:>20} {site['calls']:>6}  {site['name']} {site['file']}:{site['line']}\n")
    rows.append('profile: critical path\n')
    for site in report['critical_path']:
        rows.append(f"  {site['inclusive_ns']} ns {site['kind']} {site['name']} {site['file']}:{site['line']}\n")
    for stage in report['stages']:
        rows.append(f"profile: stage {stage['file']}:{stage['line']} imbalance {stage['imbalance']:.2f}\n")
    return ''.join(rows)


def execute(argv, cwd, env):
    started = time.monotonic()
    done = subprocess.run(argv, cwd=cwd, env=env, capture_output=True, text=True)
    return Run(done.returncode, done.stdout, done.stderr, time.monotonic() - started)


def run(laputa_root, xsh_root, xsh, xsht, target, repeats):
    env = dict(os.environ)
    env['XSH_MODULE_PATH'] = f'{laputa_root}:{xsh_root / "core"}'
    env['LAPUTA_SOURCE_CACHE'] = str(laputa_root / '.cache' / 'sources')
    args = [*FETCH_ARGS, '--target', target]
    plain, profiled, reports = [], [], []
    with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as scratch:
        for index in range(repeats):
            report_path = Path(scratch) / f'profile-{index}.json'
            plain.append(execute([xsh, *args], laputa_root, env))
            profiled.append(execute([xsht, 'profile', '--json', str(report_path), *args], laputa_root, env))
            try:
                report = json.loads(report_path.read_text())
            except (OSError, UnicodeError, json.JSONDecodeError):
                report = None
            reports.append(report)
    return plain, profiled, reports


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--laputa-root', type=Path, required=True)
    parser.add_argument('--xsh-root', type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument('--xsh')
    parser.add_argument('--xsht')
    parser.add_argument('--target', default='x86_64-linux-musl')
    parser.add_argument('--repeats', type=int, default=3)
    parser.add_argument('--json', type=Path)
    options = parser.parse_args(argv)
    if options.repeats < 1:
        parser.error('--repeats must be positive')
    xsh_root = options.xsh_root.resolve()
    xsh = options.xsh or str(xsh_root / 'target' / 'verification' / 'xsh')
    xsht = options.xsht or str(xsh_root / 'target' / 'verification' / 'xsht')
    plain, profiled, reports = run(options.laputa_root.resolve(), xsh_root, xsh, xsht, options.target, options.repeats)
    failures = evaluate(plain, profiled, reports)
    report = reports[-1] if isinstance(reports[-1], dict) else {}
    plain_median = statistics.median(run.seconds for run in plain)
    profiled_median = statistics.median(run.seconds for run in profiled)
    print(f'plain median {plain_median:.3f}s, profiled median {profiled_median:.3f}s, '
          f'overhead {profiled_median / plain_median - 1:+.1%} over {options.repeats} interleaved pairs')
    if not failures:
        print(*report_details(report, 10), sep='\n')
    if options.json:
        options.json.write_text(json.dumps({'failures': failures, 'plain_s': plain_median,
                                            'profiled_s': profiled_median, 'reports': reports, 'report': report}) + '\n')
    for failure in failures:
        print(f'M1 FAIL: {failure}', file=sys.stderr)
    print('M1 profile: ' + ('faithful' if not failures else 'not faithful'))
    return 1 if failures else 0


if __name__ == '__main__':
    sys.exit(main())
