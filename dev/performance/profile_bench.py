"""Compare ordinary and profiled execution across the frozen workloads."""

import argparse
import json
import os
from pathlib import Path
import tempfile

from bench.consolidation import fixtures as fixture_data
from dev.performance import check, core_bench, core_cases, m1, workloads

ROOT = Path(__file__).resolve().parents[2]


def frozen_names() -> tuple[str, ...]:
    names = ['startup-trivial', 'startup-template']
    names += [f'stream-{mode}-{shape}' for shape in ('n', '2n', '4n') for mode in ('count', 'map-where')]
    names += [f'{family}-{shape}' for shape in ('n', '2n', '4n') for family in ('json', 'directory')]
    names += ['spawn-128']
    names += [f'{family}-package-range-{count}' for count in fixture_data.DEMANDING_PACKAGE_ROW_SHAPES for family in ('json', 'directory')]
    return tuple(names)


def profile_report(path: Path, allow_empty: bool) -> dict[str, str | int]:
    try:
        report = check.read_json(path)
    except (OSError, ValueError) as error:
        raise ValueError(f'invalid profile report: {error}') from error
    completeness = report.get('completeness') if isinstance(report, dict) else None
    if (not isinstance(report, dict) or report.get('format') != 'xsht-profile/1'
            or report.get('complete') is not True or type(report.get('execution_status')) is not int
            or report['execution_status'] != 0 or not isinstance(completeness, dict)
            or type(completeness.get('dropped')) is not int or completeness['dropped'] != 0
            or completeness.get('mode') != 'attribution'
            or not isinstance(completeness.get('opaque_regions'), list)
            or not m1.valid_attribution(report)):
        raise ValueError('invalid or incomplete profile report')
    if any(not isinstance(region, dict) or not m1.nonnegative_integer(region.get('count'))
           or not m1.nonnegative_integer(region.get('wall_ns')) or not isinstance(region.get('kind'), str)
           or type(region.get('overlapping')) is not bool for region in completeness['opaque_regions']):
        raise ValueError('invalid profile opaque regions')
    edges = report.get('edges')
    if (not isinstance(edges, list) or report.get('critical_path_kind') != 'dominant-aggregate-stack'
            or not isinstance(report.get('unobserved'), list)
            or any(not isinstance(item, str) for item in report['unobserved'])
            or any(not isinstance(edge, dict) or not all(m1.nonnegative_integer(edge.get(key))
                   for key in ('caller', 'callee', 'calls')) or edge['caller'] >= len(report['sites'])
                   or edge['callee'] >= len(report['sites']) for edge in edges)):
        raise ValueError('invalid profile call graph')
    if not report['sites'] and not allow_empty:
        raise ValueError('profile has no attribution sites')
    return {'attribution': 'present' if report['sites'] else 'absent', 'sites': len(report['sites'])}


