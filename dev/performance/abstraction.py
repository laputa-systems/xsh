"""Measure paired XSH abstraction costs and rank execution ratios."""

import argparse
from dataclasses import asdict, dataclass
from collections.abc import Sequence
import json
import os
import resource
from pathlib import Path
import re
import statistics
import subprocess
import sys
import tempfile
import time


from dev.performance import fresh_source
from dev.performance.core_bench import window
from dev.performance.profile_bench import profile_report, user_instructions


ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / 'dev/performance/abstraction'
PAIRS = (
    ('inline', 'inline expression', 'pure helper'),
    ('import', 'local helper', 'imported helper'),
    ('generic', 'monomorphic helper', 'generic helper'),
    ('callable', 'direct call', 'typed callable'),
    ('bindings', 'annotated bindings', 'inferred bindings'),
    ('pipeline', 'for loop', 'map/where/reduce'),
    ('record', 'scalar arguments', 'record argument'),
    ('stage', 'stage builtin method', 'stage helper'),
    ('local-return', 'one-expression helper', 'local binding and explicit return'),
    ('branch', 'inline branch', 'branch helper'),
    ('boolean', 'inline predicate', 'Boolean helper'),
    ('record-return', 'inline record', 'record-returning helper'),
    ('nested', 'one helper', 'nested helpers'),
    ('higher-order', 'direct helper', 'helper passed as an argument'),
    ('constrained', 'typed record helper', 'generic field and integer operations'),
    ('import-constrained', 'local generic record helper', 'imported generic record helper'),
    ('at-limit', 'inline sum', 'helper at the scalar plan limit'),
    ('above-limit', 'inline sum', 'helper above the scalar plan limit'),
)


CONTEXTS = ('none', 'hook', 'deadline', 'child')


SHARED_DIRECT = {'local-return': 'inline-b', 'nested': 'inline-b', 'higher-order': 'inline-b',
                 'import-constrained': 'constrained-b'}


@dataclass(frozen=True)
class Sample:
    stdout: str
    wall: float
    cpu: float
    preparation: float
    execution: float
    run_inclusive: float
    alloc_count: int
    alloc_bytes: int
    peak_bytes: int
    instructions: int | None = None


def ratio(numerator, denominator):
    if denominator <= 0:
        raise ValueError('ratio denominator must be positive')
    return numerator / denominator


def describe(values):
    return {'median': statistics.median(values), 'min': min(values), 'max': max(values)}


def expected_output(name: str, size: int) -> str:
    if name not in {pair[0] for pair in PAIRS}:
        raise ValueError(f'unknown pair: {name}')
    if name == 'generic':
        result = size * (size - 1) // 2
    elif name == 'branch':
        result = size // 2 if size % 2 else -(size // 2)
    elif name == 'boolean':
        result = (size + 1) // 2
    elif name == 'at-limit':
        result = 16 * size * (size - 1) // 2
    elif name == 'above-limit':
        result = 17 * size * (size - 1) // 2
    elif name == 'stage':
        result = size * (size + 1) // 2
    elif name == 'pipeline':
        excluded = (size + 1) // 3
        result = size * size - 3 * excluded * excluded
    else:
        result = size * size
    return f'{result}\n'


