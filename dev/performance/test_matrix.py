import base64
import importlib.util
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'bench/consolidation'))
from bench.consolidation.run import equivalent
from dev.performance import core_cases, inference_measurement


def observation(stdout):
    return {'status': 0, 'timed_out': False, 'stdout_base64': base64.b64encode(stdout).decode(),
            'stderr_base64': '', 'effects': {}}


class OracleMutants(unittest.TestCase):
    def test_core_text_and_json_outputs(self):
        fixtures = ROOT / 'dev/performance/oracle_mutants'
        for family in ('wc', 'sort', 'awk', 'traversal', 'json'):
            with self.subTest(family=family):
                case = core_cases.describe_case(f'core-{family}-small', fixtures=fixtures, source_root=ROOT)
                good = observation(case.expected_stdout)
                self.assertTrue(equivalent(good, case.expected_stdout))
                lines = case.expected_stdout.splitlines(keepends=True)
                wrong = b''.join(reversed(lines)) if len(lines) > 1 else case.expected_stdout[:-1]
                self.assertFalse(equivalent(observation(wrong), case.expected_stdout))
                self.assertFalse(equivalent(good | {'effects': {'leftover': 'file'}}, case.expected_stdout))

    def test_consolidation_goldens_reject_dropped_record(self):
        expected = b'first\nsecond\n'
        self.assertTrue(equivalent(observation(expected), expected))
        self.assertFalse(equivalent(observation(b'first\n'), expected))

    def test_inference_output_rejects_wrong_result(self):
        good = observation(b'64\n')
        inference_measurement.validate_output(good, b'64\n')
        with self.assertRaises(ValueError):
            inference_measurement.validate_output(observation(b'63\n'), b'64\n')

    def test_service_oracle_rejects_stale_pid(self):
        spec = importlib.util.spec_from_file_location('laputa_bench_scenario', ROOT / 'dev/performance/oracle_mutants/service_oracle.py')
        scenario = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(scenario)
        before = {'pid': 0, 'desired': 'down'}
        after = {'pid': 42, 'ready': True, 'state': 'running'}
        self.assertTrue(scenario.service_oracle(before, after, 42))
        self.assertFalse(scenario.service_oracle(before, after, 41))

if __name__ == '__main__':
    unittest.main()
