import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from dev.performance import worker_dag
from dev.performance.worker_dag import DEPS, ROW_NAMES, TASKS, Observed, Oracle, cache_evidence, verify


def schedule(tasks, jobs):
    """List-schedule unit tasks in graph order: launch at t, run from t+1 to t+9, reap at t+10."""
    finished, launches, traces, clock = {}, [], {}, 0
    pending = list(tasks)
    while pending:
        ready = [task for task in pending if all(dep in finished or dep not in tasks for dep in DEPS[task])
                 and all(finished.get(dep, -1) <= clock for dep in DEPS[task] if dep in tasks)][:jobs]
        for task in ready:
            launches.append({'task': task, 'spawned': clock, 'reaped': clock + 10, 'status': 0})
            traces[task] = {'task': task, 'start': clock + 1, 'end': clock + 9}
            finished[task] = clock + 10
            pending.remove(task)
        clock += 11
    return launches, traces


def run(row='source-preparation', jobs=4, version='A'):
    oracle = Oracle(version)
    launched = ROW_NAMES[row].launched
    launches, traces = schedule(launched, jobs)
    summary = {'launches': launches, 'current': list(ROW_NAMES[row].current), 'failed': [], 'blocked': []}
    return Observed(0, '', summary, dict(oracle.outputs), dict(oracle.receipts), traces)


def check(observed, row='source-preparation', jobs=4, version='A'):
    shape = ROW_NAMES[row]
    return verify(observed, version, jobs, shape.launched, shape.current,
                  require_overlap=jobs > 1 and len(shape.launched) == len(TASKS))


class OracleTest(unittest.TestCase):
    def test_complete_runs_pass_at_both_job_counts(self):
        self.assertEqual(check(run(jobs=1), jobs=1), {'launched_peak': 1, 'running_peak': 1})
        self.assertEqual(check(run(jobs=4)), {'launched_peak': 4, 'running_peak': 4})
        self.assertEqual(check(run('mixed-application'), 'mixed-application')['running_peak'], 1)
        check(run('application-hit'), 'application-hit')

    def test_rejects_a_missing_output(self):
        observed = run()
        del observed.outputs['Q1']
        with self.assertRaisesRegex(ValueError, 'Q1: output'):
            check(observed)

    def test_rejects_a_wrong_receipt(self):
        observed = run()
        stale = Oracle('B').receipts['P2']
        observed.receipts['P2'] = stale
        with self.assertRaisesRegex(ValueError, 'P2: receipt'):
            check(observed)

    def test_rejects_one_extra_worker(self):
        observed = run('mixed-application')
        launches, traces = schedule(('L0', 'L1', 'P0', 'Q0', 'F'), 4)
        observed.summary['launches'] = launches
        observed.traces.clear()
        observed.traces.update(traces)
        with self.assertRaisesRegex(ValueError, 'launched'):
            check(observed, 'mixed-application')

    def test_rejects_a_task_started_before_its_input_finished(self):
        observed = run(jobs=1)
        launches = {launch['task']: launch for launch in observed.summary['launches']}
        launches['P0'].update(spawned=launches['L1']['reaped'] - 5)
        observed.traces['P0'].update(start=launches['L1']['reaped'] - 4)
        with self.assertRaisesRegex(ValueError, 'P0 started before its input L1'):
            check(observed, jobs=1)

    def test_rejects_jobs_four_that_never_overlapped(self):
        with self.assertRaisesRegex(ValueError, 'never ran two workers'):
            check(run(jobs=1), jobs=4)

    def test_rejects_more_live_workers_than_jobs(self):
        with self.assertRaisesRegex(ValueError, '4 workers live at once with jobs 1'):
            check(run(jobs=4), jobs=1)

    def test_rejects_a_failed_driver_and_the_wrong_version(self):
        failed = run()
        with self.assertRaisesRegex(ValueError, 'driver exit 1'):
            check(Observed(1, 'worker-dag: failed: L3', failed.summary, failed.outputs, failed.receipts, failed.traces))
        with self.assertRaisesRegex(ValueError, 'L0: output'):
            check(run(), version='B')

    def test_edit_changes_every_output(self):
        a, b = Oracle('A'), Oracle('B')
        for task in TASKS:
            self.assertTrue(b.outputs[task].startswith(f'{task} B\n'.encode()))
            self.assertNotEqual(a.outputs[task].split(b'\n', 1)[1], b.outputs[task].split(b'\n', 1)[1])


