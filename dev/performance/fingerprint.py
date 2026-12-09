"""Measure ownership fingerprinting and confined per-file hashing (XSH-241).

Generates fixtures under scratch, computes every expected output with the
independent streaming oracle in `fingerprint_oracle.py` before timing, then
runs each row in rotating order under `perf stat -e instructions:u` and
`/usr/bin/time`. Every run must exit 0, write nothing to stderr and print the
oracle's exact output. Rows:

- `oracle`: the Python streaming oracle doing the same work.
- `path-hash`: `hash.sha256(path)` over the same regular files, the native
  64 KiB reader with no traversal.
- `spool`: usr's shape, every header and body copied into a scratch spool that
  is then hashed by path.
- `confined-read`: Laputa's shape, each file read whole through `FsRoot`.
- `stream`: usr's fingerprint as one `hash.digest_stream` over a producer that
  yields headers and delegates `FsRoot.read_chunks` bodies.
- `confined-stream`: Laputa's manifest with each file hashed by
  `hash.digest_stream(root.read_chunks(rel)?, "sha256")`.
"""

import argparse
from dataclasses import dataclass
import json
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
import tempfile

from dev.performance import fingerprint_oracle as oracle
from dev.performance import fresh_source

ROOT = Path(__file__).resolve().parents[2]
PROGRAMS = ROOT / 'dev/performance/fingerprint'
BLOCK = bytes(range(256)) * 256
MIB = 1024 * 1024
MANY_FILES = 2400
MANY_DIRS = 24
PAYLOAD_SHAPES = {'single-16': 16, 'single-150': 150, 'many-2400': 150}
SHAPES = (*PAYLOAD_SHAPES, 'metadata', 'sparse')
TREE_ROWS = ('oracle-tree', 'spool', 'stream')
MANIFEST_ROWS = ('oracle-manifest', 'path-hash', 'confined-read', 'confined-stream')
ROWS = (*TREE_ROWS, *MANIFEST_ROWS)
RSS_GROWTH_KIB = 64 * 1024
CONSUMER_ROWS = ('spool', 'confined-read', 'stream', 'confined-stream')


def _write_file(path: Path, blocks: int, rotate: int, mode: int) -> None:
    block = BLOCK[rotate:] + BLOCK[:rotate]
    with path.open('wb') as output:
        for _ in range(blocks):
            output.write(block)
    path.chmod(mode)


def _metadata_tree(root: Path) -> None:
    (root / 'bin').mkdir()
    _write_file(root / 'bin/tool', 1, 1, 0o755)
    _write_file(root / 'bin/setuid', 1, 2, 0o4755)
    (root / 'etc/app/conf.d').mkdir(parents=True)
    (root / 'etc/app/config').write_bytes(b'key = value\n')
    (root / 'etc/app/config').chmod(0o640)
    (root / 'etc/app/empty').write_bytes(b'')
    (root / 'etc/app/empty').chmod(0o600)
    (root / 'etc/app/conf.d').chmod(0o2750)
    (root / 'share/empty-dir').mkdir(parents=True)
    (root / 'share/sticky').mkdir()
    (root / 'share/sticky').chmod(0o1777)
    (root / 'share/README').write_bytes(b'readme\n')
    (root / 'share/README').chmod(0o444)
    (root / 'link-internal').symlink_to('etc/app/config')
    (root / 'link-dangling').symlink_to('missing/target')
    (root / 'link-outside').symlink_to('/etc/hostname')
    for directory in (root, root / 'bin', root / 'etc', root / 'etc/app', root / 'share', root / 'share/empty-dir'):
        directory.chmod(0o755)


