import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest import mock

from dev.performance import closure_fixture as fixture
from dev.performance import closure_rows as rows

ENTRY = 'a' * 64 + '.whole.xshprep'
STAMP = 'b' * 64 + '.xshexe'


def identity(inode, size=100, mtime=1):
    return rows.FileIdentity(inode, size, mtime)


class ClosureFixture(unittest.TestCase):
    def test_closure_shape_matches_the_specification(self):
        graph = fixture.closure(fixture.Spec())
        self.assertEqual((len(graph.leaves), len(graph.intermediates), len(graph.commands), len(graph.plugins)), (8, 16, 16, 64))
        leaves = {module.name for module in graph.leaves}
        intermediates = {module.name for module in graph.intermediates}
        commands = {module.name for module in graph.commands}
        for module in graph.intermediates:
            self.assertEqual(len(set(module.imports)), 2)
            self.assertLessEqual(set(module.imports), leaves)
        for module in graph.commands:
            self.assertEqual(len(set(module.imports)), 2)
            self.assertLessEqual(set(module.imports), intermediates)
        self.assertEqual({module.imports[0] for module in graph.plugins}, commands)
        self.assertEqual({leaf for module in graph.intermediates for leaf in module.imports}, leaves)

    def test_generation_is_deterministic(self):
        with tempfile.TemporaryDirectory() as first, tempfile.TemporaryDirectory() as second:
            fixture.generate(Path(first), fixture.Spec())
            fixture.generate(Path(second), fixture.Spec())
            names = sorted(path.name for path in Path(first).iterdir())
            self.assertEqual(len(names), 8 + 16 + 16 + 64 + 2)
            self.assertEqual(names, sorted(path.name for path in Path(second).iterdir()))
            for name in names:
                self.assertEqual((Path(first) / name).read_bytes(), (Path(second) / name).read_bytes(), name)

    def test_value_edit_changes_every_variant_and_a_comment_edit_changes_none(self):
        spec = fixture.Spec()
        for expected in (fixture.static_expected, fixture.dynamic_expected):
            original = expected(spec)
            self.assertNotEqual(expected(spec, fixture.Edit.VALUE), original)
            self.assertEqual(expected(spec, fixture.Edit.COMMENT), original)
        with tempfile.TemporaryDirectory() as root:
            fixture.generate(Path(root), spec)
            leaf = Path(root) / f'{fixture.edited_leaf(spec)}.xsh'
            original = leaf.read_bytes()
            fixture.apply_edit(Path(root), spec, fixture.Edit.COMMENT)
            self.assertNotEqual(leaf.read_bytes(), original)
            fixture.apply_edit(Path(root), spec, fixture.Edit.NONE)
            self.assertEqual(leaf.read_bytes(), original)

    def test_edited_leaf_is_in_the_selected_command_closure(self):
        spec = fixture.Spec()
        graph = fixture.closure(spec)
        reachable = {leaf for middle in graph.module(spec.command_name).imports for leaf in graph.module(middle).imports}
        self.assertIn(fixture.edited_leaf(spec), reachable)

    def test_static_record_is_one_exact_json_line(self):
        output = fixture.static_expected(fixture.Spec())
        self.assertTrue(output.endswith(b'\n') and output.count(b'\n') == 1)
        record = json.loads(output)
        self.assertEqual(set(record), {'command', 'input', 'result', 'revision'})
        self.assertEqual(record['revision'], 4)

    def test_dynamic_records_cover_every_plugin_and_the_aggregate(self):
        lines = fixture.dynamic_expected(fixture.Spec()).splitlines()
        self.assertEqual(len(lines), 65)
        records = [json.loads(line) for line in lines]
        self.assertEqual([record['plugin'] for record in records[:-1]], [f'plugin_{index:02d}' for index in range(64)])
        self.assertEqual(records[-1]['plugins'], 64)
        self.assertEqual(records[-1]['total'], sum(record['result'] for record in records[:-1]) % fixture.MODULUS)


