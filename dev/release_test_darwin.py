#!/usr/bin/env python3
"""Run the native release suite on the hosted macOS runner."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def main() -> None:
    target = os.environ["RELEASE_TARGET"]
    scratch = Path(".work/tmp")
    scratch.mkdir(parents=True, exist_ok=True)
    scratch = scratch.resolve()
    env = dict(os.environ, TMPDIR=str(scratch))

    with tempfile.TemporaryDirectory(prefix="release-test-bin-", dir=scratch) as tools:
        if shutil.which("timeout") is None:
            timeout = shutil.which("gtimeout")
            if timeout is None:
                subprocess.run(["brew", "install", "coreutils"], check=True)
                timeout = shutil.which("gtimeout")
            if timeout is None:
                raise SystemExit("GNU timeout is missing after installing Homebrew coreutils")
            (Path(tools) / "timeout").symlink_to(timeout)
            env["PATH"] = os.pathsep.join([tools, env["PATH"]])
        subprocess.run(
            ["cargo", "dev", "test", "macos", "--ci", "--target", target],
            env=env,
            check=True,
        )


if __name__ == "__main__":
    main()
