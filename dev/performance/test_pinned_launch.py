import hashlib
from pathlib import Path
import subprocess
import tempfile
import unittest

from dev.performance.pinned_launch import LAUNCHER


class LauncherTest(unittest.TestCase):
    def launch(self, product: Path, record: str):
        lock = product.parent / 'lock'
        lock.write_text(record)
        return subprocess.run([str(LAUNCHER), str(lock), str(product), 'one', 'two'], capture_output=True, timeout=30)

    def test_execs_only_a_runtime_with_the_pinned_length_and_digest(self):
        with tempfile.TemporaryDirectory() as directory:
            product = Path(directory) / 'runtime'
            product.write_text('#!/bin/sh\nprintf "%s|" "$@"\n')
            product.chmod(0o700)
            data = product.read_bytes()
            digest = hashlib.sha256(data).hexdigest()
            self.assertEqual(self.launch(product, f'{len(data)} {digest}\n').stdout, b'one|two|')
            for record in (f'{len(data) + 1} {digest}\n', f'{len(data)} {"0" * 64}\n', f'{len(data)} {digest} x\n'):
                with self.subTest(record=record):
                    refused = self.launch(product, record)
                    self.assertEqual((refused.returncode, refused.stdout), (1, b''))
                    self.assertIn(b'pinned-launch:', refused.stderr)


if __name__ == '__main__':
    unittest.main()