class OutputOracle(unittest.TestCase):
    def test_exact_output_passes(self):
        expected = fixture.dynamic_expected(fixture.Spec())
        rows.check_output('dynamic', 0, expected, b'', expected)

    def test_wrong_record_is_rejected(self):
        expected = fixture.static_expected(fixture.Spec())
        record = json.loads(expected)
        record['result'] += 1
        wrong = json.dumps(record, sort_keys=True, separators=(',', ':')).encode() + b'\n'
        with self.assertRaisesRegex(rows.SampleRejected, 'record 0 differs'):
            rows.check_output('static', 0, wrong, b'', expected)

    def test_missing_plugin_record_is_rejected(self):
        expected = fixture.dynamic_expected(fixture.Spec())
        lines = expected.splitlines(keepends=True)
        without_plugin = b''.join(lines[:17] + lines[18:])
        with self.assertRaisesRegex(rows.SampleRejected, 'record 17 differs'):
            rows.check_output('dynamic', 0, without_plugin, b'', expected)
        with self.assertRaisesRegex(rows.SampleRejected, '1 records missing'):
            rows.check_output('dynamic', 0, b''.join(lines[:-1]), b'', expected)

    def test_status_and_stderr_are_part_of_the_oracle(self):
        expected = fixture.static_expected(fixture.Spec())
        with self.assertRaisesRegex(rows.SampleRejected, 'exit 3'):
            rows.check_output('static', 3, expected, b'', expected)
        with self.assertRaisesRegex(rows.SampleRejected, 'stderr'):
            rows.check_output('static', 0, expected, b'warning\n', expected)


