import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

VERSION = re.compile(r"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$")

PUBLIC_LOG = (
    "# Changelog\n\nAll notable changes to this project are listed here.\n\n### Format\n\n"
    "Entries use the Keep a Changelog layout.\n\n## 1.4.9 - 2026-01-05\n\n### Fixed\n- Retry the upload once.\n\n"
    "## 1.4.8 - 2025-12-11\n\n- First public release.\n"
)

PLANS = {
    "public": {
        "version": "1.4.9\n", "changelog": PUBLIC_LOG, "argv": ["minor", "2026-02-03"],
    },
    "suffix": {
        "version": "  3.0.0-rc.2  ", "changelog": "# Changelog\n\nNothing is released yet.\n", "argv": ["patch", "2026-03-30"],
    },
    "fresh": {
        "version": "0.9.12-beta\n\n", "changelog": None, "argv": ["major", "2027-01-01"],
    },
    "minor-suffix": {
        "version": "1.2.0-alpha\n",
        "changelog": "## 1.2.0-alpha - 2026-05-06\n\n- Preview.\n\n### Notes\nsee ## above\n", "argv": ["minor", "2026-05-20"],
    },
    "invalid": {
        "version": "1.02.3\n", "changelog": "# Changelog\n\n## 1.02.3 - 2026-01-01\n", "argv": ["patch", "2026-06-01"],
    },
}


def bump(text: str, level: str) -> str | None:
    found = VERSION.match(text.strip(" \t\n"))
    if found is None:
        return None
    major, minor, patch = (int(found.group(i)) for i in (1, 2, 3))
    suffix = found.group(4)
    if level == "major":
        return f"{major + 1}.0.0"
    if level == "minor":
        return f"{major}.{minor + 1}.0"
    return f"{major}.{minor}.{patch}" if suffix else f"{major}.{minor}.{patch + 1}"


def new_changelog(old: str | None, version: str, date: str) -> str:
    heading = f"## {version} - {date}\n\n"
    if not old:
        return heading
    offset = 0
    for line in old.split("\n"):
        if line.startswith("## "):
            return old[:offset] + heading + old[offset:]
        offset += len(line) + 1
    return old + "\n" + heading


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "VERSION", plan["version"])
    if plan["changelog"] is not None:
        write(work, "CHANGELOG.md", plan["changelog"])
    return Setup(argv=list(plan["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    level, date = plan["argv"]
    new = bump(plan["version"], level)
    effects = tree_effects(outcome.before, outcome.after)
    if new is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("an error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("an error printed no message")
        if any(effects[k] for k in ("created", "deleted", "modified")):
            return Verdict.wrong(f"an error changed files: {effects}")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if (work / "VERSION").read_text() != new + "\n":
        return Verdict.wrong("VERSION does not hold the new version and a newline")
    wanted = new_changelog(plan["changelog"], new, date)
    changelog = work / "CHANGELOG.md"
    if not changelog.is_file() or changelog.read_text() != wanted:
        return Verdict.wrong("CHANGELOG.md differs from the expected text")
    created = set(effects["created"]) - {"CHANGELOG.md"}
    if created or effects["deleted"] or set(effects["modified"]) - {"VERSION", "CHANGELOG.md"}:
        return Verdict.wrong(f"unexpected file changes: {effects}")
    old = plan["version"].strip(" \t\n")
    if outcome.stdout != f"{old} -> {new}\n":
        return Verdict.wrong("the printed line differs from the expected text")
    return Verdict.ok(version=new)
