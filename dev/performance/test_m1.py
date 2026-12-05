import json
import os
from pathlib import Path
import unittest
from unittest.mock import patch

from dev.performance import m1
from dev.performance.m1 import Run


SUMMARY = ('sources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\n'
           'sources summary 1 cached 0 fetched 0 bytes 0 failed cache /cache\n')
PROGRESS = 'sources cached musl a\nsources cached zlib b\n'
EXPECTED = (['sources cached musl a'], ['sources cached zlib b'])


def evaluate(plain, profiled, reports):
    return m1.evaluate(plain, profiled, reports, EXPECTED)


def run(stdout=SUMMARY, stderr=PROGRESS, status=0):
    return Run(status, stdout, stderr, 1.0)


def report(complete=True, dropped=0, workers=4, overlapping=True):
    regions = [{'kind': 'parallel-wait', 'wall_ns': 5, 'count': 1, 'overlapping': False}]
    if workers:
        regions.append({'kind': 'parallel-workers', 'wall_ns': 9, 'count': workers, 'overlapping': overlapping})
    return {'format': 'xsht-profile/1', 'complete': complete, 'execution_status': 0,
            'completeness': {'dropped': dropped, 'opaque_regions': regions}, 'sites': [{'kind': 'function', 'name': 'fetch', 'file': 'fetch.xsh', 'line': 1, 'exclusive_ns': 4, 'alloc_bytes': 2, 'calls': 1}], 'critical_path': [], 'stages': [{'file': 'fetch.xsh', 'line': 1, 'items': 8, 'imbalance': 1.1, 'buffered_results': 8}]}


