#!/usr/bin/env python3
import os
from pathlib import Path
import shutil
import subprocess
import sys


def main() -> None:
    mode = sys.argv[1:]
    if mode in (["--lint-container"], ["--test-container"]):
        commands = [
            ["cargo", "build", "--release", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "check"],
            ["target/aarch64-unknown-linux-musl/release/xsht", "lint"],
            ["cargo", "dev", "docs", "check"],
        ] if mode == ["--lint-container"] else [["cargo", "dev", "internal", "test-linux-ci"]]
        for command in [*commands, ["/opt/kache/kache", "daemon", "stop"]]:
            subprocess.run(command, check=True)
        return

    if mode not in (["lint"], ["test"]):
        raise ValueError("expected lint or test")
    root = Path.cwd()
    cache = Path(os.environ["KACHE_CACHE_DIR"])
    cache.mkdir(parents=True, exist_ok=True)
    kache = shutil.which("kache")
    if kache is None:
        raise RuntimeError("kache is missing from PATH")
    image = (root / "dev/images.lock").read_text().splitlines()[0]
    python = Path(sys.executable).parent.parent
    privileged = ["--privileged"] if mode == ["test"] else []
    test_environment = [
        "-e", "DIST_PROFILE=verification", "-e", "HOST_UID=1000", "-e", "HOST_GID=1000",
        "-e", f"XSH_CI_TEST_PART={os.environ.get('XSH_CI_TEST_PART', 'all')}",
    ] if privileged else []
    subprocess.run([
        "docker", "run", "--rm", "--init", *privileged, "--platform", "linux/arm64",
        "-v", f"{root}:/work", "-w", "/work",
        "-v", f"{Path(kache).parent}:/opt/kache:ro",
        "-v", f"{python}:/opt/cpython:ro",
        "-v", f"{cache}:/kache",
        "-e", "RUSTC_WRAPPER=/opt/kache/kache",
        "-e", "KACHE_CACHE_DIR=/kache",
        "-e", "KACHE_RUNTIME_DIR=/tmp/kache-runtime",
        "-e", "CARGO_INCREMENTAL=0",
        "-e", "CARGO_BUILD_TARGET=aarch64-unknown-linux-musl",
        "-e", "TARGET=aarch64-unknown-linux-musl",
        *test_environment,
        "-e", "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol",
        image, "/opt/cpython/bin/python3", "dev/ci_container.py", f"--{mode[0]}-container",
    ], check=True)


if __name__ == "__main__":
    main()
