from dataclasses import replace
import base64
from contextlib import nullcontext, redirect_stdout
import io
import json
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import signal

from dev.performance import core_bench, core_cases, core_trace, focused, owned_case


def framed_trace(rows):
    framed = [{'kind': 'script.enter', 'event_id': 1, 'parent_event_id': None, 'depth': 0, 'payload': {'type': 'none'}}]
    identities = {}
    summary = None
    for row in rows:
        if row.get('type') == 'syscall.summary':
            summary = row
            continue
        identity = len(framed) + 1
        parent = identities.get(row.get('parent_event_id'), 1)
        identities[row['event_id']] = identity
        framed.append(row | {'event_id': identity, 'parent_event_id': parent})
    if summary is not None:
        framed.append({'kind': 'script.exit', 'event_id': len(framed) + 1, 'parent_event_id': 1, 'depth': 0, 'payload': {'type': 'none'}})
        framed.append(summary)
    return framed


class CoreCasesTests(unittest.TestCase):
    def setUp(self):
        self.scratch = core_cases.SOURCE_ROOT / '.work/tmp'
        self.scratch.mkdir(parents=True, exist_ok=True)
        self.directory = tempfile.TemporaryDirectory(dir=self.scratch)
        self.addCleanup(self.directory.cleanup)
        self.fixtures = Path(self.directory.name)

    def prepare(self, name):
        return core_cases.prepare_case(name, fixtures=self.fixtures)

    def test_text_comparators_match_the_shared_oracle(self):
        for family in ('wc', 'sort', 'awk'):
            case = self.prepare(f'core-{family}-small')
            commands = core_bench.comparators(case, '/unused/xsh')
            for name in ('native', 'python'):
                with self.subTest(family=family, comparator=name):
                    core_bench.measure('', commands[name], self.fixtures / case.name)
            bad = core_bench.Command(case.name, b'wrong', commands['python'].arguments)
            with self.assertRaisesRegex(ValueError, 'stdout differs'):
                core_bench.measure('', bad, self.fixtures / case.name)

    def test_direct_awk_comparator_uses_the_shared_input_and_oracle(self):
        for shape in ('small', 'medium', 'large'):
            with self.subTest(shape=shape):
                case = self.prepare(f'core-awk-{shape}')
                legacy_root = self.fixtures / 'legacy-source'
                (legacy_root / 'core').mkdir(parents=True, exist_ok=True)
                case = replace(case, script=legacy_root / 'core/awk.xsh')
                commands = core_bench.comparators(case, '/unused/xsh')
                command = commands['xsh_direct']
                self.assertEqual(set(commands), {'xsh', 'native', 'python', 'xsh_direct'})
                self.assertEqual(command.expected_stdout, case.expected_stdout)
                self.assertEqual(Path(commands['xsh'].arguments[1]), legacy_root / 'core/awk.xsh')
                self.assertEqual(command.arguments[0], '/unused/xsh')
                self.assertEqual(command.arguments[2], '--')
                self.assertEqual(command.arguments[3], case.arguments[-1])
                direct_script = Path(command.arguments[1])
                self.assertEqual(direct_script, core_bench.ROOT / 'dev/performance/fixtures/core-cases/direct-aggregate.xsh')
                self.assertFalse((legacy_root / 'dev/performance/fixtures/core-cases/direct-aggregate.xsh').exists())

    def test_json_cases_count_and_validate_structured_records(self):
        for shape, count in (('small', 256), ('medium', 2048), ('large', 16384)):
            with self.subTest(shape=shape):
                case = self.prepare(f'core-json-{shape}')
                records = json.loads((self.fixtures / case.name / 'input').read_bytes())
                self.assertEqual(len(records), count)
                self.assertEqual(case.expected_stdout, f'{count} {sum(row["value"] for row in records)}\n'.encode())
                self.assertEqual(core_cases.work_counts(case)['input_records'], count)
                core_cases.validate_case(case, fixtures=self.fixtures)
                (self.fixtures / case.name / 'input').write_text('[]')
                with self.assertRaisesRegex(ValueError, 'file changed'):
                    core_cases.validate_case(case, fixtures=self.fixtures)

    def test_focused_cases_bind_and_recheck_generated_inputs(self):
        config = SimpleNamespace(source_root=core_cases.SOURCE_ROOT, fixtures=self.fixtures)
        for name in ('core-wc-small', 'core-wc-medium', 'core-wc-large', 'core-sort-small', 'core-sort-medium', 'core-sort-large', 'core-traversal-small', 'core-traversal-medium', 'core-traversal-large', 'core-awk-small', 'core-awk-medium', 'core-awk-large'):
            with self.subTest(name=name):
                expected = self.prepare(name)
                case, root, snapshot, owner = focused._case(config, name)
                self.assertEqual(case, expected)
                self.assertEqual(owner.snapshot(root), snapshot)
                (root / 'unexpected').write_bytes(b'changed\n')
                with self.assertRaisesRegex(ValueError, 'file changed'):
                    owner.snapshot(root)

    def test_pipeline_diagnostic_requires_output_and_complete_trace(self):
        xsht = self.fixtures / 'xsht'
        xsht.write_text('fixture')
        status = {'kind': 'exit', 'code': 0, 'success': True}
        rows = []
        for identity in (3, 7):
            rows.append({'kind': 'pipeline.enter', 'event_id': identity, 'payload': {'type': 'none'}})
            for index in (0, 1):
                rows.append({'kind': 'pipeline.segment.end', 'event_id': identity + index + 1, 'parent_event_id': identity,
                             'payload': {'type': 'pipeline.segment.end', 'index': index, 'pid': identity * 10 + index,
                                         'error': None, 'status': status}})
            rows.append({'kind': 'pipeline.exit', 'event_id': identity + 3, 'parent_event_id': identity,
                         'payload': {'type': 'pipeline.end', 'error': None, 'status': status}})
        rows.append({'type': 'syscall.summary', 'syscall_count': 17})

        def invoke(command, cwd, environment, timeout, on_launch, on_cleanup_verified):
            on_launch()
            Path(command[command.index('--trace-file') + 1]).write_text(''.join(json.dumps(row) + '\n' for row in framed_trace(rows)))
            on_cleanup_verified()
            return {'status': 0, 'timed_out': False, 'effects': {},
                    'stdout_base64': base64.b64encode(b'probe 0\nprobe 1\n').decode(), 'stderr_base64': ''}

        lease = SimpleNamespace(prepare_cleanup_unresolved=lambda _: None, resolve_cleanup_unresolved=lambda: None)
        with patch.object(core_trace.run, 'invoke', side_effect=invoke):
            self.assertEqual(core_trace.check_case(xsht, self.fixtures, lease)['subprocesses'], 4)
            rows.pop(1)
            with self.assertRaisesRegex(ValueError, 'helper attribution unavailable'):
                core_trace.check_case(xsht, self.fixtures, lease)

    def test_pipeline_diagnostic_uses_selected_shape(self):
        xsht = self.fixtures / 'xsht'
        xsht.write_text('fixture')
        status = {'kind': 'exit', 'code': 0, 'success': True}
        rows = []
        for identity in range(1, 33, 4):
            rows.append({'kind': 'pipeline.enter', 'event_id': identity, 'payload': {'type': 'none'}})
            for index in (0, 1):
                rows.append({'kind': 'pipeline.segment.end', 'event_id': identity + index + 1, 'parent_event_id': identity,
                             'payload': {'type': 'pipeline.segment.end', 'index': index, 'pid': identity * 10 + index,
                                         'error': None, 'status': status}})
            rows.append({'kind': 'pipeline.exit', 'event_id': identity + 3, 'parent_event_id': identity,
                         'payload': {'type': 'pipeline.end', 'error': None, 'status': status}})
        rows.append({'type': 'syscall.summary', 'syscall_count': 17})
        def invoke(command, cwd, environment, timeout, on_launch, on_cleanup_verified):
            self.assertEqual(command[-1], '8')
            on_launch()
            Path(command[command.index('--trace-file') + 1]).write_text(''.join(json.dumps(row) + '\n' for row in framed_trace(rows)))
            on_cleanup_verified()
            return {'status': 0, 'timed_out': False, 'effects': {},
                    'stdout_base64': base64.b64encode(b''.join(f'probe {i}\n'.encode() for i in range(8))).decode(),
                    'stderr_base64': ''}
        lease = SimpleNamespace(prepare_cleanup_unresolved=lambda _: None, resolve_cleanup_unresolved=lambda: None)
        with patch.object(core_trace.run, 'invoke', side_effect=invoke):
            self.assertEqual(core_trace.check_case(xsht, self.fixtures, lease, 'core-pipeline-medium')['subprocesses'], 16)
            rows.pop(1)
            with self.assertRaisesRegex(ValueError, 'helper attribution unavailable'):
                core_trace.check_case(xsht, self.fixtures, lease, 'core-pipeline-medium')

    def test_sort_trace_requires_exact_output_and_complete_summary(self):
        xsht = self.fixtures / 'xsht'
        xsht.write_text('fixture')
        rows = [{'type': 'syscall.summary', 'syscall_count': 17}]
        case = core_cases.describe_case('core-sort-small', fixtures=self.fixtures, source_root=core_cases.SOURCE_ROOT)
        def invoke(command, cwd, environment, timeout, on_launch, on_cleanup_verified):
            on_launch()
            Path(command[command.index('--trace-file') + 1]).write_text(''.join(json.dumps(row) + '\n' for row in framed_trace(rows)))
            on_cleanup_verified()
            return {'status': 0, 'timed_out': False, 'effects': {},
                    'stdout_base64': base64.b64encode(case.expected_stdout).decode(), 'stderr_base64': ''}
        lease = SimpleNamespace(prepare_cleanup_unresolved=lambda _: None, resolve_cleanup_unresolved=lambda: None)
        with patch.object(core_trace.run, 'invoke', side_effect=invoke):
            self.assertEqual(core_trace.check_case(xsht, self.fixtures, lease, 'core-sort-small')['subprocesses'], 0)
            argument = {'display': 'x', 'hex': '78'}
            rows[:0] = [{'kind': 'run.start', 'event_id': 1,
                         'payload': {'type': 'run.start', 'target': argument, 'argv': [], 'cwd': argument, 'env': []}},
                        {'kind': 'run.end', 'event_id': 2, 'parent_event_id': 1,
                         'payload': {'type': 'run.end', 'pid': 3, 'status': {'kind': 'exit', 'code': 0, 'success': True}, 'error': None}}]
            with self.assertRaisesRegex(core_trace.WorkloadFailure, 'helper count'):
                core_trace.check_case(xsht, self.fixtures, lease, 'core-sort-small')
            rows.clear()
            with self.assertRaises(ValueError):
                core_trace.check_case(xsht, self.fixtures, lease, 'core-sort-small')

    def test_pipeline_diagnostic_rejects_unsupported_host_before_quarantine(self):
        xsht = self.fixtures / 'xsht'
        xsht.write_text('fixture')
        marks = []
        lease = SimpleNamespace(prepare_cleanup_unresolved=lambda message: marks.append(message))
        with patch.object(core_trace.sys, 'platform', 'darwin'):
            with self.assertRaisesRegex(ValueError, 'Linux pidfd'):
                core_trace.check_case(xsht, self.fixtures, lease)
        self.assertEqual(marks, [])

    def test_pipeline_diagnostic_preserves_trace_failure_and_cancellation(self):
        xsht = self.fixtures / 'xsht'
        xsht.write_text('fixture')
        lease = SimpleNamespace(prepare_cleanup_unresolved=lambda _: None, resolve_cleanup_unresolved=lambda: None)
        def invoke(command, cwd, environment, timeout, on_launch, on_cleanup_verified):
            on_launch()
            on_cleanup_verified()
            return {'status': raw, 'timed_out': False, 'effects': {}, 'stdout_base64': '',
                    'stderr_base64': base64.b64encode(b'trace unavailable').decode()}
        with patch.object(core_trace.run, 'invoke', side_effect=invoke):
            raw = 2
            with self.assertRaisesRegex(core_trace.WorkloadFailure, 'status=2.*trace unavailable'):
                core_trace.check_case(xsht, self.fixtures, lease)
            raw = 1
            with self.assertRaisesRegex(core_trace.WorkloadFailure, 'status=1.*trace unavailable'):
                core_trace.check_case(xsht, self.fixtures, lease)
            raw = 130
            with self.assertRaisesRegex(core_trace.WorkloadFailure, 'status=130'):
                core_trace.check_case(xsht, self.fixtures, lease)

    def test_pipeline_treats_unfinished_timeout_as_incomplete(self):
        xsht = self.fixtures / 'xsht'
        xsht.write_text('fixture')
        lease = SimpleNamespace(prepare_cleanup_unresolved=lambda _: None, resolve_cleanup_unresolved=lambda: None)
        row = {'status': 0, 'timed_out': True, 'effects': {}, 'stdout_base64': '', 'stderr_base64': ''}
        with patch.object(core_trace.run, 'invoke', return_value=row):
            with self.assertRaises(ValueError) as error:
                core_trace.check_case(xsht, self.fixtures, lease)
        self.assertIs(type(error.exception), ValueError)

    def test_owned_case_takes_no_cargo_lease_because_it_builds_nothing(self):
        class LeaseBusy(Exception):
            pass
        taken = []

        def campaign_leases(*args, **kwargs):
            taken.append(kwargs)
            return nullcontext()

        lease = SimpleNamespace(campaign_leases=campaign_leases, LeaseBusy=LeaseBusy)
        argv = ['pipeline', '--xsht', '/xsht', '--scratch', '/scratch']
        with patch.object(core_trace.sys, 'argv', argv), \
                patch.object(owned_case.check, 'baseline_owner', return_value=lease), \
                patch.object(core_trace, 'check_case', return_value={'subprocesses': 1, 'syscalls': 2}), redirect_stdout(io.StringIO()):
            self.assertEqual(core_trace.main(), 0)
        self.assertEqual(taken, [{'native': True}])

    def test_pipeline_controller_reports_termination_as_cancellation(self):
        class LeaseBusy(Exception):
            pass
        lease = SimpleNamespace(campaign_leases=lambda *args, **kwargs: nullcontext(), LeaseBusy=LeaseBusy)
        argv = ['pipeline', '--xsht', '/xsht', '--scratch', '/scratch']
        for cancellation in (SystemExit(143), owned_case.check.owned.SignalReceived(signal.SIGTERM)):
            with self.subTest(cancellation=cancellation), patch.object(core_trace.sys, 'argv', argv), \
                    patch.object(owned_case.check, 'baseline_owner', return_value=lease), \
                    patch.object(core_trace, 'check_case', side_effect=cancellation), redirect_stdout(io.StringIO()):
                self.assertEqual(core_trace.main(), 130)

    def test_pipeline_controller_preserves_child_status_when_cleanup_is_unresolved(self):
        class LeaseBusy(Exception):
            pass
        lease = SimpleNamespace(campaign_leases=lambda *args, **kwargs: nullcontext(), LeaseBusy=LeaseBusy)
        argv = ['pipeline', '--xsht', '/xsht', '--scratch', '/scratch']
        for raw, expected in ((1, 1), (2, 1), (130, 1), (-9, 2), (-11, 1), (-15, 1), (None, 2)):
            error = core_trace.run.ProcessCleanupUnresolved('cleanup unresolved', raw)
            output = io.StringIO()
            with self.subTest(raw=raw), patch.object(core_trace.sys, 'argv', argv), \
                    patch.object(owned_case.check, 'baseline_owner', return_value=lease), \
                    patch.object(core_trace, 'check_case', side_effect=error), redirect_stdout(output):
                self.assertEqual(core_trace.main(), expected)
            self.assertIn('cleanup unresolved', output.getvalue())

    def test_pipeline_controller_defers_signal_during_handler_installation(self):
        install = owned_case.check.owned.install_signal_handlers
        def install_then_signal():
            previous = install()
            os.kill(os.getpid(), signal.SIGTERM)
            return previous
        argv = ['pipeline', '--xsht', '/xsht', '--scratch', '/scratch']
        with patch.object(core_trace.sys, 'argv', argv), \
                patch.object(owned_case.check.owned, 'install_signal_handlers', side_effect=install_then_signal), \
                patch.object(owned_case.check, 'baseline_owner', side_effect=AssertionError('lease should not be loaded')), \
                redirect_stdout(io.StringIO()):
            self.assertEqual(core_trace.main(), 130)

    def test_pipeline_controller_catches_signal_entering_handler_restoration(self):
        class LeaseBusy(Exception):
            pass
        lease = SimpleNamespace(campaign_leases=lambda *args, **kwargs: nullcontext(), LeaseBusy=LeaseBusy)
        previous = {number: signal.getsignal(number) for number in (signal.SIGINT, signal.SIGTERM)}
        real_mask = signal.pthread_sigmask
        blocks = []
        def mask(how, values):
            if how == signal.SIG_BLOCK:
                blocks.append(True)
                if len(blocks) == 2:
                    os.kill(os.getpid(), signal.SIGTERM)
            return real_mask(how, values)
        argv = ['pipeline', '--xsht', '/xsht', '--scratch', '/scratch']
        try:
            with patch.object(core_trace.sys, 'argv', argv), \
                    patch.object(owned_case.check, 'baseline_owner', return_value=lease), \
                    patch.object(core_trace, 'check_case', return_value={'subprocesses': 4, 'syscalls': 17}), \
                    patch.object(owned_case.signal, 'pthread_sigmask', side_effect=mask), redirect_stdout(io.StringIO()):
                self.assertEqual(core_trace.main(), 130)
                self.assertEqual({number: signal.getsignal(number) for number in previous}, previous)
        finally:
            for number, handler in previous.items():
                signal.signal(number, handler)

    def test_each_family_scales_useful_work_and_keeps_exact_oracles(self):
        for family in ('wc', 'sort', 'awk', 'traversal', 'pipeline', 'spawn'):
            previous = None
            for shape in ('small', 'medium', 'large'):
                with self.subTest(family=family, shape=shape):
                    case = self.prepare(f'core-{family}-{shape}')
                    core_cases.validate_case(case, fixtures=self.fixtures)
                    counts = core_cases.work_counts(case)
                    self.assertTrue(case.expected_stdout.endswith(b'\n'))
                    self.assertEqual(case.useful_stdout_prefix, case.expected_stdout.splitlines(keepends=True)[0])
                    if previous:
                        self.assertTrue(all(counts[key] > previous[key] for key in counts))
                    previous = counts

    def test_wc_reads_binary_lines_instead_of_metadata_only_size(self):
        case = self.prepare('core-wc-small')
        data = (self.fixtures / case.name / 'input').read_bytes()
        self.assertIn(b'\x00\xff', data)
        self.assertEqual(len(data), 65536)
        self.assertEqual(case.arguments, ('--lines', str(self.fixtures / case.name / 'input')))
        self.assertEqual(case.expected_stdout, f'{data.count(bytes([10]))} {case.arguments[1]}\n'.encode())

    def test_sort_oracle_preserves_all_records_and_orders_numeric_keys(self):
        case = self.prepare('core-sort-small')
        original = (self.fixtures / case.name / 'input').read_bytes().splitlines()
        output = case.expected_stdout.splitlines()
        self.assertCountEqual(output, original)
        self.assertNotEqual(output, original)
        self.assertEqual([int(row.split(b'\t')[1]) for row in output], list(range(256)))

    def test_awk_oracle_observes_all_records_and_array_groups(self):
        case = self.prepare('core-awk-small')
        self.assertEqual(case.expected_stdout, b'256 32640 20 19\n')
        self.assertIn('groups[$3]++', case.arguments[0])
        self.assertIn('NR', case.arguments[0])

    def test_traversal_oracle_requires_hidden_entries_metadata_and_unfollowed_links(self):
        case = self.prepare('core-traversal-small')
        self.assertIn(b'.hidden-0001/file 000016.txt\tfile\t11\n', case.expected_stdout)
        self.assertIn(b'link-parent\tlink\t-\n', case.expected_stdout)
        self.assertIn(b'link-dangling\tlink\t-\n', case.expected_stdout)
        self.assertIn(b'.gitignore\tfile\t6\n', case.expected_stdout)
        self.assertEqual(len(case.expected_stdout.splitlines()), core_cases.work_counts(case)['completed_entries'])
        self.assertEqual(core_cases.work_counts(case)['regular_files'], 33)

    def test_pipeline_counts_total_starts_and_completed_output(self):
        case = self.prepare('core-pipeline-small')
        self.assertEqual(case.expected_stdout, b'probe 0\nprobe 1\n')
        self.assertEqual(case.expected_subprocesses, 4)
        self.assertEqual(core_cases.work_counts(case), {'completed_pipelines': 2, 'subprocess_starts': 4, 'completed_records': 2})

    def test_corrupt_inputs_or_oracles_and_extra_cleanup_artifacts_reject(self):
        case = self.prepare('core-awk-small')
        root = self.fixtures / case.name
        with self.assertRaisesRegex(ValueError, 'descriptor'):
            core_cases.validate_case(replace(case, expected_stdout=b'wrong\n'), fixtures=self.fixtures)
        (root / 'input').write_bytes(b'corrupt\n')
        with self.assertRaisesRegex(ValueError, 'file changed'):
            core_cases.validate_case(case, fixtures=self.fixtures)
        empty = self.prepare('core-pipeline-small')
        (self.fixtures / empty.name / 'leftover').write_bytes(b'unexpected')
        with self.assertRaisesRegex(ValueError, 'file changed'):
            core_cases.validate_case(empty, fixtures=self.fixtures)

    def test_changed_links_and_linked_fixture_parents_reject(self):
        case = self.prepare('core-traversal-small')
        link = self.fixtures / case.name / 'tree/link-parent'
        link.unlink()
        link.symlink_to(self.fixtures)
        with self.assertRaisesRegex(ValueError, 'link changed'):
            core_cases.validate_case(case, fixtures=self.fixtures)
        parent = self.fixtures / 'alias'
        parent.symlink_to(self.fixtures, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, 'nonsymlink'):
            core_cases.prepare_case('core-wc-small', fixtures=parent)

    def test_unknown_shapes_and_overwrites_fail_before_changing_fixtures(self):
        for name in ('../escape', 'core-wc-huge', 'core-cat-small', 'core-wc-small/escape'):
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.prepare(name)
        self.assertEqual(list(self.fixtures.iterdir()), [])
        case = self.prepare('core-wc-small')
        with self.assertRaises(FileExistsError):
            self.prepare(case.name)
        core_cases.validate_case(case, fixtures=self.fixtures)