class CacheState(unittest.TestCase):
    def state(self, row, before, after, default=None):
        observed = rows.observed_state(row, before, after, {}, default or {})
        return rows.effective_state(row, observed, None)

    def test_each_row_accepts_its_own_observation(self):
        self.assertIs(self.state('off', {}, {}), rows.State.DISABLED)
        self.assertIs(self.state('miss', {}, {ENTRY: identity(1), STAMP: identity(2)}), rows.State.STORED)
        self.assertIs(self.state('hit', {ENTRY: identity(1), STAMP: identity(2)}, {ENTRY: identity(1), STAMP: identity(2)}),
                      rows.State.REUSED)
        other = 'c' * 64 + '.whole.xshprep'
        self.assertIs(self.state('edited', {ENTRY: identity(1)}, {ENTRY: identity(1), other: identity(3)}), rows.State.STORED)

    def test_hit_row_that_missed_is_rejected(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'expected reused but the cache directory shows stored'):
            self.state('hit', {ENTRY: identity(1)}, {ENTRY: identity(4)})
        with self.assertRaisesRegex(rows.SampleRejected, 'expected reused'):
            self.state('hit', {ENTRY: identity(1)}, {ENTRY: identity(1, mtime=2)})

    def test_miss_row_that_hit_is_rejected(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'expected stored but the cache directory shows reused'):
            self.state('miss', {ENTRY: identity(1)}, {ENTRY: identity(1)})
        with self.assertRaisesRegex(rows.SampleRejected, 'not empty'):
            rows.check_preconditions('miss', {ENTRY: identity(1)})

    def test_cache_row_without_a_store_is_rejected(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'shows unstored'):
            self.state('miss', {}, {STAMP: identity(2)})

    def test_off_row_that_wrote_the_default_location_is_rejected(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'default cache location'):
            self.state('off', {}, {}, {'xsh': identity(5)})

    def test_disappearing_entries_and_leftovers_are_rejected(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'disappeared'):
            self.state('edited', {ENTRY: identity(1)}, {'d' * 64 + '.whole.xshprep': identity(2)})
        with self.assertRaisesRegex(rows.SampleRejected, 'temporary'):
            self.state('miss', {}, {ENTRY: identity(1), f'.{ENTRY}.1.2.tmp': identity(2)})

    def test_hit_row_needs_a_primed_entry(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'no primed'):
            rows.check_preconditions('hit', {STAMP: identity(2)})

    def test_receipt_must_agree_with_the_directory(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'receipt stored contradicts'):
            rows.effective_state('hit', rows.State.REUSED, rows.State.STORED)
        self.assertIs(rows.effective_state('hit', rows.State.REUSED, rows.State.REUSED), rows.State.REUSED)

    def test_receipt_states_follow_the_runtime_outcomes(self):
        def receipt(policy='directory', lookup='hit', store='none', **modules):
            counts = dict.fromkeys(('disabled', 'hit', 'hit_checked', 'miss', 'rejected', 'none', 'stored',
                                    'store_failed', 'store_declined'), 0)
            counts.update(modules)
            return {'receipt': 'xsh-prepared-cache', 'version': 1, 'pid': 7, 'policy': policy,
                    'entry': {'lookup': lookup, 'store': store}, 'modules': counts}
        self.assertIs(rows.receipt_state('off', receipt('off', 'disabled', disabled=3, none=3)), rows.State.DISABLED)
        self.assertIs(rows.receipt_state('miss', receipt(lookup='miss', store='stored')), rows.State.STORED)
        self.assertIs(rows.receipt_state('hit', receipt(hit=2, hit_checked=1, none=3)), rows.State.REUSED)
        self.assertIs(rows.receipt_state('edited', receipt(miss=1, stored=1, hit=2, none=2)), rows.State.STORED)
        self.assertIs(rows.receipt_state('hit', receipt(miss=1, store_declined=1)), rows.State.UNSTORED)
        self.assertIs(rows.receipt_state('miss', receipt(lookup='miss', store='store_declined')), rows.State.UNSTORED)
        with self.assertRaisesRegex(rows.SampleRejected, 'policy off, expected directory'):
            rows.receipt_state('hit', receipt('off', 'disabled'))
        with self.assertRaisesRegex(rows.SampleRejected, 'rejected prepared entry'):
            rows.receipt_state('edited', receipt(lookup='rejected', store='stored'))
        with self.assertRaisesRegex(rows.SampleRejected, 'rejected prepared entry'):
            rows.receipt_state('hit', receipt(rejected=1, stored=1))
        with self.assertRaisesRegex(rows.SampleRejected, 'failed store'):
            rows.receipt_state('miss', receipt(lookup='miss', store='store_failed'))
        with self.assertRaisesRegex(rows.SampleRejected, 'receipt reused contradicts the cache directory \\(stored\\)'):
            rows.effective_state('miss', rows.State.STORED, rows.receipt_state('miss', receipt()))

    def test_receipt_file_is_one_line_or_absent(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'receipt.jsonl'
            self.assertIsNone(rows.read_receipt(path))
            path.write_text('{"version": 1}\n')
            self.assertEqual(rows.read_receipt(path), {'version': 1})
            path.write_text('{}\n{}\n')
            with self.assertRaisesRegex(rows.SampleRejected, 'found 2'):
                rows.read_receipt(path)

    def test_snapshot_reads_identity_from_the_directory(self):
        with tempfile.TemporaryDirectory() as root:
            entry = Path(root) / ENTRY
            entry.write_bytes(b'x' * 7)
            observed = rows.snapshot(Path(root))
            self.assertEqual(observed[ENTRY].size, 7)
            self.assertEqual(observed[ENTRY].inode, entry.stat().st_ino)
            self.assertEqual(rows.snapshot(Path(root) / 'absent'), {})
            self.assertEqual(rows.snapshot(None), {})


class LaunchPolicy(unittest.TestCase):
    def test_rows_apply_their_policy_whatever_the_caller_inherits(self):
        default = Path('/scratch/default-cache')
        for inherited in (None, '/tmp/inherited-cache'):
            variables = {'PATH': '/bin', 'XSH_MODULE_PATH': '/elsewhere'}
            if inherited is not None:
                variables['XSH_PREPARED_CACHE'] = inherited
            with self.subTest(inherited=inherited), mock.patch.dict(os.environ, variables, clear=True):
                off = rows.environment(None, default)
                self.assertEqual(off['XSH_PREPARED_CACHE'], 'off')
                cached = rows.environment(Path('/scratch/cache'), default)
                self.assertEqual(cached['XSH_PREPARED_CACHE'], '/scratch/cache')
                for environment in (off, cached):
                    self.assertEqual(environment['XDG_CACHE_HOME'], str(default))
                    self.assertNotIn('XSH_MODULE_PATH', environment)
        with self.assertRaises(ValueError):
            rows.environment(Path('relative'), default)

    def test_launch_measures_one_process(self):
        result = rows.launch(['/bin/sh', '-c', 'printf out; printf err >&2; exit 3'], Path('/'), {'PATH': '/bin:/usr/bin'},
                             timeout=30)
        self.assertEqual((result.status, result.stdout, result.stderr), (3, b'out', b'err'))
        self.assertGreater(result.max_rss_bytes, 0)
        self.assertGreaterEqual(result.wall, 0)

    def test_launch_timeout_kills_the_child(self):
        with self.assertRaisesRegex(rows.SampleRejected, 'exceeded'):
            rows.launch(['/bin/sh', '-c', 'sleep 30'], Path('/'), {'PATH': '/bin:/usr/bin'}, timeout=0.2)

    def test_instruction_counter_agrees_with_perf_stat(self):
        perf = shutil.which('perf')
        program = ['/bin/sh', '-c', 'i=0; while [ $i -lt 20000 ]; do i=$((i+1)); done']
        counted = rows.launch(program, Path('/'), {'PATH': '/bin:/usr/bin'}, timeout=60)
        if counted.instructions is None or perf is None:
            self.skipTest('user instruction counting is unavailable')
        with tempfile.TemporaryDirectory() as root:
            stat = Path(root) / 'stat.csv'
            subprocess.run([perf, 'stat', '-x,', '-e', 'instructions:u', '-o', str(stat), '--', *program], check=True,
                           env={'PATH': '/bin:/usr/bin'})
            reference = next(int(line.split(',')[0]) for line in stat.read_text().splitlines()
                             if ',instructions:u' in line)
        self.assertLess(abs(counted.instructions - reference) / reference, 0.02)


class Pairing(unittest.TestCase):
    def test_candidate_and_baseline_order_is_interleaved_and_balanced(self):
        arms = [rows.Arm('baseline', Path('/b'), 'r1'), rows.Arm('candidate', Path('/c'), 'r2')]
        runner = rows.Runner.__new__(rows.Runner)
        runner.arms = arms
        runner.digests = {'baseline': 'x', 'candidate': 'y'}
        calls = []

        def sample(arm, variant, row, pair):
            calls.append((pair, arm.name))
            return {'arm': arm.name, 'variant': variant, 'row': row, 'pair': pair}

        runner.sample = sample
        with mock.patch.object(rows, 'sha256', side_effect=lambda path: {'/b': 'x', '/c': 'y'}[str(path)]):
            samples = runner.measure(4, rows.VARIANTS, rows.ROWS)
        self.assertTrue(rows.balanced(samples, arms))
        self.assertEqual(len(samples), 4 * len(rows.VARIANTS) * len(rows.ROWS) * 2)
        for index in range(0, len(calls), 2):
            self.assertEqual(calls[index][0], calls[index + 1][0])
            self.assertNotEqual(calls[index][1], calls[index + 1][1])
        unbalanced = [record for record in samples if not (record['order'] == 0 and record['arm'] == 'candidate'
                                                            and record['pair'].endswith('-0'))]
        self.assertFalse(rows.balanced(unbalanced, arms))

    def test_changed_executable_fails_the_window(self):
        arms = [rows.Arm('baseline', Path('/b'), 'r1')]
        runner = rows.Runner.__new__(rows.Runner)
        runner.arms = arms
        runner.digests = {'baseline': 'x'}
        runner.sample = lambda arm, variant, row, pair: {'arm': arm.name, 'variant': variant, 'row': row, 'pair': pair}
        with mock.patch.object(rows, 'sha256', return_value='changed'), self.assertRaisesRegex(ValueError, 'changed'):
            runner.measure(1, ('static',), ('off',))


if __name__ == '__main__':
    unittest.main()