class FailedLeafTest(unittest.TestCase):
    def failed(self):
        observed = run()
        blocked = ('P1', 'Q0', 'F')
        for task in ('L3',) + blocked:
            del observed.outputs[task], observed.receipts[task], observed.traces[task]
        launches = [launch for launch in observed.summary['launches'] if launch['task'] not in blocked]
        next(launch for launch in launches if launch['task'] == 'L3')['status'] = 3
        summary = {'launches': launches, 'current': [], 'failed': ['L3'], 'blocked': list(blocked)}
        return Observed(1, 'worker-dag: failed: L3; blocked: P1, Q0, F\n', summary, observed.outputs,
                        observed.receipts, observed.traces)

    def test_accepts_blocked_dependents_and_completed_independent_work(self):
        self.assertEqual(worker_dag.verify_failed_leaf(self.failed(), ())['blocked'], ['F', 'P1', 'Q0'])

    def test_rejects_missing_independent_work_a_stray_worker_and_an_unnamed_failure(self):
        observed = self.failed()
        del observed.outputs['I']
        with self.assertRaisesRegex(ValueError, 'I: output'):
            worker_dag.verify_failed_leaf(observed, ())
        with self.assertRaisesRegex(ValueError, 'outlived'):
            worker_dag.verify_failed_leaf(self.failed(), (4242,))
        quiet = self.failed()
        with self.assertRaisesRegex(ValueError, 'stderr'):
            worker_dag.verify_failed_leaf(Observed(1, '', quiet.summary, quiet.outputs, quiet.receipts, quiet.traces), ())


class CacheEvidenceTest(unittest.TestCase):
    driver = ('d' * 64 + '.whole.xshprep', (100, 1, 5))
    worker = ('w' * 64 + '.whole.xshprep', (300, 2, 6))

    def test_states_follow_the_directory(self):
        primed = dict([self.driver, self.worker])
        self.assertEqual(cache_evidence('empty', {}, primed, {})['images_added'], sorted(primed))
        self.assertEqual(cache_evidence('primed', primed, dict(primed), {})['bytes_after'], 400)
        edited = {**primed, 'e' * 64 + '.whole.xshprep': (310, 3, 7)}
        self.assertEqual(len(cache_evidence('edited', primed, edited, {})['images_added']), 1)
        self.assertIsNone(cache_evidence('off', {}, {}, {})['runtime_receipt'])

    def test_manifests_are_not_counted_as_images(self):
        manifests = {'m' * 64 + '.manifest.xshprep': (50, 4, 9), 'n' * 64 + '.manifest.xshprep': (50, 5, 9)}
        primed = {**dict([self.driver, self.worker]), **manifests}
        self.assertEqual(cache_evidence('empty', {}, primed, {})['images_before'], 0)
        self.assertEqual(len(cache_evidence('empty', {}, primed, {})['images_added']), 2)
        self.assertEqual(cache_evidence('primed', primed, dict(primed), {})['images_before'], 2)

    def test_rejects_a_label_the_directory_contradicts(self):
        primed = dict([self.driver, self.worker])
        with self.assertRaisesRegex(ValueError, 'replaced'):
            cache_evidence('primed', primed, {**primed, self.worker[0]: (300, 9, 8)}, {})
        with self.assertRaisesRegex(ValueError, 'empty cache'):
            cache_evidence('empty', {}, dict([self.driver]), {})
        with self.assertRaisesRegex(ValueError, 'default cache'):
            cache_evidence('off', {}, {}, {'xsh': (0, 1, 1)})
        with self.assertRaisesRegex(ValueError, 'partial'):
            cache_evidence('empty', {}, {**primed, '.x.1.2.tmp': (1, 4, 4)}, {})


    @staticmethod
    def receipt(policy='directory', lookup='hit', store='none'):
        return {'receipt': 'xsh-prepared-cache', 'version': 1, 'pid': 1, 'policy': policy,
                'entry': {'lookup': lookup, 'store': store}, 'modules': {}}

    def test_receipts_join_the_directory_evidence(self):
        primed = dict([self.driver, self.worker])
        hits = [self.receipt()] * 3
        evidence = cache_evidence('primed', primed, dict(primed), {}, hits, 3)
        self.assertEqual(evidence['runtime_receipt'], {'processes': 3, 'entries': {'hit/none': 3}})
        self.assertEqual(evidence['evidence'], 'directory and runtime receipts')
        stores = [self.receipt(lookup='miss', store='stored')] * 2 + [self.receipt()]
        self.assertEqual(cache_evidence('empty', {}, primed, {}, stores, 3)['runtime_receipt']['entries'],
                         {'hit/none': 1, 'miss/stored': 2})
        off = cache_evidence('off', {}, {}, {}, [self.receipt('off', 'disabled')] * 2, 2)
        self.assertEqual(off['runtime_receipt']['entries'], {'disabled/none': 2})
        self.assertIn('directory only', cache_evidence('off', {}, {}, {})['evidence'])

    def test_rejects_receipts_that_contradict_the_label(self):
        primed = dict([self.driver, self.worker])
        with self.assertRaisesRegex(ValueError, 'contradict the primed cache'):
            cache_evidence('primed', primed, dict(primed), {}, [self.receipt(lookup='miss', store='stored')], 1)
        with self.assertRaisesRegex(ValueError, 'contradict the empty cache'):
            cache_evidence('empty', {}, primed, {}, [self.receipt()], 1)
        with self.assertRaisesRegex(ValueError, 'policy directory under the off cache'):
            cache_evidence('off', {}, {}, {}, [self.receipt(lookup='disabled')], 1)
        with self.assertRaisesRegex(ValueError, 'reports rejected'):
            cache_evidence('empty', {}, primed, {}, [self.receipt(lookup='rejected', store='stored')], 1)
        with self.assertRaisesRegex(ValueError, 'store_failed'):
            cache_evidence('empty', {}, primed, {}, [self.receipt(lookup='miss', store='store_failed')], 1)
        with self.assertRaisesRegex(ValueError, '2 runtime receipts for 3'):
            cache_evidence('primed', primed, dict(primed), {}, [self.receipt()] * 2, 3)