class EvaluateTest(unittest.TestCase):
    def test_faithful_profile_passes(self):
        self.assertEqual(evaluate([run()], [run()], [report()]), [])

    def test_progress_order_may_differ_between_runs(self):
        reordered = 'sources cached zlib b\nsources cached musl a\n'
        self.assertEqual(evaluate([run()], [run(stderr=reordered)], [report()]), [])

    def test_every_pair_checks_summary_progress_and_report(self):
        pairs = [run(), run()]
        for second in (run(stdout=SUMMARY.replace('1 cached', '12 cached', 1)), run(stderr='')):
            self.assertTrue(evaluate(pairs, [run(), second], [report(), report()]))
        self.assertTrue(evaluate(pairs, pairs, [report(complete=False, dropped=17), report()]))

    def test_runner_keeps_each_report_even_when_the_next_is_missing(self):
        paths = []

        def execute(argv, cwd, env):
            if argv[0] == 'xsh' and 'm1_expected.xsh' in str(argv[1]):
                return run(stdout='phase sources\nsources cached musl a\nphase crates\nsources cached zlib b\n', stderr='')
            if argv[0] == 'xsht':
                self.assertEqual(argv[1:4], ['profile', '--quiet', '--json'])
                path = Path(argv[argv.index('--json') + 1])
                paths.append(path)
                if len(paths) == 1:
                    path.write_text(json.dumps(report(complete=False, dropped=17)))
            return run()

        with patch.object(m1, 'execute', side_effect=execute):
            plain, profiled, reports, expected = m1.run(Path('.'), Path('.'), 'xsh', 'xsht', 'test', 2)
        self.assertEqual(len(set(paths)), 2)
        self.assertEqual(expected, EXPECTED)
        failures = evaluate(plain, profiled, reports)
        self.assertIn('repetition 1: profile is incomplete: dropped 17', failures)
        self.assertIn('repetition 2: missing or unsupported profile report', failures)

    def test_malformed_reports_fail_in_their_own_repetition(self):
        for bad in (report() | {'completeness': None}, report() | {'stages': [{}]},
                    report() | {'sites': ['unknown']}, report() | {'critical_path': [None]}):
            self.assertTrue(evaluate([run(), run()], [run(), run()], [bad, report()]))

    def test_attribution_rejects_string_counts_lines_and_invalid_ranges(self):
        site = {'kind': 'function', 'name': 'fetch', 'file': 'fetch.xsh', 'line': 1,
                'exclusive_ns': 4, 'alloc_bytes': 2, 'calls': 1}
        for field, value in (('calls', '1'), ('line', '1'), ('calls', -1), ('line', -1),
                             ('exclusive_ns', True), ('alloc_bytes', -1)):
            with self.subTest(field=field, value=value):
                data = report() | {'sites': [site | {field: value}]}
                self.assertTrue(evaluate([run()], [run()], [data]))
        for field, value in (('line', '1'), ('items', '8'), ('line', -1),
                             ('items', -1), ('buffered_results', -1), ('imbalance', float('nan'))):
            with self.subTest(field=field, value=value):
                data = report()
                data['stages'][0][field] = value
                self.assertTrue(evaluate([run()], [run()], [data]))

    def test_warm_work_rejects_missing_phase_missing_items_and_wrong_counts(self):
        cases = (
            run(stdout=SUMMARY.splitlines(keepends=True)[0], stderr='sources cached musl a\n'),
            run(stderr='sources cached musl a\n'),
            run(stdout=SUMMARY.replace('1 cached', '2 cached', 1)),
            run(stdout=SUMMARY.replace('0 fetched', '1 fetched', 1)),
            run(stdout=SUMMARY.replace('0 failed', '1 failed', 1)),
            run(stdout=SUMMARY.replace('1 cached', '0 cached', 1)),
        )
        for sample in cases:
            with self.subTest(sample=sample):
                self.assertTrue(evaluate([sample], [sample], [report()]))

    def test_identical_runs_cannot_omit_a_source_and_reduce_its_count(self):
        expected = (['sources cached musl a', 'sources cached extra c'], EXPECTED[1])
        self.assertTrue(m1.evaluate([run()], [run()], [report()], expected))

    def test_missing_sites_or_inconsistent_execution_status_fail(self):
        missing_status = report()
        del missing_status['execution_status']
        for data in (missing_status, report() | {'sites': []}, report() | {'execution_status': 1},
                     report() | {'execution_status': '0'}, report() | {'execution_status': -1},
                     report() | {'execution_status': True}, report() | {'execution_status': 256}):
            with self.subTest(data=data):
                self.assertTrue(evaluate([run()], [run()], [data]))
        failures = evaluate([run()], [run()], [report() | {'execution_status': 1}])
        self.assertTrue(any('execution status' in failure for failure in failures))

    def test_every_pair_checks_complete_stdout(self):
        failures = evaluate([run(), run()], [run(), run(stdout=SUMMARY + 'unexpected\n')],
                            [report(), report()])
        self.assertTrue(any('stdout' in failure and '2' in failure for failure in failures))

    def test_empty_or_mismatched_samples_fail(self):
        for samples in (([], [], []), ([run()], [], [report()]), ([run()], [run()], [])):
            self.assertTrue(evaluate(*samples))

    def test_changed_summary_fails(self):
        changed = SUMMARY.replace('1 cached', '2 cached', 1)
        self.assertIn('profiled summary differs from the plain run',
                      evaluate([run()], [run(stdout=changed)], [report()]))

    def test_changed_progress_fails(self):
        for changed in ('sources cached musl a\n', PROGRESS.rstrip('\n')):
            self.assertIn('profiled progress lines differ from the plain run',
                          evaluate([run()], [run(stderr=changed)], [report()]))

    def test_failed_run_fails(self):
        self.assertIn('profiled run exited 2', evaluate([run()], [run(status=2)], [report()]))

    def test_completeness_claimed_after_dropping_fails(self):
        failures = evaluate([run()], [run()], [report(complete=True, dropped=3)])
        self.assertIn('profile claims completeness after dropping 3 records', failures)

    def test_incomplete_profile_fails(self):
        self.assertIn('profile is incomplete: dropped 1',
                      evaluate([run()], [run()], [report(complete=False, dropped=1)]))

    def test_missing_stages_fails(self):
        data = report()
        for stages in (None, []):
            if stages is None:
                data.pop('stages', None)
            else:
                data['stages'] = stages
            self.assertIn('no parallel stages in profile', evaluate([run()], [run()], [data]))

    def test_serialized_stage_fails(self):
        expected = 'no parallel-worker region: the fetch stage did not run in parallel'
        self.assertIn(expected, evaluate([run()], [run()], [report(workers=0)]))
        self.assertIn(expected, evaluate([run()], [run()], [report(workers=1)]))
        self.assertIn(expected, evaluate([run()], [run()], [report(overlapping=False)]))


class FreshSourceLaunchTests(unittest.TestCase):
    def test_child_environment_gets_fresh_source_whatever_the_caller_sets(self):
        root = Path('/var/tmp/laputa')
        for caller in (None, '/var/tmp/caller-prepared-cache'):
            with self.subTest(caller_cache=caller), patch.dict(os.environ):
                os.environ.pop('XSH_PREPARED_CACHE', None)
                if caller is not None:
                    os.environ['XSH_PREPARED_CACHE'] = caller
                with patch.object(m1, 'execute', side_effect=StopIteration) as launch:
                    with self.assertRaises(StopIteration):
                        m1.run(root, root, 'xsh', 'xsht', 'musl', 1)
                self.assertEqual(launch.call_args.args[2]['XSH_PREPARED_CACHE'], 'off')


if __name__ == '__main__':
    unittest.main()
