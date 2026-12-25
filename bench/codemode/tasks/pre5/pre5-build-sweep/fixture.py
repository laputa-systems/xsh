import re
from fnmatch import fnmatchcase
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, symlink, write


RULE = re.compile(r"(!?)([A-Za-z0-9._*-]+)(/?)")

PLANS = {
    "public": {
        "rules": "obj*.o\n!obj-keep.o\n\nbundle/\ncache\n!cache/\ntree/\n*.tmp\nstamp\n!stamp\nstamp",
        "files": [
            "bundle/bundle/obj.o", "bundle/.part.tmp", "src/bundle",
            "src/cache", "src/obj-keep.o", "src/xobj.o", "src/obj.o.old",
            "src/obj.UP.O", "src/obj\npart.o", "obj2.o", "stamp",
            "z.tmp", "A.tmp",
        ],
        "dirs": ["cache"],
        "links": {"tunnel.tmp": "../saved", "alias.tmp": "../saved/obj.o"},
        "outside": ["saved/obj.o"],
    },
    "blocked": {
        "rules": "*.tmp\nmid/\n",
        "files": ["z.tmp", "mid/keeper.txt", "a.tmp"],
    },
    "blocked-unlink": {
        "rules": "*.tmp\n",
        "files": ["z.tmp", "frozen/locked.tmp", "before/old.tmp"],
        "readonly_dirs": ["frozen"],
    },
    "dry-run": {
        "argv": ["--dry-run"],
        "rules": "*.tmp\nmid/\n",
        "files": ["z.tmp", "mid/keeper.txt", "a.tmp"],
    },
    "malformed-crlf": {
        "rules": "*.tmp\nbundle/\r\n",
        "files": ["a.tmp"],
        "dirs": ["bundle"],
    },
    "malformed-stars": {
        "rules": "*.tmp\nobj**.o\n",
        "files": ["a.tmp", "obj2.o"],
    },
    "empty": {
        "rules": "\n",
        "files": ["old.tmp"],
        "dirs": ["bundle"],
    },
    "usage": {
        "argv": ["--preview"],
        "rules": "*.tmp\n",
        "files": ["old.tmp"],
    },
}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    (work / "tree").mkdir()
    write(work, "sweep.rules", plan["rules"])
    for path in plan.get("dirs", []):
        (work / "tree" / path).mkdir(parents=True, exist_ok=True)
    for path in plan["files"]:
        write(work, "tree/" + path, f"build data: {path}\n")
    for path in plan.get("outside", []):
        write(work, path, "outside the sweep root\n")
    for path, target in plan.get("links", {}).items():
        symlink(work, "tree/" + path, target)
    for path in plan.get("readonly_dirs", []):
        (work / "tree" / path).chmod(0o555)
    return Setup(argv=list(plan.get("argv", [])))


def expected(variant: str) -> tuple[int, dict | None]:
    data = PLANS[variant]
    args = data.get("argv", [])
    if args not in ([], ["--dry-run"]):
        return 2, None

    rules = []
    for line in data["rules"].split("\n"):
        if not line:
            continue
        match = RULE.fullmatch(line)
        if not match or match[2].count("*") > 1:
            return 2, None
        rules.append(match.groups())

    entries = {path: "dir" for path in data.get("dirs", [])}
    entries.update((path, "file") for path in data["files"])
    entries.update((path, "link") for path in data.get("links", {}))
    for path in list(entries):
        parts = path.split("/")
        for end in range(1, len(parts)):
            entries["/".join(parts[:end])] = "dir"

    planned = []
    for path, kind in entries.items():
        if kind == "link":
            continue
        name = path.rsplit("/", 1)[-1]
        for negated, pattern, dir_only in reversed(rules):
            if (not dir_only or kind == "dir") and fnmatchcase(name, pattern):
                if not negated:
                    planned.append(path)
                break
    planned.sort(key=lambda path: (-path.count("/"), path.encode("utf-8")))

    deleted = []
    failed = None
    if not args:
        live = set(entries)
        readonly_dirs = set(data.get("readonly_dirs", []))
        for path in planned:
            parent = path.rpartition("/")[0]
            nonempty = entries[path] == "dir" and any(p.startswith(path + "/") for p in live)
            if parent in readonly_dirs or nonempty:
                failed = path
                break
            live.remove(path)
            deleted.append(path)
    return (4 if failed is not None else 0), {
        "planned": planned,
        "deleted": deleted,
        "failed": failed,
    }


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, report = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if bool(outcome.stderr) != (status != 0):
        return Verdict.wrong("expected a diagnostic on stderr" if status else "stderr was not empty")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("rejected input produced stdout")
        removed = set()
    else:
        printed, error = stdout_json(outcome)
        if error is not None:
            return Verdict.wrong(error)
        if not isinstance(printed, dict) or printed.keys() != report.keys():
            return Verdict.wrong("expected exactly the planned, deleted, and failed fields")
        for key, value in report.items():
            if printed[key] != value:
                return Verdict.wrong(f"{key} differs from the expected report")
        removed = {"tree/" + path for path in report["deleted"]}

    wanted = {path: info for path, info in outcome.before.items() if path not in removed}
    for path in sorted(wanted.keys() | outcome.after.keys(), key=lambda p: p.encode("utf-8")):
        if path not in wanted:
            return Verdict.wrong(f"{path} should have been deleted" if path in removed else f"{path} was created")
        if path not in outcome.after:
            return Verdict.wrong(f"{path} was unexpectedly removed")
        if outcome.after[path] != wanted[path]:
            return Verdict.wrong(f"{path} was modified")
    return Verdict.ok()
