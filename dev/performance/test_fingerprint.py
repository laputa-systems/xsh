import hashlib
import os
from pathlib import Path
import tempfile
import unittest

from dev.performance import fingerprint, fingerprint_oracle as oracle


class OracleTest(unittest.TestCase):
    def test_tree_encoding_is_pre_order_sorted_lstat_and_masked(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / 'root'
            root.mkdir()
            (root / 'b').write_bytes(b'xy')
            (root / 'b').chmod(0o4755)
            (root / 'a').mkdir()
            (root / 'a/f').write_bytes(b'')
            (root / 'a/f').chmod(0o600)
            (root / 'a').chmod(0o2750)
            (root / 'L').symlink_to('../outside')
            root.chmod(0o755)
            stream = (b'D . 755\n' b'L ./L 777 ../outside\n' b'D ./a 2750\n' b'F ./a/f 600 0\n'
                      b'F ./b 4755 2\nxy')
            digest, logical = oracle.tree_fingerprint(os.fsencode(root))
            self.assertEqual(digest, hashlib.sha256(stream).hexdigest())
            self.assertEqual(logical, len(stream))
            self.assertEqual(oracle.manifest(os.fsencode(root)),
                             'L\tlink\t777\t../outside\t\na\tdir\t2750\t\t\n'
                             f'a/f\tfile\t600\t\t{hashlib.sha256(b"").hexdigest()}\n'
                             f'b\tfile\t4755\t\t{hashlib.sha256(b"xy").hexdigest()}\n')

    def test_sparse_claim_hashes_only_the_header(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'image'
            with path.open('wb') as output:
                output.truncate(1 << 20)
            path.chmod(0o644)
            self.assertEqual(oracle.tree_fingerprint(os.fsencode(path), sparse=True)[0],
                             hashlib.sha256(b'F . 644 1048576\n').hexdigest())


class FixtureTest(unittest.TestCase):
    def test_witness_mutations_change_the_oracle(self):
        with tempfile.TemporaryDirectory() as directory:
            root = fingerprint.generate(Path(directory), ('metadata',))['metadata']
            seen = {oracle.tree_fingerprint(os.fsencode(root))[0]}
            (root / 'share/README').chmod(0o644)
            seen.add(oracle.tree_fingerprint(os.fsencode(root))[0])
            (root / 'etc/app/config').write_bytes(b'key = other\n')
            seen.add(oracle.tree_fingerprint(os.fsencode(root))[0])
            (root / 'link-internal').unlink()
            (root / 'link-internal').symlink_to('etc/app/empty')
            seen.add(oracle.tree_fingerprint(os.fsencode(root))[0])
            self.assertEqual(len(seen), 4)

    def test_metadata_fixture_covers_the_required_entries(self):
        with tempfile.TemporaryDirectory() as directory:
            root = fingerprint.generate(Path(directory), ('metadata',))['metadata']
            lines = oracle.manifest(os.fsencode(root)).splitlines()
            kinds = {line.split('\t')[0]: line.split('\t')[1:4] for line in lines}
            self.assertEqual(kinds['link-outside'], ['link', '777', '/etc/hostname'])
            self.assertEqual(kinds['link-dangling'][0], 'link')
            self.assertEqual(kinds['share/empty-dir'], ['dir', '755', ''])
            self.assertEqual(kinds['bin/tool'][:2], ['file', '755'])
            self.assertEqual(kinds['etc/app/empty'][:2], ['file', '600'])


class DecisionTest(unittest.TestCase):
    @staticmethod
    def row(shape, name, instructions, rss, spooled=0, logical=100):
        return {'shape': shape, 'row': name, 'logical_bytes': logical,
                'median': {'instructions': instructions, 'peak_rss_kib': rss, 'spooled': spooled}}

    def test_no_condition_holds_for_a_bounded_streaming_consumer(self):
        rows = [self.row(shape, 'path-hash', 100, 30_000) for shape in fingerprint.PAYLOAD_SHAPES]
        rows += [self.row(shape, 'confined-read', 149, 31_000) for shape in fingerprint.PAYLOAD_SHAPES]
        self.assertEqual(fingerprint.decide(rows), [])

    def test_each_condition_is_reported(self):
        rows = [self.row(shape, 'path-hash', 100, 30_000) for shape in fingerprint.PAYLOAD_SHAPES]
        rows += [self.row('single-16', 'spool', 100, 30_000, spooled=100),
                 self.row('single-150', 'spool', 100, 30_000, spooled=99),
                 self.row('many-2400', 'confined-read', 150, 30_000),
                 self.row('single-16', 'confined-read', 100, 60_000),
                 self.row('single-150', 'confined-read', 100, 330_000)]
        held = fingerprint.decide(rows)
        self.assertEqual(len(held), 3)
        self.assertTrue(any('1.50x' in line for line in held))
        self.assertTrue(any('peak RSS' in line for line in held))
        self.assertTrue(any('single-16/spool: spooled' in line for line in held))


if __name__ == '__main__':
    unittest.main()