class LaunchTest(unittest.TestCase):
    def test_publishes_counts_completed_renames_per_image(self):
        with tempfile.TemporaryDirectory() as directory:
            trace = Path(directory) / 'trace'
            trace.write_text('11 renameat(3, ".a.whole.xshprep.11.5.tmp", 3, "a.whole.xshprep") = 0\n'
                             '12 renameat2(3, ".a.whole.xshprep.12.6.tmp", 3, "a.whole.xshprep", 0) = 0\n'
                             '13 renameat(3, ".a.whole.xshprep.13.7.tmp", 3, "a.whole.xshprep") = -1 EXDEV (x)\n'
                             '14 renameat(3, ".e.xshexe.14.8.tmp", 3, "e.xshexe") = 0\n')
            self.assertEqual(worker_dag.publishes(trace), {'a.whole.xshprep': {11, 12}})

    def test_the_row_policy_is_applied_whatever_the_caller_sets(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            xsh = root / 'xsh'
            xsh.write_text('#!/bin/sh\nprintf \'{"policy": "%s", "worker": "%s"}\' "${XSH_PREPARED_CACHE-unset}" "$4"\n')
            xsh.chmod(0o755)
            (root / 'work').mkdir()
            for caller in (None, '/var/tmp/caller-prepared-cache'):
                for policy in ('off', str(root / 'cache')):
                    with self.subTest(caller=caller, policy=policy), patch.dict(os.environ):
                        os.environ.pop('XSH_PREPARED_CACHE', None)
                        if caller is not None:
                            os.environ['XSH_PREPARED_CACHE'] = caller
                        done = worker_dag.launch_driver(xsh, root / 'program', root / 'work', 1, policy,
                                                        root / 'xdg', False)
                        self.assertEqual(json.loads(done.stdout), {'policy': policy, 'worker': str(xsh)})


class GeneratorTest(unittest.TestCase):
    def test_closure_shape_and_inputs_are_fixed(self):
        modules = worker_dag.closure_modules()
        self.assertEqual(len(modules), 32)
        self.assertEqual(modules, worker_dag.closure_modules())
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            worker_dag.write_program(root / 'program', 'A')
            worker_dag.write_inputs(root / 'work')
            self.assertEqual(len(list((root / 'program/lib').iterdir())), 34)
            graph = json.loads((root / 'work/graph.json').read_text())
            self.assertEqual([task['name'] for task in graph], list(TASKS))
            self.assertEqual(sum(task['input'] is not None for task in graph), 9)
            self.assertIn('export const VERSION = "A"', (root / 'program/lib/version.xsh').read_text())
            worker_dag.edit_version(root / 'program', 'B')
            self.assertIn('export const VERSION = "B"', (root / 'program/lib/version.xsh').read_text())


if __name__ == '__main__':
    unittest.main()
