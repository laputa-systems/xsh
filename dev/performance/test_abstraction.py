import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from dev.performance.abstraction import (CONTEXTS, FIXTURES, Sample, call_routes, context_gaps, evaluate, execute,
                                         expected_output, rank, ratio, with_context)


def sample(output, cpu, wall=3, execution=1, preparation=1):
    return Sample(output, wall, cpu, preparation, execution, 3, 10, 256, 128)


class AbstractionTests(unittest.TestCase):
    def test_ratio_and_zero_denominator(self):
        self.assertEqual(ratio(6, 2), 3)
        with self.assertRaises(ValueError):
            ratio(1, 0)

    def test_rank_uses_median_paired_cpu_ratio(self):
        first = evaluate('first', 'a', 'b', 'ok',
                         [sample('ok', 1), sample('ok', 100), sample('ok', 100)],
                         [sample('ok', 3), sample('ok', 100), sample('ok', 100)])
        second = evaluate('second', 'a', 'b', 'ok', [sample('ok', 2)], [sample('ok', 4)])
        self.assertEqual(first['cpu_ratio']['median'], 1)
        self.assertEqual([row['name'] for row in rank([first, second])], ['second', 'first'])

    def test_equal_wrong_outputs_fail(self):
        with self.assertRaisesRegex(ValueError, 'expected output'):
            evaluate('pair', 'a', 'b', 'correct', [sample('wrong', 1)], [sample('wrong', 1)])

    def test_nonfinal_mismatch_fails(self):
        with self.assertRaisesRegex(ValueError, 'expected output'):
            evaluate('pair', 'a', 'b', 'ok', [sample('wrong', 1), sample('ok', 1)],
                     [sample('ok', 1), sample('ok', 1)])

    def test_oracles_at_small_sizes(self):
        for n in range(10):
            self.assertEqual(expected_output('inline', n), f'{sum(2 * i + 1 for i in range(n))}\n')
            self.assertEqual(expected_output('branch', n), f'{sum(i if i % 2 == 0 else -i for i in range(n))}\n')
            self.assertEqual(expected_output('boolean', n), f'{sum(i % 2 == 0 for i in range(n))}\n')
            self.assertEqual(expected_output('above-limit', n), f'{sum(17 * i for i in range(n))}\n')
            self.assertEqual(expected_output('generic', n), f'{sum(range(n))}\n')
            self.assertEqual(expected_output('pipeline', n),
                             f'{sum(2 * i + 1 for i in range(n) if (2 * i + 1) % 3)}\n')
            self.assertEqual(expected_output('stage', n), f'{sum(i + 1 for i in range(n))}\n')

    def test_route_measurement_rejects_missing_or_impossible_counts(self):
        with tempfile.TemporaryDirectory() as directory:
            script = Path(directory) / 'helper.xsh'
            report = Path(directory) / 'report.json'
            for counter in ({}, {'scalar_plan_calls': 2}, {'scalar_plan_calls': True}):
                site = {'kind': 'pure', 'name': 'step', 'calls': 1, **counter}

                def profile(*_):
                    report.write_text(json.dumps({'sites': [site]}))
                    return '1\n', 0.01, 0.01

                with self.subTest(counter=counter), patch('dev.performance.abstraction.execute', profile), \
                        patch('dev.performance.abstraction.profile_report'):
                    with self.assertRaisesRegex(ValueError, 'missing or invalid scalar plan count'):
                        call_routes('xsht', script, '1\n', report)

    def test_original_fixture_outputs(self):
        outputs = {'inline': '40000000000\n', 'import': '40000000000\n',
                   'generic': '19999900000\n', 'callable': '40000000000\n',
                   'bindings': '40000000000\n', 'pipeline': '26666533333\n',
                   'record': '40000000000\n', 'stage': '20000100000\n'}
        for name, expected in outputs.items():
            self.assertEqual(expected_output(name, 200000), expected)

    def test_diagnostics_fail_even_on_success(self):
        with patch('dev.performance.abstraction.subprocess.run',
                   return_value=subprocess.CompletedProcess(['xsh'], 0, 'ok', 'warning')):
            with self.assertRaisesRegex(RuntimeError, 'stderr'):
                execute(['xsh'], '.')

    def test_contexts_wrap_statements_after_declarations(self):
        source = 'pure step(value: Int) -> Int { value }\nvar total = 0\nprint $total\n'
        ready = Path('/scratch/child-ready')
        wrapped = {context: with_context(source, context, ready) for context in CONTEXTS}
        for context, text in wrapped.items():
            lines = text.splitlines()
            self.assertEqual(lines[0], 'pure step(value: Int) -> Int { value }')
            self.assertIn('  var total = 0', lines)
            self.assertIn('  print $total', lines)
        self.assertIn('within 1h {', wrapped['deadline'].splitlines())
        self.assertNotIn('within 1h {', wrapped['none'])
        self.assertIn('on USR1 [] {', wrapped['hook'])
        self.assertIn('let context_ready = Path("/scratch/child-ready")', wrapped['child'])
        self.assertTrue(wrapped['child'].endswith('context_child.cancel(signal: "TERM", kill_after: 1s)?\n'))
        with self.assertRaisesRegex(ValueError, 'unknown context'):
            with_context(source, 'network', ready)

    def test_context_gaps_compare_each_side_with_no_context(self):
        def row(context, a, b):
            return {**evaluate('pair', 'a', 'b', 'ok', [Sample('ok', 1, 1, 1, 1, 1, 1, 1, 1, a)],
                               [Sample('ok', 1, 1, 1, 1, 1, 1, 1, 1, b)]), 'context': context}
        gaps = context_gaps([row('none', 100, 200), row('hook', 103, 200), row('child', 100, 300)])
        by_cell = {(gap['side'], gap['context']): gap['gap'] for gap in gaps}
        self.assertAlmostEqual(by_cell['a', 'hook'], 0.03)
        self.assertAlmostEqual(by_cell['b', 'child'], 0.5)
        self.assertEqual(by_cell['a', 'none'], 0)
        self.assertEqual(context_gaps([{**row('hook', 1, 1)}]), [])

    def test_context_preserves_whole_fixture_declarations(self):
        for name in ('local-return-b', 'record-b', 'import-b'):
            original = (FIXTURES / f'{name}.xsh').read_text()
            declarations, workload = original.split('var total', 1)
            with self.subTest(name=name):
                wrapped = with_context(original, 'deadline', Path('/scratch/child-ready'))
                self.assertTrue(wrapped.startswith(declarations + 'within 1h {\n'), wrapped)
                self.assertIn(f'  var total{workload.splitlines()[0]}', wrapped)

    def test_context_ignores_delimiters_in_comments_and_strings(self):
        declarations = (
            'type Input = {\n  text: Str,\n}\n'
            'proc format(input: Input) [] -> Str { # {\n'
            '  let suffix = r"}"\n'
            '  input.text + suffix\n'
            '}\n'
        )
        wrapped = with_context(declarations + 'let _ = format(Input(text: "entry"))\n',
                               'deadline', Path('/scratch/child-ready'))
        self.assertEqual(wrapped, declarations + 'within 1h {\n  let _ = format(Input(text: "entry"))\n}\n')

    def test_explanation_requires_cited_cause(self):
        unexplained = evaluate('pair', 'a', 'b', 'ok', [sample('ok', 1)], [sample('ok', 2)])
        cause = {'description': 'helper frame', 'citation': 'profile.json'}
        explained = evaluate('pair', 'a', 'b', 'ok', [sample('ok', 1)], [sample('ok', 2)], cause)
        self.assertEqual(unexplained['status'], 'unexplained')
        self.assertIsNone(unexplained['explanation'])
        self.assertEqual(explained['status'], 'explained')
        self.assertEqual(explained['explanation'], cause)
        with self.assertRaisesRegex(ValueError, 'requires a cause and citation'):
            evaluate('pair', 'a', 'b', 'ok', [sample('ok', 1)], [sample('ok', 2)],
                     cause={'description': 'helper frame'})


class FreshSourceLaunchTests(unittest.TestCase):
    def test_child_gets_fresh_source_whatever_the_caller_sets(self):
        with tempfile.TemporaryDirectory() as directory:
            xsh = Path(directory) / 'xsh'
            xsh.write_text("#!/bin/sh\nprintf '%s\\n' \"${XSH_PREPARED_CACHE-unset}\"\n")
            xsh.chmod(0o755)
            for caller in (None, '/var/tmp/caller-prepared-cache'):
                with self.subTest(caller_cache=caller), patch.dict(os.environ):
                    os.environ.pop('XSH_PREPARED_CACHE', None)
                    if caller is not None:
                        os.environ['XSH_PREPARED_CACHE'] = caller
                    self.assertEqual(execute([str(xsh)], directory)[0], 'off\n')


if __name__ == '__main__':
    unittest.main()
