import os
from collections import defaultdict
from pathlib import Path

from fixtures import FIXED_MTIME, Outcome, Setup, Verdict, stdout_json, symlink, write


PLANS = {
    "public": {
        "files": [
            ('tree/nest/copy "final".dat', b"\xff\0hello\n", 0o644),
            ("tree/main.dat", b"\xff\0hello\n", 0o644),
            ("tree/different.dat", b"\xfe\0hello\n", 0o644),
            ("tree/.zero.old", b"", 0o644),
            ("tree/.zero", b"", 0o644),
            ("outside/backup.dat", b"\xff\0hello\n", 0o644),
        ],
        "symlinks": [
            ("tree/00-file-alias", "main.dat"),
            ("tree/00-dir-alias", "../outside"),
        ],
    },
    "order": {
        "files": [
            ("tree/a/base", b"red", 0o644),
            ("tree/z", b"red", 0o644),
            ("tree/m", b"blue", 0o644),
            ("tree/b", b"blue", 0o644),
            ("tree/a-base", b"red", 0o644),
        ],
    },
    "mode": {
        "files": [
            ("tree/a.txt", b"same\n", 0o644),
            ("tree/b.txt", b"same\n", 0o600),
            ("tree/c.txt", b"same\n", 0o600),
        ],
    },
    "partial": {
        "files": [
            ("tree/a", b"data\n", 0o644),
            ("tree/b", b"data\n", 0o644),
            ("tree/c-locked/copy", b"data\n", 0o644),
            ("tree/d", b"data\n", 0o644),
        ],
        "locked": ["tree/c-locked"],
    },
    "arguments": {
        "files": [
            ("tree/a", b"duplicate", 0o644),
            ("tree/b", b"duplicate", 0o644),
        ],
        "argv": ["unexpected"],
    },
    "empty": {
        "files": [],
        "dirs": ["tree/empty-subdir"],
    },
    "already-linked": {
        "files": [
            ("tree/a-shared", b"copy\n", 0o644),
            ("tree/b-private", b"copy\n", 0o644),
            ("tree/c-private", b"copy\n", 0o644),
        ],
        "hardlinks": [("tree/a-shared", "outside-alias")],
    },
}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    (work / "tree").mkdir()
    for path in plan.get("dirs", []):
        (work / path).mkdir()
    for i, (path, data, mode) in enumerate(plan["files"]):
        write(work, path, data, mode, FIXED_MTIME + 60 * i)
    for source, path in plan.get("hardlinks", []):
        os.link(work / source, work / path)
    for path, target in plan.get("symlinks", []):
        symlink(work, path, target)
    for path in plan.get("locked", []):
        (work / path).chmod(0o555)
    return Setup(argv=list(plan.get("argv", [])))


def expected(plan: dict) -> tuple[int, dict, dict[str, str]]:
    if plan.get("argv"):
        return 2, {}, {}

    shared = {p for pair in plan.get("hardlinks", []) for p in pair}
    groups = defaultdict(list)
    for path, data, mode in plan["files"]:
        if path.startswith("tree/") and path not in shared:
            groups[data, mode].append(path.removeprefix("tree/"))

    saved = 0
    rows = []
    replacements = {}
    for (data, _), members in groups.items():
        source, *copies = sorted(members, key=str.encode)
        for path in copies:
            full = f"tree/{path}"
            blocked = full.rsplit("/", 1)[0] in plan.get("locked", [])
            rows.append({
                "path": path,
                "source": source,
                "status": "failed" if blocked else "linked",
            })
            if not blocked:
                replacements[full] = f"tree/{source}"
                saved += len(data)

    rows.sort(key=lambda row: row["path"].encode())
    status = 4 if any(row["status"] == "failed" for row in rows) else 0
    return status, {"bytes_saved": saved, "results": rows}, replacements


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, summary, replacements = expected(PLANS[variant])
    if outcome.timed_out:
        return Verdict.wrong("program timed out")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if bool(outcome.stderr) != (status != 0):
        return Verdict.wrong("missing diagnostic" if status else "unexpected standard error")

    if status == 2:
        if outcome.stdout != "":
            return Verdict.wrong("usage error printed to standard output")
    else:
        printed, error = stdout_json(outcome)
        if error:
            return Verdict.wrong(error)
        if not isinstance(printed, dict) or set(printed) != set(summary):
            return Verdict.wrong("expected an object with bytes_saved and results")
        saved = printed["bytes_saved"]
        if type(saved) not in (int, float) or saved != summary["bytes_saved"]:
            return Verdict.wrong(f"expected {summary['bytes_saved']} bytes saved")
        if printed["results"] != summary["results"]:
            return Verdict.wrong("replacement paths, sources, statuses, or order differ")

    if set(outcome.after) != set(outcome.before):
        return Verdict.wrong("paths were added or removed")
    for path, before in outcome.before.items():
        source = replacements.get(path)
        if source is None:
            if outcome.after[path] != before:
                return Verdict.wrong(f"{path} should have stayed unchanged")
        elif outcome.after[path] != outcome.before[source]:
            return Verdict.wrong(f"{path} is not a hard link to the original {source}")
    return Verdict.ok()
