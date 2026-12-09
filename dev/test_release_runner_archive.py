import hashlib
from pathlib import Path
import tarfile
import tempfile
import unittest

import release_archive


class ReleaseArchiveTest(unittest.TestCase):
    def test_adds_executable_platform_archives_without_changing_legacy_assets(self) -> None:
        tag = "release-fixture"
        targets = {
            "aarch64-apple-darwin": "aarch64-apple-darwin",
            "aarch64-unknown-linux-musl": "aarch64-linux-musl",
            "x86_64-unknown-linux-musl": "x86_64-linux-musl",
        }
        products = ("xsh", "xshi", "xsht")
        with tempfile.TemporaryDirectory() as root:
            dist = Path(root)
            originals = {f"core-{tag}.tar.xz": b"core", f"core-{tag}.sha256": b"sidecar"}
            for suffix in targets.values():
                for product in products:
                    name = f"{product}-{tag}-{suffix}"
                    originals[name] = name.encode()
                    originals[f"{name}.sha256"] = b"sidecar"
            for name, payload in originals.items():
                (dist / name).write_bytes(payload)

            release_archive.package(dist, tag)

            sums = []
            for target, suffix in targets.items():
                path = dist / f"xsh-{tag}-{target}.tar.xz"
                with tarfile.open(path, "r:xz") as archive:
                    self.assertEqual(archive.getnames(), list(products))
                    for member in archive.getmembers():
                        self.assertTrue(member.isfile())
                        self.assertEqual(member.mode, 0o755)
                        stream = archive.extractfile(member)
                        assert stream is not None
                        with stream:
                            self.assertEqual(stream.read(), originals[f"{member.name}-{tag}-{suffix}"])
                sums.append(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}")
            self.assertEqual((dist / "SHA256SUMS").read_text(encoding="ascii").splitlines(), sums)
            self.assertEqual({name: (dist / name).read_bytes() for name in originals}, originals)
