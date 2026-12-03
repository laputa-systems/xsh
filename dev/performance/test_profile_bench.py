import json
import os
import select
import signal
import subprocess
import sys
from pathlib import Path
import tempfile
import unittest
from unittest.mock import MagicMock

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