def profile_case(case: workloads.Workload, xsh: Path, xsht: Path, directory: Path, report: Path,
                 repeats: int, *, allow_empty: bool = False) -> dict[str, object]:
    ordinary = core_bench.Command(case.name, case.expected_stdout, tuple(case.argv(xsh)))
    observed = core_bench.Command(case.name, case.expected_stdout,
        (str(xsht), 'profile', '--quiet', '--json', str(report), *case.argv(xsh)[1:]))
    pairs = []
    for index in range(repeats + 1):
        row = {}
        for name, command in ([('plain', ordinary), ('profile', observed)] if index % 2 == 0
                              else [('profile', observed), ('plain', ordinary)]):
            if name == 'profile':
                report.unlink(missing_ok=True)
            sample = core_bench.measure(xsh, command, directory, timeout=240)
            row[name] = {'wall': sample.wall, 'cpu': sample.cpu}
            if name == 'profile':
                row['report'] = profile_report(report, allow_empty)
        pairs.append(row)
    summary = {name: {metric: core_bench.describe([row[name][metric] for row in pairs[1:]])
                      for metric in ('wall', 'cpu')} for name in ('plain', 'profile')}
    ratios = {metric: core_bench.describe([row['profile'][metric] / row['plain'][metric] for row in pairs[1:]])
              for metric in ('wall', 'cpu')}
    return {'first': pairs[0], 'pairs': pairs[1:], 'summary': summary, 'profile_to_plain_ratio': ratios}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, epilog='Example: python3 -m dev.performance.profile_bench --xsh target/xsh --xsht target/xsht --case core-wc-small. Ctrl-C stops the current run and removes temporary files.')
    parser.add_argument('--xsh', type=Path, help='XSH executable')
    parser.add_argument('--xsht', type=Path, help='XSHT executable')
    parser.add_argument('--case', action='append', help='select a registered case, repeatable')
    parser.add_argument('--list', action='store_true', help='list registered cases')
    parser.add_argument('--laputa', type=Path, help='Laputa checkout for PM cases')
    parser.add_argument('--source-root', type=Path, default=ROOT, help='XSH source checkout')
    parser.add_argument('--repeats', type=int, default=5, help='number of measured pairs (default: 5)')
    parser.add_argument('--json', type=Path, help='write completed cases as JSON')
    parser.add_argument('--window-lock', type=Path, help='serialize each profile cohort with this lock')
    args = parser.parse_args(argv)
    if args.repeats < 1:
        parser.error('--repeats must be positive')
    registered = (*frozen_names(), *core_bench.CASES, *(('pm-help', 'pm-catalog') if args.laputa else ()))
    if args.list:
        if args.case or args.xsh or args.xsht or args.json:
            parser.error('--list cannot be combined with execution options')
        print('\n'.join(registered))
        return 0
    if not args.xsh or not args.xsht:
        parser.error('--xsh and --xsht are required')
    names = tuple(args.case or registered)
    if not names or len(set(names)) != len(names) or any(name not in registered for name in names):
        parser.error('unknown or repeated case')
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    source_root = args.source_root.resolve()
    results = {}
    if args.json:
        core_bench.write_json(args.json, results)
    if args.laputa:
        laputa = args.laputa.resolve()
        os.environ['XSH_MODULE_PATH'] = f'{laputa}:{source_root}/core'
        os.environ['XSH_PM_OFFLINE'] = '1'
    with tempfile.TemporaryDirectory(dir=scratch, prefix='profile-bench-') as tmp:
        root = Path(tmp).resolve()
        for name in names:
            if name == 'pm-help':
                help_text = (laputa / 'pm.xsh').read_bytes().split(b'const PM_HELP = """', 1)[1].split(b'"""', 1)[0] + b'\n'
                case = workloads.Workload(name, 'preparation', 'fresh-source', laputa / 'pm.xsh', ('--help',), help_text, 0)
                cwd = root / 'run-pm-help'
                cwd.mkdir()
            elif name == 'pm-catalog':
                expected_names = (laputa / 'bench/catalog-x86_64-musl.txt').read_text().splitlines()
                if 'baselayout' not in expected_names:
                    raise ValueError('catalog oracle lacks baselayout')
                case = workloads.Workload(name, 'preparation', 'fresh-source', laputa / 'bench/catalog.xsh', (),
                                          f'validated {len(expected_names)} packages including baselayout\n'.encode(), 0)
                cwd = laputa
            elif name in core_bench.CASES:
                case = core_cases.prepare_case(name, fixtures=root, source_root=source_root)
                cwd = root / name
            else:
                for count in fixture_data.PACKAGE_ROW_SHAPES + fixture_data.DEMANDING_PACKAGE_ROW_SHAPES:
                    if name in (f'json-package-range-{count}', f'directory-package-range-{count}') or (
                        count in fixture_data.PACKAGE_ROW_SHAPES and name in (
                            f'json-{("n", "2n", "4n")[fixture_data.PACKAGE_ROW_SHAPES.index(count)]}',
                            f'directory-{("n", "2n", "4n")[fixture_data.PACKAGE_ROW_SHAPES.index(count)]}')):
                        path = root / str(count)
                        if not path.exists():
                            fixture_data.generate(path, package_rows=count)
                case, = workloads.frozen_workloads(root, selected=[name], source_root=source_root)
                cwd = root / f'run-{name}'
                cwd.mkdir()
                if case.family in ('algorithms', 'filesystem-process') and case.arguments:
                    cwd = Path(case.arguments[0])
            with core_bench.window(args.window_lock):
                results[name] = profile_case(case, args.xsh.resolve(), args.xsht.resolve(), cwd,
                                             root / 'profile.json', args.repeats,
                                             allow_empty=name in ('pm-help', 'spawn-128'))
            if args.json:
                core_bench.write_json(args.json, results)
            print(json.dumps({name: results[name]}), flush=True)
    return 0


if __name__ == '__main__':
    raise SystemExit(core_bench.cli(main))
