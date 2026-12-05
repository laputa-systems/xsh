"""Independent streaming SHA-256 oracle for ownership fingerprints and confined manifests.

Standard library only, so it runs under `python3 -I` as a measured row. Traversal
uses `lstat`, never follows a link, visits a directory before its children and
sorts children by raw name bytes. `tree ROOT [--sparse]` prints the canonical
ownership fingerprint, `manifest ROOT` the ordered per-entry manifest, and
`files PATH...` one digest per file.
"""

from collections.abc import Iterator, Sequence
import hashlib
import os
import stat
import sys

CHUNK = 64 * 1024


def mode_text(mode: int) -> str:
    return format(mode & 0o7777, 'o')


def _feed_file(digest: 'hashlib._Hash', path: bytes) -> int:
    total = 0
    with open(path, 'rb') as source:
        while chunk := source.read(CHUNK):
            digest.update(chunk)
            total += len(chunk)
    return total


def _walk(path: bytes, label: str) -> Iterator[tuple[bytes, str, os.stat_result]]:
    info = os.lstat(path)
    yield path, label, info
    if stat.S_ISDIR(info.st_mode):
        for name in sorted(os.listdir(path)):
            yield from _walk(os.path.join(path, name), label + '/' + name.decode('ascii'))


def tree_fingerprint(root: bytes, sparse: bool = False) -> tuple[str, int]:
    """Return the canonical fingerprint and the logical bytes hashed."""
    digest = hashlib.sha256()
    logical = 0
    for path, label, info in _walk(root, '.'):
        mode = mode_text(info.st_mode)
        if stat.S_ISLNK(info.st_mode):
            header = f'L {label} {mode} {os.readlink(path).decode("ascii")}\n'
        elif stat.S_ISDIR(info.st_mode):
            header = f'D {label} {mode}\n'
        elif stat.S_ISREG(info.st_mode):
            header = f'F {label} {mode} {info.st_size}\n'
        else:
            raise ValueError(f'unverifiable special file: {path!r}')
        data = header.encode('ascii')
        digest.update(data)
        logical += len(data)
        if stat.S_ISREG(info.st_mode) and not sparse:
            body = _feed_file(digest, path)
            if body != info.st_size:
                raise ValueError(f'{path!r} changed size while hashing')
            logical += body
    return digest.hexdigest(), logical


def manifest(root: bytes) -> str:
    lines = []
    for path, label, info in _walk(root, '.'):
        if label == '.':
            continue
        rel, mode = label[2:], mode_text(info.st_mode)
        if stat.S_ISLNK(info.st_mode):
            lines.append(f'{rel}\tlink\t{mode}\t{os.readlink(path).decode("ascii")}\t\n')
        elif stat.S_ISDIR(info.st_mode):
            lines.append(f'{rel}\tdir\t{mode}\t\t\n')
        elif stat.S_ISREG(info.st_mode):
            digest = hashlib.sha256()
            _feed_file(digest, path)
            lines.append(f'{rel}\tfile\t{mode}\t\t{digest.hexdigest()}\n')
        else:
            raise ValueError(f'unverifiable special file: {path!r}')
    return ''.join(lines)


def file_digests(paths: Sequence[bytes]) -> str:
    out = []
    for path in paths:
        digest = hashlib.sha256()
        _feed_file(digest, path)
        out.append(digest.hexdigest() + '\n')
    return ''.join(out)


def main(argv: Sequence[bytes]) -> int:
    command, rest = (argv[0], list(argv[1:])) if argv else (b'', [])
    if command == b'tree' and len(rest) in (1, 2) and rest[1:] in ([], [b'--sparse']):
        print(tree_fingerprint(rest[0], sparse=len(rest) == 2)[0])
    elif command == b'manifest' and len(rest) == 1:
        sys.stdout.write(manifest(rest[0]))
    elif command == b'files' and rest:
        sys.stdout.write(file_digests(rest))
    else:
        print('usage: fingerprint_oracle.py tree ROOT [--sparse] | manifest ROOT | files PATH...', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    raise SystemExit(main([os.fsencode(argument) for argument in sys.argv[1:]]))
