import os
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

PLANS = {
    "public": {
        "dirs": ["bin", "usr/bin", "usr/local/bin"],
        "files": ["notes.txt"],
        "links": {"lnk": "usr/local", "dead": "nowhere"},
        "argv": [
            "/work/usr/bin:/work/bin:/work/usr/./bin/:/work/nope:usr/bin:/work/notes.txt"
            ":/work/lnk:/work/usr/local:/work/dead:/work/bin//"
        ],
    },
    "dots": {
        "dirs": ["a/b/c", "a/x", "deep dir/sub"],
        "files": [],
        "links": {"ln": "a/b"},
        "argv": [
            "/work/a/b/../x:/work/ln/../x:/work/a/b/c/../../x:/../work/a:/:/work/deep dir/sub/"
            ":/.././..:/work/a/b/..:/work/a/b/c/../../..:/work/ln/c:/work/a/./b/c/.."
        ],
    },
    "colons": {
        "dirs": ["a/b", "tools"],
        "files": ["a/b/file"],
        "links": {},
        "argv": [":/work/a::/work/a/b:/work/a/b/file:/work//tools/:"],
    },
    "usage": {
        "dirs": ["bin"],
        "files": [],
        "links": {},
        "argv": ["/work/bin", "/work/bin"],
    },
}


def normalize(text: str) -> str:
    parts: list[str] = []
    for part in text.split("/"):
        if part in ("", "."):
            continue
        if part == "..":
            if parts:
                parts.pop()
        else:
            parts.append(part)
    return "/" + "/".join(parts)


def is_dir(work: Path, path: str) -> bool:
    if path == "/":
        return True
    if path == "/work" or path.startswith("/work/"):
        return (work / path[len("/work/"):]).is_dir() if path != "/work" else True
    return False


def expected(variant: str, work: Path) -> tuple[list[str], list[str]]:
    kept: list[str] = []
    lines: list[str] = []
    for entry in PLANS[variant]["argv"][0].split(":"):
        reason = None
        normal = ""
        if entry == "":
            reason = "empty"
        elif not entry.startswith("/"):
            reason = "relative"
        else:
            normal = normalize(entry)
            if not is_dir(work, normal):
                reason = "missing"
            elif normal in kept:
                reason = "duplicate"
        if reason is None:
            kept.append(normal)
        else:
            lines.append(f"dropped [{entry}] {reason}")
    return kept, lines


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    for name in plan["dirs"]:
        (work / name).mkdir(parents=True, exist_ok=True)
    for name in plan["files"]:
        write(work, name, "x\n")
    for name, target in plan["links"].items():
        symlink(work, name, target)
    return Setup(argv=list(plan["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("the file system changed")
    if variant == "usage":
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed no message")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    kept, lines = expected(variant, work)
    if outcome.stdout != ":".join(kept) + "\n":
        return Verdict.wrong("the printed list differs from the expected list")
    if outcome.stderr.splitlines() != lines:
        return Verdict.wrong("the dropped-entry lines differ from the expected lines")
    return Verdict.ok(kept=len(kept), dropped=len(lines))