def with_context(source: str, context: str, ready: Path) -> str:
    if context not in CONTEXTS:
        raise ValueError(f'unknown context: {context}')
    lines = source.splitlines()
    declarations = ('type', 'use', 'import', 'pure', 'proc')
    masked = re.sub(
        r'"""[\s\S]*?"""|\br"[^"\n]*"|"(?:\\.|[^"\\])*"|#[^\n]*',
        lambda match: ''.join('\n' if char == '\n' else ' ' for char in match.group()),
        source,
    )
    depth = 0
    split = len(lines)
    for index, line in enumerate(masked.splitlines()):
        stripped = line.strip()
        if depth == 0 and stripped and stripped.split(maxsplit=1)[0] not in declarations:
            split = index
            break
        depth += sum(char in '({[' for char in line) - sum(char in ')}]' for char in line)
    prefix, suffix = [], []
    if context == 'hook':
        prefix = ['on USR1 [] {', '}']
    elif context == 'child':
        prefix = [f'let context_ready = Path({json.dumps(str(ready))})',
                  'let _ = context_ready.unlink()',
                  'let context_child = spawn run sh -c r"printf ready > $0; exec sleep 600" $context_ready ?',
                  'while !context_ready.exists() { time.sleep(1ms) }']
        suffix = ['context_child.cancel(signal: "TERM", kill_after: 1s)?']
    opener = 'within 1h {' if context == 'deadline' else 'if true {'
    body = ['  ' + line for line in lines[split:]]
    return '\n'.join([*lines[:split], *prefix, opener, *body, '}', *suffix]) + '\n'


def context_gaps(rows):
    gaps = {}
    for row in rows:
        context = row.get('context')
        if context is None or 'instructions' not in row['a']:
            continue
        for side in ('a', 'b'):
            gaps.setdefault((row['name'], side), {})[context] = row[side]['instructions']['median']
    result = []
    for (name, side), medians in sorted(gaps.items()):
        if 'none' not in medians:
            continue
        for context, median in medians.items():
            result.append({'name': name, 'side': side, 'context': context, 'instructions': median,
                           'gap': ratio(median, medians['none']) - 1})
    return result


def evaluate(name: str, a_label: str, b_label: str, expected: str,
             a: Sequence[Sample], b: Sequence[Sample], cause: dict[str, str] | None = None):
    if not a or not b or len(a) != len(b):
        raise ValueError(f'{name}: expected equally sized nonempty samples')
    if any(sample.stdout != expected for sample in (*a, *b)):
        raise ValueError(f'{name}: expected output {expected!r}')
    if cause is not None and (not cause.get('description') or not cause.get('citation')):
        raise ValueError(f'{name}: explanation requires a cause and citation')
    fields = ['wall', 'cpu', 'preparation', 'execution', 'run_inclusive', 'alloc_count', 'alloc_bytes', 'peak_bytes']
    if all(sample.instructions is not None for sample in (*a, *b)):
        fields.append('instructions')
    sides = {}
    for label, samples in (('a', a), ('b', b)):
        sides[label] = {field: describe([getattr(sample, field) for sample in samples]) for field in fields}
    return {'name': name, 'a_label': a_label, 'b_label': b_label,
            'output': a[0].stdout, **sides,
            'cpu_ratio': describe([ratio(y.cpu, x.cpu) for x, y in zip(a, b)]),
            'wall_ratio': describe([ratio(y.wall, x.wall) for x, y in zip(a, b)]),
            'execution_ratio': ratio(sides['b']['execution']['median'], sides['a']['execution']['median']),
            'preparation_ratio': ratio(sides['b']['preparation']['median'], sides['a']['preparation']['median']),
            'explanation': cause if cause else None,
            'status': 'explained' if cause else 'unexplained'}


def rank(rows):
    return sorted(rows, key=lambda row: row['cpu_ratio']['median'], reverse=True)


def execute(command: list[str], cwd: Path | str) -> tuple[str, float, float]:
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    started = time.monotonic()
    done = subprocess.run(command, cwd=cwd, env=fresh_source.child_environment(), capture_output=True, text=True, timeout=120)
    elapsed = time.monotonic() - started
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    cpu = (after.ru_utime + after.ru_stime) - (before.ru_utime + before.ru_stime)
    if done.returncode:
        raise RuntimeError(f'{command}: exit {done.returncode}\n{done.stderr}')
    if done.stderr:
        raise RuntimeError(f'{command}: stderr: {done.stderr}')
    return done.stdout, elapsed, cpu