def generate(scratch: Path, shapes: tuple[str, ...]) -> dict[str, Path]:
    """Create each selected fixture below `scratch` and return its root."""
    fixtures = {}
    for shape in shapes:
        root = scratch / shape
        if shape == 'sparse':
            with root.open('wb') as output:
                output.truncate(64 * MIB)
            root.chmod(0o644)
        else:
            root.mkdir()
            if shape == 'metadata':
                _metadata_tree(root)
            elif shape == 'many-2400':
                for index in range(MANY_FILES):
                    directory = root / f'd{index % MANY_DIRS:02d}'
                    directory.mkdir(exist_ok=True)
                    _write_file(directory / f'f{index:04d}', 1, index % 256, 0o755 if index % 7 == 0 else 0o644)
                for directory in root.iterdir():
                    directory.chmod(0o755)
            else:
                _write_file(root / 'payload', PAYLOAD_SHAPES[shape] * MIB // len(BLOCK), 0, 0o644)
            root.chmod(0o755)
        fixtures[shape] = root
    return fixtures


def regular_files(root: Path) -> list[Path]:
    if root.is_file() and not root.is_symlink():
        return [root]
    files = []
    for directory, names, files_here in os.walk(root):
        names.sort()
        for name in sorted(files_here):
            path = Path(directory) / name
            if not path.is_symlink():
                files.append(path)
    return sorted(files, key=lambda path: os.fsencode(path))


@dataclass(frozen=True)
class Case:
    shape: str
    row: str
    argv: tuple[str, ...]
    expected: bytes
    logical_bytes: int
    header_bytes: int


def cases(xsh: Path, fixtures: dict[str, Path], scratch: Path, rows: tuple[str, ...]) -> list[Case]:
    """Build each row with its oracle output and byte accounting, outside timing."""
    built = []
    for shape, root in fixtures.items():
        sparse = shape == 'sparse'
        tree_digest, tree_logical = oracle.tree_fingerprint(os.fsencode(root), sparse=sparse)
        tree_expected = (tree_digest + '\n').encode()
        body_bytes = 0 if sparse else sum(path.stat().st_size for path in regular_files(root))
        headers = tree_logical - body_bytes
        python = (sys.executable, '-I', str(ROOT / 'dev/performance/fingerprint_oracle.py'))
        for row in rows:
            if row == 'oracle-tree':
                built.append(Case(shape, row, (*python, 'tree', str(root), *(['--sparse'] if sparse else [])),
                                  tree_expected, tree_logical, 0))
            elif row == 'spool':
                built.append(Case(shape, row, (str(xsh), str(PROGRAMS / 'spool.xsh'), '--', str(root),
                                               'S' if sparse else ('D' if root.is_dir() else 'F'), str(scratch)),
                                  tree_expected, tree_logical, headers))
            elif row == 'stream':
                built.append(Case(shape, row, (str(xsh), str(PROGRAMS / 'stream.xsh'), '--', str(root),
                                               'S' if sparse else ('D' if root.is_dir() else 'F')),
                                  tree_expected, tree_logical, 0))
            elif sparse:
                continue
            elif row == 'oracle-manifest' and root.is_dir():
                built.append(Case(shape, row, (*python, 'manifest', str(root)),
                                  oracle.manifest(os.fsencode(root)).encode(), body_bytes, 0))
            elif row in ('confined-read', 'confined-stream') and root.is_dir():
                built.append(Case(shape, row, (str(xsh), str(PROGRAMS / f'{row}.xsh'), '--', str(root)),
                                  oracle.manifest(os.fsencode(root)).encode(), body_bytes, 0))
            elif row == 'path-hash':
                files = regular_files(root)
                built.append(Case(shape, row, (str(xsh), str(PROGRAMS / 'path-hash.xsh'), '--', *map(str, files)),
                                  oracle.file_digests([os.fsencode(path) for path in files]).encode(), body_bytes, 0))
    return built


def _scratch_usage(scratch: Path) -> tuple[int, int, int]:
    apparent = allocated = 0
    for path in scratch.iterdir():
        info = path.lstat()
        apparent += info.st_size
        allocated += info.st_blocks * 512
    spool = scratch / 'fingerprint'
    return (spool.lstat().st_size if spool.exists() else 0), apparent, allocated


def run_case(case: Case, scratch: Path, work: Path, timeout: int = 600) -> dict[str, object]:
    """Run one case once and return its counters; raise if it misses the oracle."""
    for path in scratch.iterdir():
        path.unlink()
    stat, timing = work / 'perf.csv', work / 'time.txt'
    argv = ('perf', 'stat', '-x,', '-e', 'instructions:u', '-o', str(stat), '--',
            '/usr/bin/time', '-f', '%e %U %S %M', '-o', str(timing), '--', *case.argv)
    done = subprocess.run(argv, cwd=work, env=fresh_source.child_environment(), capture_output=True, timeout=timeout)
    if done.returncode or done.stderr or done.stdout != case.expected:
        raise ValueError(f'{case.shape}/{case.row}: exit {done.returncode}, stderr {done.stderr[:300]!r}, '
                         f'stdout matches oracle: {done.stdout == case.expected}')
    instructions = None
    for line in stat.read_text().splitlines():
        fields = line.split(',')
        if len(fields) > 2 and fields[2].startswith('instructions:u') and fields[0].isdigit():
            instructions = int(fields[0])
    if instructions is None:
        raise ValueError('perf stat reported no user instructions')
    wall, user, system, rss = timing.read_text().split()
    spooled, apparent, allocated = _scratch_usage(scratch)
    return {'instructions': instructions, 'cpu': float(user) + float(system), 'wall': float(wall),
            'peak_rss_kib': int(rss), 'spooled': spooled, 'scratch_written': spooled + case.header_bytes if spooled else 0,
            'scratch_apparent': apparent, 'scratch_allocated': allocated}


WITNESSES = (
    ('mode', lambda root: (root / 'share/README').chmod(0o644)),
    ('content', lambda root: (root / 'etc/app/config').write_bytes(b'key = other\n')),
    ('link target', lambda root: ((root / 'link-internal').unlink(), (root / 'link-internal').symlink_to('etc/app/empty'))),
)


def witness(xsh: Path, rows: tuple[str, ...], base: Path) -> list[str]:
    """Change one mode, one file's content and one link target; every row must follow the oracle."""
    spool, work = base / 'witness-spool', base / 'witness-work'
    for directory in (spool, work, base / 'witness'):
        directory.mkdir()
    root = generate(base / 'witness', ('metadata',))['metadata']
    selected = [row for row in rows if row in CONSUMER_ROWS]
    previous = {case.row: case.expected for case in cases(xsh, {'metadata': root}, spool, selected)}
    passed = []
    for name, mutate in WITNESSES:
        mutate(root)
        for case in cases(xsh, {'metadata': root}, spool, selected):
            if case.expected == previous[case.row]:
                raise ValueError(f'{name} witness does not change the {case.row} oracle')
            run_case(case, spool, work)
            previous[case.row] = case.expected
            passed.append(f'{name}/{case.row}')
    return passed


def measure(xsh: Path, shapes: tuple[str, ...], rows: tuple[str, ...],
            repeats: int) -> tuple[list[dict[str, object]], list[str]]:
    scratch_root = ROOT / '.work/tmp'
    scratch_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch_root, prefix='fingerprint-') as temp:
        base = Path(temp)
        (base / 'fixtures').mkdir()
        spool, work = base / 'spool', base / 'work'
        spool.mkdir()
        work.mkdir()
        witnessed = witness(xsh, rows, base) if 'metadata' in shapes else []
        fixtures = generate(base / 'fixtures', shapes)
        selected = cases(xsh, fixtures, spool, rows)
        samples: dict[tuple[str, str], list[dict[str, object]]] = {(case.shape, case.row): [] for case in selected}
        for shape in shapes:
            group = [case for case in selected if case.shape == shape]
            for index in range(repeats + 1):
                offset = index % len(group)
                for case in group[offset:] + group[:offset]:
                    sample = run_case(case, spool, work)
                    if index:
                        samples[(case.shape, case.row)].append(sample)
        out = []
        for case in selected:
            rows_here = samples[(case.shape, case.row)]
            summary = {key: statistics.median(sample[key] for sample in rows_here) for key in rows_here[0]}
            out.append({'shape': case.shape, 'row': case.row, 'logical_bytes': case.logical_bytes,
                        'samples': rows_here, 'median': summary})
        shutil.rmtree(base / 'fixtures')
        return out, witnessed


