from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

# Each plan lists directories (a trailing "/" is implied), files, links (name -> target), the arguments, and
# the directories that the contract removes, in the order it prints them (paths relative to the root).
PLANS = {
    "public": {
        "dirs": ["a/b/c", "a/d", "e/g", "i/j", "z", "h"],
        "files": ["e/f.txt", "h/.hidden", "i/k.txt"],
        "links": {},
        "argv": ["/work/tree"],
        "removed": ["a/b/c", "a/b", "a/d", "a", "e/g", "i/j", "z"],
    },
    "dry-run": {
        "dirs": ["n/o/p", "n/q", "r"],
        "files": [],
        "links": {},
        "argv": ["--dry-run", "/work/tree"],
        "removed": ["n/o/p", "n/o", "n/q", "n", "r"],
    },
    "keep": {
        "dirs": ["site/cache/old", "docs/.keep", "lnk/sub", "p/q/r/s", "p/t", "u/v"],
        "files": ["site/.keep", "p/q/.keep"],
        "links": {"lnk/.keep": "/nowhere", "u/v/.keep": "../.."},
        "argv": ["/work/tree"],
        "removed": ["docs/.keep", "docs", "lnk/sub", "p/t"],
    },
    "links": {
        "dirs": ["x/real", "w/.hidden-dir", "m", "k/l"],
        "files": ["m/.gitignore"],
        "links": {"x/link": "real", "y/dangling": "missing", "k/l/up": "../../x"},
        "argv": ["/work/tree"],
        "removed": ["w/.hidden-dir", "w", "x/real"],
    },
    "usage": {
        "dirs": ["a/b"],
        "files": [],
        "links": {},
        "argv": ["--dry-run", "/work/missing"],
        "removed": None,
    },
}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    root = work / "tree"
    root.mkdir()
    for name in plan["dirs"]:
        (root / name).mkdir(parents=True, exist_ok=True)
    for name in plan["files"]:
        write(work, f"tree/{name}", "x\n")
    for name, target in plan["links"].items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        symlink(work, f"tree/{name}", target)
    return Setup(argv=list(plan["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    removed = plan["removed"]
    if removed is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed something to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.after != outcome.before:
            return Verdict.wrong("the tree changed after a usage error")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    dry = "--dry-run" in plan["argv"]
    verb = "would remove" if dry else "removed"
    if outcome.stdout.splitlines() != [f"{verb} {name}" for name in removed]:
        return Verdict.wrong("the printed lines differ from the expected ones")
    expected = set(outcome.before)
    if not dry:
        expected -= {f"tree/{name}" for name in removed}
    if set(outcome.after) != expected:
        gone = sorted(set(outcome.before) - set(outcome.after))
        extra = sorted(set(outcome.after) - expected)
        return Verdict.wrong(f"the final tree differs: removed {gone}, unexpected {extra}")
    for path, entry in outcome.before.items():
        now = outcome.after.get(path)
        if now is not None and entry["kind"] != "dir" and entry != now:
            return Verdict.wrong(f"{path} was changed")
    return Verdict.ok(removed=len(removed))
