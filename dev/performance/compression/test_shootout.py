from pathlib import Path
from tempfile import TemporaryDirectory
import gzip
import os
import unittest

from dev.performance.compression import reference
from dev.performance.compression.shootout import LEVELS, Shootout, check_publication, timestamp_file


class CodecContracts(unittest.TestCase):
    def test_independent_gzip_rejects_wrong_output_and_crc(self):
        plain = b'laputa package\n' * 10
        encoded = gzip.compress(plain, compresslevel=6, mtime=0)
        with TemporaryDirectory(dir=Path(__file__).resolve().parents[3] / '.work/tmp') as tmp:
            self.assertEqual(reference.validate('gzip', encoded, plain, None, Path(tmp))['mtime'], 0)
            with self.assertRaisesRegex(ValueError, 'independent decode differs'):
                reference.validate('gzip', encoded, plain[:-1], None, Path(tmp))
            damaged = bytearray(encoded)
            damaged[-8] ^= 1
            with self.assertRaises(gzip.BadGzipFile):
                reference.validate('gzip', damaged, plain, None, Path(tmp))

    def test_publication_rejects_changed_access_time(self):
        with TemporaryDirectory() as tmp:
            published = Path(tmp) / 'output'
            timestamp_file(published, b'data')
            original = check_publication(published)
            os.utime(published, ns=(original['atime_ns'] - 1, original['mtime_ns']))
            if published.stat().st_atime_ns == original['atime_ns']:
                os.utime(published, ns=(original['atime_ns'] - 1_000_000_000, original['mtime_ns']))
            with self.assertRaisesRegex(ValueError, 'published mode, atime or mtime'):
                check_publication(published)

    def test_fast_level_must_fit_every_tuning_file(self):
        run = Shootout.__new__(Shootout)
        run.products = {'xsh': ()}
        run.manifest = {'fast': {'held_out': False}, 'large': {'held_out': False}, 'held': {'held_out': True}}
        run.tune, run.budgets = {}, {}
        for codec, levels in LEVELS.items():
            for name in run.manifest:
                run.budgets[name, codec] = 100
                for level in levels:
                    size = 101 if name == 'large' and level < 6 else 100
                    run.tune['xsh', codec, level, name] = [{'output_bytes': size, 'wall_ns': level}]
        self.assertEqual(run.select(), {('xsh', 'gzip'): 6, ('xsh', 'zstd'): 6})
        run.budgets['large', 'gzip'] = 0
        self.assertIsNone(run.select()['xsh', 'gzip'])