def measure(xsh, xsht, script, report_path, instructions=False):
    stdout, wall, cpu = execute([xsh, str(script)], ROOT)
    counted = None
    if instructions:
        stat = report_path.with_name('perf.csv')
        counted_stdout, _, _ = execute(['perf', 'stat', '-x,', '-e', 'instructions:u', '-o', str(stat), '--',
                                        xsh, str(script)], ROOT)
        if counted_stdout != stdout:
            raise ValueError(f'{script}: perf stat output mismatch')
        counted = user_instructions(stat)
    report_path.unlink(missing_ok=True)
    instrumented_stdout, _, _ = execute([xsht, 'runtime-stats', '--json', str(report_path), str(script)], ROOT)
    if stdout != instrumented_stdout:
        raise ValueError(f'{script}: runtime-stats output mismatch')
    report = json.loads(report_path.read_text())
    if report['status'] != 0:
        raise RuntimeError(f'{script}: runtime-stats status {report["status"]}')
    phases = report['wall_time_ns']
    preparation, execution, inclusive = (phases[k] for k in
        ('preparation_inclusive', 'execution_exclusive', 'run_inclusive'))
    if preparation is None or execution is None or inclusive is None:
        raise RuntimeError(f'{script}: runtime-stats did not report required phases')
    allocation = report['execution']
    if not report['tracking_active']:
        raise ValueError(f'{script}: allocation tracking is inactive')
    return Sample(stdout, wall, cpu, preparation / 1e9, execution / 1e9, inclusive / 1e9,
                  allocation['alloc_count'], allocation['alloc_bytes'], allocation['peak_bytes'], counted)


def call_routes(xsht, script, expected, report):
    report.unlink(missing_ok=True)
    output, _, _ = execute([xsht, 'profile', '--quiet', '--json', str(report), str(script)], ROOT)
    if output != expected:
        raise ValueError(f'{script}: profile output mismatch')
    profile_report(report, allow_empty=True)
    calls = []
    for site in json.loads(report.read_text())['sites']:
        if site['kind'] not in ('proc', 'pure'):
            continue
        scalar = site.get('scalar_plan_calls')
        if type(scalar) is not int or not 0 <= scalar <= site['calls']:
            raise ValueError(f'{script}: missing or invalid scalar plan count at {site["name"]}')
        span = site['call_site_span']
        if span is not None and Path(span['file']).parent == script.parent:
            span = {**span, 'file': Path(span['file']).name}
        file = Path(site['file'])
        calls.append({'name': site['name'].removeprefix(f'{script.parent}/'),
                      'file': file.name if file.parent == script.parent else site['file'],
                      'line': site['line'], 'call_site_span': span,
                      'calls': site['calls'], 'scalar_plan_calls': scalar})
    return calls


def run(xsh: str, xsht: str, repeats: int, size: int = 200000, *, cases=(), window_lock=None, routes=False,
        contexts=(), instructions=False):
    scratch = ROOT / '.work/tmp'
    scratch.mkdir(parents=True, exist_ok=True)
    rows = []
    with tempfile.TemporaryDirectory(dir=scratch, prefix='abstraction-') as temp:
        report = Path(temp) / 'runtime.json'
        scripts = Path(temp)
        for module in ('helper.xsh', 'projection.xsh'):
            (scripts / module).write_text((FIXTURES / module).read_text())
        for name, a_label, b_label in PAIRS:
            if cases and name not in cases:
                continue
            variants = contexts or (None,)
            samples = {(context, side): [] for context in variants for side in ('a', 'b')}
            script = {}
            for context, side in samples:
                fixture = SHARED_DIRECT.get(name, f'{name}-a') if side == 'a' else f'{name}-b'
                source = (FIXTURES / f'{fixture}.xsh').read_text()
                if source.count('200000') != 1:
                    raise ValueError(f'{name}-{side}: expected one size literal')
                source = source.replace('200000', str(size))
                stem = f'{name}-{side}' if context is None else f'{name}-{side}-{context}'
                if context is not None:
                    source = with_context(source, context, scripts / 'child-ready')
                script[context, side] = scripts / f'{stem}.xsh'
                script[context, side].write_text(source)
            for index in range(repeats):
                with window(window_lock):
                    for context in variants:
                        for side in ('a', 'b') if index % 2 == 0 else ('b', 'a'):
                            samples[context, side].append(
                                measure(xsh, xsht, script[context, side], report, instructions))
            for context in variants:
                row = evaluate(name, a_label, b_label, expected_output(name, size),
                               samples[context, 'a'], samples[context, 'b'])
                row['samples'] = {side: [asdict(trial) for trial in samples[context, side]] for side in ('a', 'b')}
                if routes:
                    with window(window_lock):
                        row['call_routes'] = {side: call_routes(xsht, script[context, side], row['output'],
                                                              scripts / 'profile.json') for side in ('a', 'b')}
                row['size'] = size
                if context is not None:
                    row['context'] = context
                rows.append(row)
    return rank(rows)


