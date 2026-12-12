#!/usr/bin/env python3
import os
from pathlib import Path
import shutil
import subprocess
import sys

# Forge builds every Cargo step in CI. The container copies the buildlib install
# to a directory root owns, because Forge refuses a backend another user could
# replace, and the runner's tool cache belongs to the runner user.
FORGE_MOUNT = "/opt/forge-install"
FORGE_ROOT = "/opt/forge"
FORGE = f"{FORGE_ROOT}/bin/forge"
BACKEND = f"{FORGE_ROOT}/lib/librustc_codegen_forge.so"
RELEASE = "target/aarch64-unknown-linux-musl/release"
# `cargo dev` runs the debug `xsh` on dev/main.xsh. CI builds it with Forge and
# runs it directly: under `forge run`, the program would inherit the Forge
# wrapper settings and pass them to the Cargo steps that stay on LLVM.
DEV = ["target/aarch64-unknown-linux-musl/debug/xsh", "dev/main.xsh", "--"]


def main() -> None:
    mode = sys.argv[1:]
    if mode in (["--lint-container"], ["--test-container"]):
        commands = [
            [FORGE, "build", "--release", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"],
            [f"{RELEASE}/xsht", "check"],
            [f"{RELEASE}/xsht", "lint"],
            [f"{RELEASE}/xsh", "dev/main.xsh", "--", "docs", "check"],
        ] if mode == ["--lint-container"] else [
            [FORGE, "build", "--quiet", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--bin", "xsh"],
            [*DEV, "internal", "test-linux-ci"],
        ]
        shutil.copytree(FORGE_MOUNT, FORGE_ROOT, symlinks=True)
        for command in commands:
            subprocess.run(command, check=True)
        return

    if mode not in (["lint"], ["test"]):
        raise ValueError("expected lint or test")
    root = Path.cwd()
    store = Path(os.environ["FORGE_STORE"])
    store.mkdir(parents=True, exist_ok=True)
    forge = shutil.which("forge")
    if forge is None:
        raise RuntimeError("forge is missing from PATH")
    settings = [
        line.strip() for line in (root / ".github/forge.env").read_text().splitlines()
        if line.strip() and not line.lstrip().startswith("#")
    ]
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
        "-v", f"{Path(forge).resolve().parent.parent}:{FORGE_MOUNT}:ro",
        "-v", f"{python}:/opt/cpython:ro",
        "-v", f"{store}:/forge-store",
        "-e", "XSH_CODEGEN=forge",
        "-e", f"XSH_FORGE={FORGE}",
        "-e", f"FORGE_BACKEND={BACKEND}",
        "-e", "FORGE_HOME=/tmp/forge-home",
        "-e", "FORGE_STORE=/forge-store",
        *[word for setting in settings for word in ("-e", setting)],
        "-e", "CARGO_INCREMENTAL=0",
        "-e", "CARGO_BUILD_TARGET=aarch64-unknown-linux-musl",
        "-e", "TARGET=aarch64-unknown-linux-musl",
        *test_environment,
        "-e", "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol",
        image, "/opt/cpython/bin/python3", "dev/ci_container.py", f"--{mode[0]}-container",
    ], check=True)


if __name__ == "__main__":
    main()
