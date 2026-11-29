#!/usr/bin/env python3
"""Run the native release suite on a hosted Linux runner."""

import os
from pathlib import Path
import subprocess


def main() -> None:
    target = os.environ["RELEASE_TARGET"]
    if Path("/proc/sys/kernel/apparmor_restrict_unprivileged_userns").is_file():
        subprocess.run(
            ["sudo", "sysctl", "-w", "kernel.apparmor_restrict_unprivileged_userns=0"],
            check=True,
        )
    subprocess.run(["cargo", "dev", "test", "linux", "--ci", "--target", target], check=True)


if __name__ == "__main__":
    main()