def format_distribution(value):
    return f"{value['median']:.4f} [{value['min']:.4f}, {value['max']:.4f}]"


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repeats', type=int, default=7)
    parser.add_argument('--size', type=int, default=200000)
    parser.add_argument('--xsh', default=str(ROOT / 'target/verification/xsh'))
    parser.add_argument('--xsht', default=str(ROOT / 'target/verification/xsht'))
    parser.add_argument('--json', type=Path)
    parser.add_argument('--case', action='append', choices=[pair[0] for pair in PAIRS])
    parser.add_argument('--window-lock', type=Path)
    parser.add_argument('--routes', action='store_true', help='record observed helper routes with xsht profile')
    parser.add_argument('--context', action='append', choices=CONTEXTS,
                        help='run each pair inside a block under this live operational context')
    parser.add_argument('--instructions', action='store_true', help='also count user instructions with perf stat')
    options = parser.parse_args(argv)
    if options.repeats < 1:
        parser.error('--repeats must be positive')
    if not 1 <= options.size <= 1000000:
        parser.error('--size must be between 1 and 1000000')
    rows = run(os.path.abspath(options.xsh), os.path.abspath(options.xsht), options.repeats, options.size,
               cases=options.case, window_lock=options.window_lock, routes=options.routes,
               contexts=tuple(options.context or ()), instructions=options.instructions)
    print(f'{options.repeats} interleaved pairs, size {options.size}; seconds: median [min, max]')
    for position, row in enumerate(rows, 1):
        context = f" [{row['context']}]" if 'context' in row else ''
        print(f"{position}. {row['name']}{context}: {row['a_label']} -> {row['b_label']}; "
              f"paired CPU B/A {format_distribution(row['cpu_ratio'])}, "
              f"paired wall B/A {format_distribution(row['wall_ratio'])}; {row['status']}")
        for side in ('a', 'b'):
            data = row[side]
            print(f"   {side.upper()} CPU {format_distribution(data['cpu'])}, wall {format_distribution(data['wall'])}, "
                  f"preparation {format_distribution(data['preparation'])}, "
                  f"execution {format_distribution(data['execution'])}, "
                  f"run inclusive {format_distribution(data['run_inclusive'])}")
            print(f"     managed execution bytes allocated {data['alloc_bytes']['median']:.0f}, "
                  f"peak {data['peak_bytes']['median']:.0f}")
            if 'instructions' in data:
                print(f"     user instructions {format_distribution(data['instructions'])}")
            if options.routes:
                for site in row['call_routes'][side]:
                    print(f"     {site['name']}: {site['scalar_plan_calls']} scalar-plan calls of {site['calls']}")
        print(f"   expected output: {row['output'].strip()}")
        if row['explanation']:
            print(f"   cause: {row['explanation']['description']} ({row['explanation']['citation']})")
    for gap in context_gaps(rows):
        print(f"{gap['name']} {gap['side'].upper()} [{gap['context']}]: {gap['instructions']:.0f} user instructions, "
              f"{gap['gap']:+.2%} against no context")
    if options.json:
        options.json.write_text(json.dumps(rows, indent=2) + '\n')
    return 0


if __name__ == '__main__':
    sys.exit(main())
