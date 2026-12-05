import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from dev.performance import core_bench, core_cases
from dev.performance.par_map import Sample, command, evaluate


def sample(output, workers, complete=True):
    stage = {'workers': workers, 'items': 8, 'buffered_results': 8,
             'buffered_bytes': 64, 'input_bytes': 0,
             'worker': [{'setup_ns': 2, 'start_delay_ns': 3, 'busy_ns': 4}]}
    return Sample(output, 2, 1, {'complete': complete, 'stages': [stage],
                                 'sites': [{'alloc_bytes': 10}]})


class EvaluationTest(unittest.TestCase):
    def test_setup_counts_repeated_workers(self):
        row = evaluate('setup-5', [sample('8\n', 4)], [sample('8\n', 20)])
        self.assertIn('confirmed', row['verdict'])
        self.assertEqual(row['b']['workers'], 20)

    def test_rejects_mismatched_output_and_incomplete_profile(self):
        with self.assertRaises(ValueError):
            evaluate('setup', [sample('a', 4)], [sample('b', 20)])
        with self.assertRaises(ValueError):
            evaluate('setup', [sample('a', 4, False)], [sample('a', 20)])

    def test_nested_count_alone_does_not_prove_oversubscription(self):
        row = evaluate('nested-4', [sample('a', 16)], [sample('a', 20)])
        self.assertIn('inconclusive', row['verdict'])

    def test_retention_and_ordered_buffering_use_retained_bytes(self):
        small = sample('a', 4)
        large = sample('a', 4)
        large.report['stages'][0]['buffered_bytes'] = 128
        self.assertIn('confirmed', evaluate('retention', [small], [large])['verdict'])
        self.assertIn('confirmed', evaluate('ordered-buffering', [large], [large])['verdict'])
        self.assertIn('refuted', evaluate('ordered-buffering', [small], [large])['verdict'])

    def test_capture_attribution_is_inconclusive(self):
        row = evaluate('capture', [sample('a', 4)], [sample('a', 4)])
        self.assertIn('inconclusive', row['verdict'])


class FreshSourceLaunchTests(unittest.TestCase):
    def test_children_get_fresh_source_whatever_the_caller_sets(self):
        with tempfile.TemporaryDirectory() as directory:
            xsh = Path(directory) / 'xsh'
            xsh.write_text("#!/bin/sh\nprintf '%s\\n' \"${XSH_PREPARED_CACHE-unset}\"\n")
            xsh.chmod(0o755)
            workload = core_cases.Workload('core-wc-small', 'byte-stream', 'small', Path(directory) / 'script.xsh', (), b'off\n', 0)
            for caller in (None, '/var/tmp/caller-prepared-cache'):
                with self.subTest(caller_cache=caller), patch.dict(os.environ):
                    os.environ.pop('XSH_PREPARED_CACHE', None)
                    if caller is not None:
                        os.environ['XSH_PREPARED_CACHE'] = caller
                    self.assertEqual(command([str(xsh)])[0], 'off\n')
                    core_bench.measure(str(xsh), workload, Path(directory))


if __name__ == '__main__':
    unittest.main()