class CoreBenchTests(unittest.TestCase):
    def setUp(self):
        scratch = core_cases.SOURCE_ROOT / '.work/tmp'
        scratch.mkdir(parents=True, exist_ok=True)
        self.directory = tempfile.TemporaryDirectory(dir=scratch)
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name).resolve()

    def fake_xsh(self, output):
        binary = self.root / 'xsh'
        binary.write_text(f"#!/bin/sh\nprintf '{output}'\n")
        binary.chmod(0o755)
        return str(binary)

    def test_native_awk_identity_uses_the_applet_alias_and_accepts_busybox_error_banner(self):
        busybox = self.root / 'busybox'
        busybox.write_bytes(b'')
        applet = self.root / 'awk'
        applet.symlink_to(busybox)
        output = SimpleNamespace(stdout=b'', stderr=b'awk: unrecognized option: --version\nBusyBox v1.38.0 test\n', returncode=2)

        with patch.object(core_bench, 'execute', return_value=(core_bench.Sample(0, 0, None), output)) as execute:
            identity = core_bench.native_identity(str(applet), 'awk')

        self.assertEqual(identity, 'BusyBox v1.38.0 test awk applet')
        self.assertEqual(execute.call_args.args[1].arguments, (str(applet), '--version'))

    def test_native_awk_identity_recognizes_gnu_and_mawk(self):
        for banner, expected, results in (
            (b'GNU Awk 5.3.2, API 4.0\n', 'GNU Awk 5.3.2, API 4.0', [(0, b'')]),
            (b'mawk 1.3.4 20200120\n', 'mawk 1.3.4 20200120', [(2, b'mawk: not an option: --version\n'), (0, b'')]),
        ):
            with self.subTest(expected=expected):
                executable = self.root / 'awk'
                calls = iter(results)

                def execute(_xsh, command, _directory, *, timeout):
                    self.assertEqual(command.arguments[0], str(executable))
                    self.assertEqual(timeout, 5)
                    status, stderr = next(calls)
                    stdout = banner if status == 0 else b''
                    return core_bench.Sample(0, 0, None), SimpleNamespace(stdout=stdout, stderr=stderr, returncode=status)

                with patch.object(core_bench, 'execute', side_effect=execute):
                    self.assertEqual(core_bench.native_identity(str(executable), 'awk'), expected)

    def test_summaries_report_median_and_range_per_metric(self):
        samples = {'core-wc-small': [core_bench.Sample(w, w / 2, int(w * 1000)) for w in (0.3, 0.1, 0.2)],
                   'core-json-small': [core_bench.Sample(w, w, int(w * 10)) for w in (1.0, 3.0, 2.0)]}
        result = core_bench.evaluate(samples)
        self.assertEqual(result['samples'], 3)
        self.assertTrue(result['cycles'])
        self.assertEqual(result['cases']['core-wc-small']['wall'], {'median': 0.2, 'min': 0.1, 'max': 0.3})
        self.assertEqual(result['cases']['core-json-small']['cycles'], {'median': 20, 'min': 10, 'max': 30})

    def test_unequal_or_partial_samples_are_rejected(self):
        with self.assertRaisesRegex(ValueError, 'same nonzero sample count'):
            core_bench.evaluate({'a': [core_bench.Sample(1, 1, None)], 'b': []})
        with self.assertRaisesRegex(ValueError, 'incomplete cycle'):
            core_bench.evaluate({'a': [core_bench.Sample(1, 1, None), core_bench.Sample(1, 1, 5)]})

    def test_a_run_counts_only_when_stdout_matches_the_oracle(self):
        workload = core_cases.Workload('core-wc-small', 'byte-stream', 'small', self.root / 'script.xsh', (), b'ok\n', 0)
        sample = core_bench.measure(self.fake_xsh('ok\\n'), workload, self.root)
        self.assertIsNone(sample.cycles)
        self.assertGreater(sample.wall, 0)
        with self.assertRaisesRegex(ValueError, 'differs from the oracle'):
            core_bench.measure(self.fake_xsh('no\\n'), workload, self.root)

    def test_a_run_gets_fresh_source_whatever_the_caller_sets(self):
        workload = core_cases.Workload('core-wc-small', 'byte-stream', 'small', self.root / 'script.xsh', (), b'off\n', 0)
        binary = self.root / 'xsh'
        binary.write_text("#!/bin/sh\nprintf '%s\\n' \"${XSH_PREPARED_CACHE-unset}\"\n")
        binary.chmod(0o755)
        for caller in (None, '/var/tmp/caller-prepared-cache'):
            with self.subTest(caller_cache=caller), patch.dict(os.environ):
                os.environ.pop('XSH_PREPARED_CACHE', None)
                if caller is not None:
                    os.environ['XSH_PREPARED_CACHE'] = caller
                core_bench.measure(str(binary), workload, self.root)

    def test_each_matrix_family_checks_the_timed_workload_output(self):
        binary = self.root / 'xsh'
        expected = self.root / 'expected'
        binary.write_text('#!/bin/sh\ncat "$(dirname "$0")/expected"\n')
        binary.chmod(0o755)
        for family in core_bench.FAMILIES:
            with self.subTest(family=family):
                workload = core_cases.prepare_case(f'core-{family}-small', fixtures=self.root)
                expected.write_bytes(workload.expected_stdout)
                core_bench.measure(str(binary), workload, self.root / workload.name)
                expected.write_bytes(workload.expected_stdout + b'wrong\n')
                with self.assertRaisesRegex(ValueError, 'stdout differs'):
                    core_bench.measure(str(binary), workload, self.root / workload.name)

    def test_expected_stdout_with_stderr_effect_or_timeout_is_rejected(self):
        workload = core_cases.Workload('core-wc-small', 'byte-stream', 'small', self.root / 'script.xsh', (), b'ok', 0)
        for extra in ('printf warning >&2', 'touch unexpected', 'exec sleep 3'):
            binary = Path(self.fake_xsh('ok'))
            with binary.open('a') as stream:
                stream.write(extra + '\n')
            with self.subTest(extra=extra), self.assertRaisesRegex(ValueError, 'oracle'):
                core_bench.measure(str(binary), workload, self.root, timeout=0.1)


if __name__ == '__main__':
    unittest.main()
