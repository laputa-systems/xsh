#!/usr/bin/env python3
"""Bundle the validated release binaries without changing the legacy assets."""

import hashlib
import os
from pathlib import Path
import tarfile


TARGETS = {
    "x86_64-unknown-linux-musl": "x86_64-linux-musl",
    "aarch64-unknown-linux-musl": "aarch64-linux-musl",
    "aarch64-apple-darwin": "aarch64-apple-darwin",
}
PRODUCTS = ("xsh", "xshi", "xsht")


def package(dist: Path, tag: str) -> None:
    checksums = []
    for target, suffix in sorted(TARGETS.items()):
        path = dist / f"xsh-{tag}-{target}.tar.xz"
        with tarfile.open(path, "w:xz") as archive:
            for product in PRODUCTS:
                binary = dist / f"{product}-{tag}-{suffix}"
                entry = archive.gettarinfo(str(binary), arcname=product)
                entry.uid = entry.gid = entry.mtime = 0
                entry.uname = entry.gname = ""
                entry.mode = 0o755
                with binary.open("rb") as stream:
                    archive.addfile(entry, stream)
        with path.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        checksums.append(f"{digest}  {path.name}\n")
    (dist / "SHA256SUMS").write_text("".join(checksums), encoding="ascii")


if __name__ == "__main__":
    package(Path("dist"), os.environ["RELEASE_TAG"])
