import subprocess
import unittest
from unittest.mock import patch

from dev.performance.abstraction import Sample, evaluate, execute, expected_output, rank, ratio


def sample(output, cpu, wall=3, execution=1, preparation=1):
    return Sample(output, wall, cpu, preparation, execution, 3)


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
            self.assertEqual(expected_output('generic', n), f'{sum(range(n))}\n')
            self.assertEqual(expected_output('pipeline', n),
                             f'{sum(2 * i + 1 for i in range(n) if (2 * i + 1) % 3)}\n')
            self.assertEqual(expected_output('stage', n), f'{sum(i + 1 for i in range(n))}\n')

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


if __name__ == '__main__':
    unittest.main()
