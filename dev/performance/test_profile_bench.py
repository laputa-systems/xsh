import fcntl
import json
import os
import select
import signal
import subprocess
import sys
from pathlib import Path
import tempfile
import unittest
from unittest.mock import MagicMock, patch

from dev.performance import core_bench, profile_bench, workloads


class ProfileBenchTests(unittest.TestCase):
    def test_frozen_matrix_has_no_duplicate_names(self):
        names = profile_bench.frozen_names()
        self.assertEqual(len(names), len(set(names)))
        fixture = MagicMock()
        fixture.__truediv__.return_value = fixture
        fixture.read_bytes.return_value = b''
        self.assertEqual(names, tuple(case.name for case in workloads.frozen_workloads(fixture)))

    def test_interrupt_stops_child_and_preserves_signal_exit(self):
        with tempfile.TemporaryDirectory(dir=core_bench.ROOT / '.work/tmp') as tmp:
            root = Path(tmp)
            fifo = root / 'ready'
            os.mkfifo(fifo)
            child = root / 'xsh'
            child.write_text(f"#!{sys.executable}\nimport os,signal\nf=os.open({str(fifo)!r},os.O_WRONLY)\nos.write(f,str(os.getpid()).encode())\nos.close(f)\nsignal.pause()\n")
            child.chmod(0o755)
            reader = os.open(fifo, os.O_RDONLY | os.O_NONBLOCK)
            process = subprocess.Popen([sys.executable, '-B', '-m', 'dev.performance.core_bench',
                                        '--xsh', str(child), '--case', 'core-wc-small'],
                                       cwd=core_bench.ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            try:
                ready, _, _ = select.select([reader], [], [], 20)
                self.assertTrue(ready, 'benchmark child did not start')
                child_pid = int(os.read(reader, 64))
                process.send_signal(signal.SIGTERM)
                _, stderr = process.communicate(timeout=20)
                self.assertEqual(process.returncode, -signal.SIGTERM)
                self.assertIn(b'measurement interrupted', stderr)
                with self.assertRaises(ProcessLookupError):
                    os.kill(child_pid, 0)
            finally:
                os.close(reader)
                if process.poll() is None:
                    process.kill()
                    process.wait()

    def test_lock_covers_execution_but_not_effect_snapshots(self):
        with tempfile.TemporaryDirectory(dir=core_bench.ROOT / '.work/tmp') as tmp:
            root = Path(tmp)
            lock = root / 'window.lock'
            lock.touch()
            states = []
            def probe(label):
                with lock.open('a') as handle:
                    try:
                        fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                        states.append((label, False))
                        fcntl.flock(handle, fcntl.LOCK_UN)
                    except BlockingIOError:
                        states.append((label, True))
            def snapshot(_directory):
                probe('snapshot')
                return {}
            def execute(*_args):
                probe('execute')
                return core_bench.Sample(1.0, 1.0, None), subprocess.CompletedProcess([], 0, b'ok', b'')
            case = core_bench.Command('case', b'ok', ('unused',))
            with patch.object(core_bench, 'snapshot', side_effect=snapshot), patch.object(core_bench, 'execute', side_effect=execute):
                core_bench.measure('', case, root, window_lock=lock)
            self.assertEqual(states, [('snapshot', False), ('execute', True), ('snapshot', False)])

    def test_help_exits_successfully_for_both_entry_points(self):
        for module in ('core_bench', 'profile_bench'):
            result = subprocess.run([sys.executable, '-B', '-m', f'dev.performance.{module}', '--help'],
                                    cwd=core_bench.ROOT, capture_output=True, timeout=20)
            self.assertEqual(result.returncode, 0)
            self.assertIn(b'usage:', result.stdout)
            help_text = b' '.join(result.stdout.split())
            self.assertIn(b'Ctrl-C cancels the run and cleans temporary work', help_text)
            self.assertIn(b'second Ctrl-C forces exit', help_text)
            self.assertIn(b'SIGINT exits 130', help_text)
            self.assertIn(b'other handled signals exit 128 plus the signal number', help_text)
            self.assertEqual(result.stderr, b'')

    def test_signal_after_spawn_cleans_child_for_both_entry_points(self):
        with tempfile.TemporaryDirectory(dir=core_bench.ROOT / '.work/tmp') as tmp:
            root = Path(tmp)
            child = root / 'xsh'
            child.write_text(f"#!{sys.executable}\nimport signal\nsignal.pause()\n")
            child.chmod(0o755)
            for module in ('core_bench', 'profile_bench'):
                for second in (False, True):
                    with self.subTest(module=module, second=second):
                        pidfile = root / 'pid'
                        pidfile.unlink(missing_ok=True)
                        script = f"""
import os, signal
from pathlib import Path
from dev.performance import core_bench, profile_bench
real = core_bench.subprocess.Popen
def spawn(*args, **kwargs):
    process = real(*args, **kwargs)
    Path({str(pidfile)!r}).write_text(str(process.pid))
    os.kill(os.getpid(), signal.SIGTERM)
    return process
core_bench.subprocess.Popen = spawn
if {second!r}:
    terminate = core_bench.owned.terminate_process_group
    def terminate_again(process):
        result = terminate(process)
        os.kill(os.getpid(), signal.SIGINT)
        return result
    core_bench.owned.terminate_process_group = terminate_again
if {module!r} == 'core_bench':
    entry = lambda: core_bench.main(['--xsh', {str(child)!r}, '--case', 'core-wc-small'])
else:
    entry = lambda: profile_bench.main(['--xsh', {str(child)!r}, '--xsht', {str(child)!r}, '--case', 'core-wc-small'])
raise SystemExit(core_bench.cli(entry))
"""
                        result = subprocess.run([sys.executable, '-B', '-c', script], cwd=core_bench.ROOT,
                                                capture_output=True, timeout=20)
                        self.assertEqual(result.returncode, -signal.SIGINT if second else -signal.SIGTERM)
                        with self.assertRaises(ProcessLookupError):
                            os.kill(int(pidfile.read_text()), 0)

    def test_empty_attribution_requires_explicit_permission(self):
        report = {'format': 'xsht-profile/1', 'complete': True, 'execution_status': 0,
                  'completeness': {'dropped': 0, 'mode': 'attribution', 'opaque_regions': []}, 'sites': [], 'stages': [], 'critical_path': [], 'edges': [],
                  'critical_path_kind': 'dominant-aggregate-stack', 'unobserved': []}
        with tempfile.TemporaryDirectory(dir=core_bench.ROOT / '.work/tmp') as tmp:
            path = Path(tmp) / 'report.json'
            path.write_text(json.dumps(report))
            with self.assertRaisesRegex(ValueError, 'no attribution'):
                profile_bench.profile_report(path, False)
            self.assertEqual(profile_bench.profile_report(path, True)['attribution'], 'absent')
            report['completeness']['dropped'] = 1
            path.write_text(json.dumps(report))
            with self.assertRaisesRegex(ValueError, 'incomplete'):
                profile_bench.profile_report(path, True)
            report['completeness']['dropped'] = 0
            for invalid in (1, None, False, -1):
                report['completeness']['omitted_path_calls'] = invalid
                path.write_text(json.dumps(report))
                with self.assertRaisesRegex(ValueError, 'incomplete'):
                    profile_bench.profile_report(path, True)
            report['completeness']['omitted_path_calls'] = 0
            report['edges'] = [{'caller': 0, 'callee': 0, 'calls': 1}]
            path.write_text(json.dumps(report))
            with self.assertRaisesRegex(ValueError, 'call graph'):
                profile_bench.profile_report(path, True)
            path.write_text('{"format": "xsht-profile/1", "format": "xsht-profile/1"}')
            with self.assertRaisesRegex(ValueError, 'duplicate'):
                profile_bench.profile_report(path, True)
            path.write_text('{')
            with self.assertRaisesRegex(ValueError, 'invalid profile'):
                profile_bench.profile_report(path, True)


if __name__ == '__main__':
    unittest.main()
