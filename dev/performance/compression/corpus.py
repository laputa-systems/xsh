"""Recreate the codec corpus from ordinary Git blobs, independent of the checked-out trees."""

from dataclasses import dataclass
from pathlib import Path
import hashlib
import io
import json
import lzma
import subprocess
import tarfile

XSH_REVISION = 'b3f867c5d1bee4fd56599150f6a4164b7f6e62e4'
LAPUTA_REVISION = 'caabb6706ebb6b4e6646dcb9de126de28f4865ca'


@dataclass(frozen=True)
class Fixture:
    name: str
    held_out: bool
    data: bytes


def blob(repository, revision, path):
    return subprocess.check_output(['git', '-C', repository, 'cat-file', 'blob', f'{revision}:{path}'])


def source_package(xsh, laputa):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode='w', format=tarfile.USTAR_FORMAT) as archive:
        for project, repo, revision, paths in (
            ('xsh', xsh, XSH_REVISION, ('core/lib/compress.xsh', 'core/lib/checksums.xsh',
                                       'core/tests/data/uutils/sha256sum/binary.png', 'src/modules/compression.rs')),
            ('laputa', laputa, LAPUTA_REVISION, ('pm/plan.xsh', 'pm/payload_archive.xsh', 'pm/recipe.xsh',
                                                 'infra/asterinas/a0-baseline.json', 'ntpd-rs/docs/algorithm/algorithm.pdf')),
        ):
            for path in paths:
                data = blob(repo, revision, path)
                entry = tarfile.TarInfo(f'{project}/{path}')
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))
    return stream.getvalue()


def mixed_logs():
    stream = io.BytesIO()
    index = 0
    while stream.tell() < 1024 * 1024:
        row = {'package': f'lib-{index % 109}', 'artifact': hashlib.sha256(str(index).encode()).hexdigest(),
               'bytes': 173 * index, 'generation': index // 109}
        stream.write(json.dumps(row, separators=(',', ':')).encode() + b'\n')
        stream.write(f'build[{index % 13}] verify package {index % 109} generation {index // 109} accepted\n'.encode())
        index += 1
    return stream.getvalue()


def fixtures(xsh, laputa):
    packed = blob(laputa, LAPUTA_REVISION, 'packages/mesa-venus/files/generated/mesa-venus-26.2.4-generated.tar.xz')
    yield Fixture('tiny-recipe', False, blob(laputa, LAPUTA_REVISION, 'packages/build-essential-native/PKGBUILD.xsh'))
    yield Fixture('mixed-logs', False, mixed_logs())
    with lzma.open(io.BytesIO(packed)) as archive:
        yield Fixture('mesa-tar-prefix', False, archive.read(8 * 1024 * 1024))
    yield Fixture('source-package', True, source_package(xsh, laputa))
    yield Fixture('mesa-packed', True, blob(laputa, LAPUTA_REVISION, 'packages/mesa/files/generated/mesa-26.2.4-generated.tar.xz'))


def materialize(directory, xsh, laputa):
    directory.mkdir()
    manifest = {}
    for fixture in fixtures(xsh, laputa):
        target = directory / fixture.name
        target.write_bytes(fixture.data)
        manifest[fixture.name] = {'sha256': hashlib.sha256(fixture.data).hexdigest(),
                                  'bytes': len(fixture.data), 'held_out': fixture.held_out}
    expected = json.loads(Path(__file__).with_name('corpus.json').read_text())
    if manifest != expected:
        raise ValueError('compression corpus differs from its pinned manifest')
    return manifest