def decide(results: list[dict[str, object]]) -> list[str]:
    """Apply the XSH-241 materiality rules and return the conditions that hold."""
    by = {(row['shape'], row['row']): row['median'] for row in results}
    held = []
    for shape in PAYLOAD_SHAPES:
        floor = by.get((shape, 'path-hash'))
        for consumer in CONSUMER_ROWS:
            row = by.get((shape, consumer))
            if floor and row and row['instructions'] >= 1.5 * floor['instructions']:
                held.append(f'{shape}/{consumer}: {row["instructions"] / floor["instructions"]:.2f}x native path-hash instructions')
    for consumer in CONSUMER_ROWS:
        small, large = by.get(('single-16', consumer)), by.get(('single-150', consumer))
        if small and large and large['peak_rss_kib'] - small['peak_rss_kib'] > RSS_GROWTH_KIB:
            held.append(f'{consumer}: peak RSS {small["peak_rss_kib"]} KiB at 16 MiB, {large["peak_rss_kib"]} KiB at 150 MiB')
    for row in results:
        if row['shape'] in PAYLOAD_SHAPES and row['median']['spooled'] >= row['logical_bytes']:
            held.append(f'{row["shape"]}/{row["row"]}: spooled {row["median"]["spooled"]} bytes for {row["logical_bytes"]} logical')
    return held


def table(results: list[dict[str, object]]) -> str:
    lines = ['| Shape | Row | Instructions | CPU s | Peak RSS KiB | Logical bytes hashed | Scratch written | Scratch allocated |',
             '|---|---|---:|---:|---:|---:|---:|---:|']
    for row in results:
        median = row['median']
        lines.append(f'| {row["shape"]} | {row["row"]} | {int(median["instructions"]):,} | {median["cpu"]:.2f} | '
                     f'{int(median["peak_rss_kib"]):,} | {row["logical_bytes"]:,} | {int(median["scratch_written"]):,} | '
                     f'{int(median["scratch_allocated"]):,} |')
    return '\n'.join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--xsh', type=Path, default=ROOT / 'target/x86_64-unknown-linux-musl/verification/xsh')
    parser.add_argument('--repeats', type=int, default=3)
    parser.add_argument('--shape', action='append', choices=SHAPES, help='select a fixture, repeatable')
    parser.add_argument('--row', action='append', choices=ROWS, help='select a row, repeatable')
    parser.add_argument('--json', type=Path, help='write the samples and medians')
    args = parser.parse_args(argv)
    if args.repeats < 1:
        parser.error('--repeats must be positive')
    results, witnessed = measure(args.xsh.resolve(), tuple(args.shape or SHAPES), tuple(args.row or ROWS), args.repeats)
    if args.json:
        args.json.write_text(json.dumps({'rows': results, 'witnesses': witnessed}, indent=1) + '\n')
    print(table(results))
    if witnessed:
        print('witnesses followed the oracle: ' + ', '.join(witnessed))
    held = decide(results)
    print('material: ' + ('; '.join(held) if held else 'none of the XSH-241 conditions holds'))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
