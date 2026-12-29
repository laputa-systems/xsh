import hashlib
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

ROTATED = re.compile(r"^app\.log\.([1-9][0-9]*)$")
DIGITS = re.compile(r"^[0-9]+$")

# files: regular entries (content, mode). dirs: directories (mode).
# links: symbolic links (target). APP_LOG must be in at most one of files, dirs, links.
PLANS = {
    "public": {
        "files": {
            "app.log": ("live\n", 0o640),
            "app.log.1": ("first\n", 0o644),
            "app.log.2": ("second\n", 0o600),
            "app.log.notes": ("keep me\n", 0o644),
            "README": ("readme\n", 0o644),
        },
        "argv": ["/work/logs", "4", "4"],
    },
    "boundary": {
        "files": {
            "app.log": ("exactly10!", 0o644),
            "app.log.1": ("first\n", 0o644),
            "app.log.2": ("second\n", 0o644),
        },
        "argv": ["/work/logs", "10", "2"],
    },
    "keep": {
        "files": {
            "app.log": ("ééé\n", 0o644),
            "app.log.1": ("first\n", 0o644),
            "app.log.2": ("second\n", 0o600),
            "app.log.3": ("third\n", 0o640),
        },
        "argv": ["/work/logs", "04", "002"],
    },
    "gap": {
        "files": {
            "app.log": ("live gap\n", 0o644),
            "app.log.1": ("first\n", 0o644),
            "app.log.3": ("third\n", 0o644),
            "app.log.05": ("zero padded\n", 0o644),
            "app.log.0": ("zero\n", 0o644),
            "keep-target": ("target\n", 0o644),
        },
        "dirs": {"app.log.9": 0o755},
        "links": {"app.log.8": "keep-target"},
        "argv": ["/work/logs", "004", "04"],
    },
    "usage": {
        "files": {
            "app.log": ("live\n", 0o644),
            "app.log.1": ("first\n", 0o644),
        },
        "argv": ["/work/logs", "4", "0"],
    },
    "absent": {
        "files": {
            "app.log.1": ("first\n", 0o644),
            "app.log.2": ("second\n", 0o600),
            "other": ("other\n", 0o644),
        },
        "argv": ["/work/logs", "4", "2"],
    },
    "live-link": {
        "files": {
            "target.log": ("live link longer than max\n", 0o644),
            "app.log.1": ("first\n", 0o644),
        },
        "links": {"app.log": "target.log"},
        "argv": ["/work/logs", "4", "4"],
    },
    "usage-dir": {
        "files": {
            "app.log": ("live\n", 0o644),
            "app.log.1": ("first\n", 0o644),
        },
        "argv": ["/work/missing", "4", "4"],
    },
}


def valid_args(plan: dict) -> bool:
    argv = plan["argv"]
    if len(argv) != 3:
        return False
    if argv[0] != "/work/logs":
        return False
    if not DIGITS.fullmatch(argv[1]) or not DIGITS.fullmatch(argv[2]):
        return False
    return int(argv[1]) > 0 and int(argv[2]) > 0


def usage_error(plan: dict) -> bool:
    if not valid_args(plan):
        return True
    if "app.log" in plan.get("dirs", {}) or "app.log" in plan.get("links", {}):
        return True
    return False


def expected(plan: dict) -> dict[str, tuple[str, int]]:
    files = dict(plan["files"])
    if usage_error(plan):
        return files
    max_bytes = int(plan["argv"][1])
    keep = int(plan["argv"][2])
    if "app.log" not in files:
        return files
    content, mode = files["app.log"]
    if len(content.encode()) <= max_bytes:
        return files
    result: dict[str, tuple[str, int]] = {}
    for name, value in files.items():
        if name == "app.log":
            continue
        match = ROTATED.match(name)
        if match is None:
            result[name] = value
            continue
        number = int(match.group(1))
        if number + 1 <= keep:
            result[f"app.log.{number + 1}"] = value
    result["app.log.1"] = (content, mode)
    return result


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    root = work / "logs"
    root.mkdir()
    root.chmod(0o755)
    for name, (content, mode) in plan["files"].items():
        write(work, f"logs/{name}", content, mode=mode)
    for name, mode in plan.get("dirs", {}).items():
        directory = root / name
        directory.mkdir()
        directory.chmod(mode)
    for name, target in plan.get("links", {}).items():
        symlink(work, f"logs/{name}", target)
    return Setup(argv=list(plan["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if usage_error(plan):
        if outcome.after != outcome.before:
            return Verdict.wrong("the directory changed after a usage error")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if outcome.stdout != "":
        return Verdict.wrong("the program printed to standard output")
    if outcome.stderr != "":
        return Verdict.wrong("the program printed to standard error")
    wanted = expected(plan)
    dirs = plan.get("dirs", {})
    links = plan.get("links", {})
    wanted_paths = (
        {"logs"}
        | {f"logs/{name}" for name in wanted}
        | {f"logs/{name}" for name in dirs}
        | {f"logs/{name}" for name in links}
    )
    if set(outcome.after) != wanted_paths:
        extra = sorted(set(outcome.after) - wanted_paths)
        missing = sorted(wanted_paths - set(outcome.after))
        return Verdict.wrong(f"unexpected entries {extra}, missing {missing}")
    for name, (content, mode) in wanted.items():
        entry = outcome.after[f"logs/{name}"]
        digest = hashlib.sha256(content.encode()).hexdigest()
        if entry.get("kind") != "file" or entry.get("sha256") != digest:
            return Verdict.wrong(f"logs/{name} has the wrong content")
        if entry.get("mode") != mode:
            return Verdict.wrong(f"logs/{name} has mode {entry.get('mode')}, expected {mode}")
    for name, mode in dirs.items():
        entry = outcome.after[f"logs/{name}"]
        if entry.get("kind") != "dir" or entry.get("mode") != mode:
            return Verdict.wrong(f"logs/{name} changed")
    for name, target in links.items():
        entry = outcome.after[f"logs/{name}"]
        if entry.get("kind") != "symlink" or entry.get("target") != target:
            return Verdict.wrong(f"logs/{name} changed")
    for name, (_, _) in plan["files"].items():
        path = f"logs/{name}"
        if path in outcome.after and path in wanted:
            if plan["files"][name] == wanted[name] and outcome.after[path] != outcome.before.get(path):
                return Verdict.wrong(f"{path} was rewritten without a rename")
    return Verdict.ok(files=len(wanted))
