from argparse import Namespace
from contextlib import redirect_stdout
from hashlib import sha256
from io import StringIO
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from dev.performance.compression import backend, corpus, gzip_levels


FIXTURE = b'package metadata\n' * 8

RECORD = '''import json, os
from pathlib import Path

def record(event):
    with Path(os.environ['MASK_LOG']).open('a') as log:
        print(json.dumps([event, sorted(os.sched_getaffinity(0))]), file=log)
'''


def materialize(directory, _xsh, _laputa):
    directory.mkdir()
    (directory / 'mixed-logs').write_bytes(FIXTURE)
    return {'mixed-logs': {'held_out': False, 'bytes': len(FIXTURE), 'sha256': sha256(FIXTURE).hexdigest()}}


@unittest.skipUnless(hasattr(os, 'sched_getaffinity'), 'requires Linux CPU affinity')
class CompressionAffinity(unittest.TestCase):
    def check_driver(self, run, child_source, args):
        host = sorted(os.sched_getaffinity(0))
        if len(host) < 2:
            self.skipTest('requires two available CPUs')
        cpu = host[-1]
        with TemporaryDirectory() as directory:
            root = Path(directory)
            probe = root / 'probe'
            ready = root / 'perf-gate-ready'
            log = root / 'masks.jsonl'
            scripts = {probe: child_source, ready: "record('readiness')\n"}
            for path, code in scripts.items():
                path.write_text('#!/usr/bin/env python3\n' + RECORD + code)
                path.chmod(0o700)
            env = {'PATH': f'{root}:{os.environ["PATH"]}', 'MASK_LOG': str(log)}
            with patch.dict(os.environ, env), patch.object(corpus, 'materialize', materialize):
                run(args(root, cpu, probe))
            rows = [json.loads(line) for line in log.read_text().splitlines()]
        first = rows.index(['readiness', host])
        self.assertEqual(rows[-1], ['readiness', host])
        self.assertTrue(rows[first + 1:-1])
        self.assertTrue(all(row == ['child', [cpu]] for row in rows[first + 1:-1]), rows)
        self.assertEqual(sorted(os.sched_getaffinity(0)), host)

    def test_gzip_product_children_inherit_only_the_measurement_cpu(self):
        checkout = Path(__file__).resolve().parents[3]
        revision = subprocess.check_output(('git', '-C', checkout, 'rev-parse', 'HEAD'), text=True).strip()

        def args(root, cpu, probe):
            digest = gzip_levels.shootout.file_digest(probe)
            return Namespace(xsh=probe, bun=probe, xsh_sha256=digest, bun_sha256=digest, xsh_source=checkout,
                             xsh_revision=revision, laputa=root, out=root / 'out', lock=root / 'lock',
                             cpu=cpu, pairs=1, parity_only=False)

        self.check_driver(gzip_levels.sweep, '''
import gzip, sys
record('child')
sys.stdout.buffer.write(gzip.compress(sys.stdin.buffer.read(), mtime=0))
''', args)

    def test_backend_probe_inherits_only_the_measurement_cpu(self):
        def args(root, cpu, probe):
            return Namespace(xsh=root, laputa=root, probe=probe, ruzstd=probe, out=root / 'out',
                             lock=root / 'lock', cpu=cpu, smoke=False)

        with patch.object(backend, 'levels', {'gzip': (6,)}), patch.object(backend, 'modes', ('archive',)):
            with redirect_stdout(StringIO()):
                self.check_driver(backend.run, '''
import gzip, sys
record('child')
_, codec, direction, mode, level, source, plain, output, iterations = sys.argv
data = Path(source).read_bytes()
result = gzip.compress(data, mtime=0) if direction == 'encode' else gzip.decompress(data)
Path(output).write_bytes(result)
print(json.dumps({'input_bytes': len(data), 'warm_ns': [1] * (int(iterations) - 1)}))
''', args)
