#!/usr/bin/env python3
"""Build the formal project with the Lean release selected by lean-toolchain."""

from pathlib import Path
import subprocess
import sys


def blocked(detail):
    print(f"Lean build blocked: {detail}", file=sys.stderr)
    return 2


def main():
    formal = Path(__file__).resolve().parents[1]
    try:
        pin = (formal / "lean-toolchain").read_text(encoding="utf-8").strip()
    except (OSError, UnicodeError) as cause:
        return blocked(f"could not read lean-toolchain: {cause}")
    release = pin.removeprefix("leanprover/lean4:v")
    if release == pin or not release:
        return blocked(f"unsupported lean-toolchain pin {pin!r}")
    local_lake = formal.parent / ".work/toolchains/lean/bin/lake"
    lake = str(local_lake) if local_lake.is_file() else "lake"

    try:
        version = subprocess.run([lake, "--version"], cwd=formal,
                                 stdout=subprocess.PIPE, text=True)
        if version.returncode != 0:
            return blocked(f"could not load {pin}")
        if not version.stdout.rstrip().endswith(f"(Lean version {release})"):
            return blocked(f"expected {pin}, got {version.stdout.strip()}")
        status = subprocess.run([lake, "build"], cwd=formal).returncode
    except OSError as cause:
        return blocked(f"could not start Lake for {pin}: {cause}")

    if status < 0:
        return 128 - status
    return 1 if status == 2 else status


if __name__ == "__main__":
    sys.exit(main())
