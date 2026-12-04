import os
from pathlib import Path
import subprocess
import signal
import select
import threading
import time
import tempfile
import unittest


BUN = os.environ.get('BUN_CODEC_TEST_BINARY')
ADAPTER = Path(__file__).resolve().parent / 'bun' / 'adapter.mjs'


@unittest.skipUnless(BUN, 'set BUN_CODEC_TEST_BINARY to the Bun executable')
class StreamingCleanupTest(unittest.TestCase):
    def run_adapter(self, *args, input_bytes=None):
        return subprocess.run(
            [BUN, str(ADAPTER), *args], input=input_bytes,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=20,
        )

    def test_failed_decode_preserves_destination_and_removes_temporary_file(self):
        for codec in ('gzip', 'zstd'):
            encoded = self.run_adapter('stream', 'compress', codec, 'default', '-', '-', input_bytes=b'data' * 100)
            self.assertEqual(encoded.returncode, 0, encoded.stderr)
            for mode in ('file', 'repeat-file'):
                for bad in (b'invalid frame', encoded.stdout[:-3]):
                    with self.subTest(codec=codec, mode=mode, input=bad[:8]):
                        with tempfile.TemporaryDirectory() as directory:
                            root = Path(directory)
                            source = root / 'source'
                            destination = root / 'destination'
                            source.write_bytes(bad)
                            destination.write_bytes(b'preserve this')
                            args = [mode, 'decompress', codec, 'default', str(source), str(destination)]
                            if mode == 'repeat-file':
                                args.append('2')
                            result = self.run_adapter(*args)
                            self.assertNotEqual(result.returncode, 0)
                            self.assertEqual(destination.read_bytes(), b'preserve this')
                            self.assertEqual(set(root.iterdir()), {source, destination})
                            self.assertEqual(result.stdout, b'')


    def test_help_and_usage(self):
        for argument in ('-h', '--help'):
            result = self.run_adapter(argument)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn(b'Usage:', result.stdout)
        for arguments in ((), ('file', 'compress', 'gzip', 'default', '-', '-'),
                          ('file', 'compress', 'brotli', 'default', 'in', 'out')):
            result = self.run_adapter(*arguments)
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertNotIn(b'    at ', result.stderr)

    @unittest.skipUnless(hasattr(os, 'mkfifo'), 'requires POSIX FIFO')
    def test_file_stream_signal_death_and_interrupt_cleanup(self):
        for signum in (signal.SIGINT, signal.SIGTERM):
            for codec in ('gzip', 'zstd'):
                with self.subTest(signal=signum, codec=codec), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    source = root / 'source'
                    destination = root / 'destination'
                    os.mkfifo(source)
                    destination.write_bytes(b'preserve this')
                    release = threading.Event()
                    def feed():
                        with source.open('wb', buffering=0) as stream:
                            stream.write(b'partial input')
                            release.wait(10)
                    writer = threading.Thread(target=feed, daemon=True)
                    process = subprocess.Popen([BUN, str(ADAPTER), 'file', 'compress', codec, 'default', str(source), str(destination)], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                    writer.start()
                    try:
                        deadline = time.monotonic() + 5
                        while not list(root.glob('.destination.codec-*')):
                            if process.poll() is not None or time.monotonic() >= deadline:
                                self.fail('adapter did not create its temporary output')
                            time.sleep(0.01)
                        process.send_signal(signum)
                        stdout, stderr = process.communicate(timeout=5)
                        self.assertEqual(process.returncode, -signum, stderr)
                        self.assertEqual(stdout, b'')
                        self.assertEqual(destination.read_bytes(), b'preserve this')
                        if signum == signal.SIGINT:
                            self.assertEqual(set(root.iterdir()), {source, destination})
                    finally:
                        release.set()
                        if process.poll() is None:
                            process.kill()
                            process.communicate()
                        writer.join(timeout=5)


    def test_interrupt_while_streaming_stdin_preserves_signal_death(self):
        for codec in ('gzip', 'zstd'):
            with self.subTest(codec=codec):
                process = subprocess.Popen([BUN, str(ADAPTER), 'stream', 'compress', codec, 'default', '-', '-'],
                                           stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                try:
                    process.stdin.write(b'a' * 262144)
                    process.stdin.flush()
                    self.assertTrue(select.select([process.stdout], [], [], 5)[0], 'stream did not begin')
                    process.send_signal(signal.SIGINT)
                    process.wait(timeout=5)
                    _, stderr = process.communicate()
                    self.assertEqual(process.returncode, -signal.SIGINT, stderr)
                    self.assertIn(b'interrupted', stderr)
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.communicate()

    def test_sigterm_keeps_default_signal_death_for_streaming(self):
        process = subprocess.Popen([BUN, str(ADAPTER), 'stream', 'compress', 'gzip', 'default', '-', '-'],
                                   stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            process.stdin.write(b'a' * 262144)
            process.stdin.flush()
            self.assertTrue(select.select([process.stdout], [], [], 5)[0], 'stream did not begin')
            process.send_signal(signal.SIGTERM)
            process.wait(timeout=5)
            self.assertEqual(process.returncode, -signal.SIGTERM)
        finally:
            if process.poll() is None:
                process.kill()
            process.communicate()


if __name__ == '__main__':
    unittest.main()
