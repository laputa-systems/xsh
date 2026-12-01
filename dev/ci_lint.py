#!/usr/bin/env python3
import os
from pathlib import Path
import shutil
import subprocess
import sys


def main() -> None:
    if sys.argv[1:] == ["--container"]:
        for command in [
            ["cargo", "build", "--release", "-p", "xsht", "--bin", "xsht"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "check"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "lint"],
            ["cargo", "dev", "docs", "check"],
            ["/opt/kache/kache", "daemon", "stop"],
        ]:
            subprocess.run(command, check=True)
        return

    root = Path.cwd()
    cache = Path(os.environ["KACHE_CACHE_DIR"])
    cache.mkdir(parents=True, exist_ok=True)
    kache = shutil.which("kache")
    if kache is None:
        raise RuntimeError("kache is missing from PATH")
    image = (root / "dev/images.lock").read_text().splitlines()[0]
    subprocess.run([
        "docker", "run", "--rm", "--init", "--platform", "linux/arm64",
        "-v", f"{root}:/work", "-w", "/work",
        "-v", f"{Path(kache).parent}:/opt/kache:ro",
        "-v", f"{cache}:/kache",
        "-e", "RUSTC_WRAPPER=/opt/kache/kache",
        "-e", "KACHE_CACHE_DIR=/kache",
        "-e", "KACHE_RUNTIME_DIR=/tmp/kache-runtime",
        "-e", "CARGO_INCREMENTAL=0",
        "-e", "CARGO_BUILD_TARGET=aarch64-unknown-linux-musl",
        "-e", "TARGET=aarch64-unknown-linux-musl",
        "-e", "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol",
        image, "python3", "dev/ci_lint.py", "--container",
    ], check=True)


if __name__ == "__main__":
    main()
