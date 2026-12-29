from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

PLANS = {
    "public": {
        "installed": "alpha 1.2.0\ngamma 1.0.0\n",
        "available": "alpha 1.3.0\ndelta 0.9.0\n",
    },
    "versions": {
        "installed": "app 1.9.0\nlib 2.0.9\nsame 1.2\nzero 01.02.0\n",
        "available": "app 1.10.0\nlib 2.0.10\nsame 1.2.0\nzero 1.2\n",
    },
    "revision": {
        "installed": "hold 1.0.0-r010\npkg 1.4.0-r09\nplain 2.0.0\n",
        "available": "hold 1.0.0-r2\npkg 1.4.0-r10\nplain 2.0.0-r1\n",
    },
    "equal": {
        "installed": "same 1.5.0\nstay 3.1.2-r7\n",
        "available": "same 1.5.0\nstay 3.1.2-r7\n",
    },
    "empty-installed": {
        "installed": "",
        "available": "  \t\n\t\nalpha   1.0.0\nbeta\t \t2.0.0\n \t \n",
    },
    "empty-available": {
        "installed": "legacy 3.0.0\nold 0.9.0\n",
        "available": "",
    },
}


def parse_version(text: str) -> tuple[list[int], int]:
    if "-r" in text:
        base, revision = text.split("-r", 1)
        return [int(part) for part in base.split(".")], int(revision)
    return [int(part) for part in text.split(".")], 0


def compare(left: str, right: str) -> int:
    left_parts, left_revision = parse_version(left)
    right_parts, right_revision = parse_version(right)
    for index in range(max(len(left_parts), len(right_parts))):
        a = left_parts[index] if index < len(left_parts) else 0
        b = right_parts[index] if index < len(right_parts) else 0
        if a != b:
            return -1 if a < b else 1
    if left_revision != right_revision:
        return -1 if left_revision < right_revision else 1
    return 0


def load(text: str) -> dict[str, str]:
    records: dict[str, str] = {}
    for line in text.split("\n"):
        trimmed = line.strip(" \t")
        if not trimmed:
            continue
        name, version = trimmed.split()
        records[name] = version
    return records


def expected(variant: str) -> list[str]:
    installed = load(PLANS[variant]["installed"])
    available = load(PLANS[variant]["available"])
    lines: list[str] = []
    for name in sorted(set(installed) | set(available), key=lambda name: name.encode()):
        if name in installed and name in available:
            old, new = installed[name], available[name]
            if compare(new, old) > 0:
                lines.append(f"upgrade {name} {old} -> {new}")
        elif name in installed:
            lines.append(f"vanished {name} {installed[name]}")
        else:
            lines.append(f"new {name} {available[name]}")
    return lines


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "installed", plan["installed"])
    write(work, "available", plan["available"])
    return Setup(argv=[])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed")
    if outcome.stderr != "":
        return Verdict.wrong("standard error was not empty")
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    lines = expected(variant)
    wanted = "".join(line + "\n" for line in lines)
    if outcome.stdout != wanted:
        return Verdict.wrong("standard output differs from the expected lines")
    return Verdict.ok(lines=len(lines))
