"""Independent single-frame validation and header observations for the codec workload."""

from pathlib import Path
import gzip
import hashlib
import subprocess


def digest(data):
    return hashlib.sha256(data).hexdigest()


def headers(codec, data):
    if codec == 'gzip':
        if len(data) < 18 or data[:3] != b'\x1f\x8b\x08':
            raise ValueError('invalid gzip header')
        return {'flags': data[3], 'mtime': int.from_bytes(data[4:8], 'little'), 'os': data[9],
                'has_filename': bool(data[3] & 8), 'crc32': data[-8:-4].hex(),
                'size_mod_2_32': int.from_bytes(data[-4:], 'little')}
    if len(data) < 6 or data[:4] != b'\x28\xb5\x2f\xfd':
        raise ValueError('invalid zstd frame')
    descriptor = data[4]
    single = bool(descriptor & 32)
    offset = 5 + int(not single)
    window = None
    if not single:
        base = 1 << (10 + (data[5] >> 3))
        window = base + (base >> 3) * (data[5] & 7)
    dictionary_bytes = (0, 1, 2, 4)[descriptor & 3]
    dictionary = int.from_bytes(data[offset:offset + dictionary_bytes], 'little')
    offset += dictionary_bytes
    size_bytes = (int(single), 2, 4, 8)[descriptor >> 6]
    size = None
    if size_bytes:
        size = int.from_bytes(data[offset:offset + size_bytes], 'little') + (256 if size_bytes == 2 else 0)
    return {'checksum': bool(descriptor & 4), 'content_size': size, 'dict_id': dictionary,
            'window_bytes': size if single else window}


def checked(argv, **kwargs):
    result = subprocess.run(argv, capture_output=True, timeout=180, **kwargs)
    if result.returncode:
        raise ValueError(f'{Path(argv[0]).name} exited {result.returncode}: {result.stderr[:400]!r}')
    return result.stdout


def reference_stream(codec, plain, ruzstd, directory):
    if codec == 'gzip':
        return gzip.compress(plain.read_bytes(), compresslevel=6, mtime=0)
    target = directory / 'reference.zst'
    checked([ruzstd, 'compress', '--level', '1', plain, target])
    return target.read_bytes()


def validate(codec, compressed, expected, ruzstd, directory):
    if codec == 'gzip':
        decoded = gzip.decompress(compressed)
    else:
        encoded = directory / 'validate.zst'
        target = directory / 'validate.out'
        encoded.write_bytes(compressed)
        checked([ruzstd, 'decompress', encoded, target])
        decoded = target.read_bytes()
    if decoded != expected:
        raise ValueError(f'{codec} independent decode differs: {len(decoded)} vs {len(expected)} bytes')
    return headers(codec, compressed)
