import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, tree_effects, write

DATED = re.compile(r"(.+)-([0-9]{4})-([0-9]{2})-([0-9]{2})\Z")
BACKUPS = "backups"
DAYS = (31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)

# regular files: name -> distinct content; dirs: names; links: name -> target
VARIANTS = {
    "public": {
        "argv": ["2"],
        "files": [
            "db-2026-03-01.sql.gz", "db-2026-03-02.sql.gz", "db-2026-03-03.sql.gz", "db-2026-02-27.sql.gz",
            "web-2026-03-03.tar", "web-2026-01-15.tar",
            "mail-2026-03-01.tar.zst",
            "notes.txt", "README", "db-latest.sql.gz",
        ],
        "dirs": ["db-2026-01-01.d"],
        "inner": ["db-2026-01-01.d/db-2025-12-31.sql.gz"],
        "links": {"db-2026-09-09.sql.gz": "db-2026-03-03.sql.gz", "web-2027-01-01.tar": "missing-target"},
    },
    "dry-run": {
        "argv": ["--dry-run", "1"],
        "files": ["a-2025-12-31", "a-2026-01-01", "a-2025-06-30", "b-2024-02-29.bak", "b-2024-02-28.bak", "c-2026-05-05.x"],
        "dirs": [],
        "inner": [],
        "links": {},
    },
    "dates": {
        "argv": ["2"],
        "files": [
            "db-2026-02-30.sql", "db-2026-02-28.sql", "db-2026-02-27.sql", "db-2026-02-26.sql",
            "db-2026-13-01.sql", "db-2026-00-10.sql", "db-2026-04-31.sql", "db-2026-04-00.sql",
            "leap-2024-02-29.t", "leap-2024-02-28.t", "leap-2024-02-27.t",
            "cent-1900-02-29.t", "cent-1900-02-28.t", "cent-2000-02-29.t", "cent-2000-02-28.t", "cent-2000-02-27.t",
            "x-2026-01-01-2026-02-02.gz", "x-2026-01-01-2026-02-01.gz", "x-2026-01-01-2025-12-31.gz",
            "x-2026-01-01.gz", "x-2026-01-02.gz",
            "photos-2026-03-14-full.tar", "photos-2026-03-14.tar", "photos-2026-03-13.tar", "photos-2026-03-12.tar",
            "tie-2026-06-01.sql", "tie-2026-06-01.sql.gz", "tie-2026-06-01", "tie-2026-05-31.sql",
            "DB-2026-03-01.sql", "DB-2026-03-02.sql", "DB-2026-03-03.sql",
            "db.v2-2026-03-01.gz", ".hidden-2026-03-01.gz", "-2026-03-01.gz", "solo-2026-01-01.gz",
            "a-b-2026-1-01.gz", "a-b-26-01-01.gz", "2026-03-01.gz", "z-2026-03-01.tar.gz", "z-2026-03-02.tar.gz",
            "z-2026-03-03",
        ],
        "dirs": [],
        "inner": [],
        "links": {},
    },
    "usage": {
        "argv": ["0"],
        "files": ["db-2026-03-01.sql.gz", "db-2026-03-02.sql.gz"],
        "dirs": [],
        "inner": [],
        "links": {},
    },
}


def valid(year: int, month: int, day: int) -> bool:
    if not 1 <= month <= 12 or day < 1:
        return False
    leap = year % 4 == 0 and (year % 100 != 0 or year % 400 == 0)
    return day <= DAYS[month - 1] + (1 if month == 2 and leap else 0)


def prefix(name: str) -> str | None:
    found = DATED.match(name.split(".", 1)[0])
    if found is None or not valid(int(found.group(2)), int(found.group(3)), int(found.group(4))):
        return None
    return found.group(1)


def plan(variant: str) -> dict[str, str]:
    groups: dict[str, list[str]] = {}
    verdicts = {}
    for name in VARIANTS[variant]["files"]:
        owner = prefix(name)
        if owner is None:
            verdicts[name] = "skip"
        else:
            groups.setdefault(owner, []).append(name)
    keep = int(VARIANTS[variant]["argv"][-1])
    for names in groups.values():
        for rank, name in enumerate(sorted(names, key=lambda n: n.encode(), reverse=True)):
            verdicts[name] = "keep" if rank < keep else "delete"
    return verdicts


def lines(variant: str) -> list[str]:
    verdicts = plan(variant)
    return [f"{verdicts[n]} {n}" for n in sorted(verdicts, key=lambda n: n.encode())]


def setup(variant: str, work: Path) -> Setup:
    spec = VARIANTS[variant]
    (work / BACKUPS).mkdir(parents=True, exist_ok=True)
    for name in spec["files"]:
        write(work, f"{BACKUPS}/{name}", f"backup {name}\n".encode())
    for name in spec["dirs"]:
        (work / BACKUPS / name).mkdir(parents=True, exist_ok=True)
    for name in spec["inner"]:
        write(work, f"{BACKUPS}/{name}", f"inner {name}\n".encode())
    for name, target in spec["links"].items():
        symlink(work, f"{BACKUPS}/{name}", target)
    return Setup(argv=list(spec["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    effects = tree_effects(outcome.before, outcome.after)
    spec = VARIANTS[variant]
    if variant == "usage":
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed no message to standard error")
        if outcome.after != outcome.before:
            return Verdict.wrong(f"a usage error changed files: {effects}")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    verdicts = plan(variant)
    dry = "--dry-run" in spec["argv"]
    gone = sorted(f"{BACKUPS}/{n}" for n, v in verdicts.items() if v == "delete" and not dry)
    if effects["deleted"] != gone:
        return Verdict.wrong(f"deleted {effects['deleted']}, expected {gone}")
    if effects["created"] or effects["modified"] or effects["rewritten_same_content"]:
        return Verdict.wrong(f"files were created or changed: {effects}")
    found = outcome.stdout.splitlines()
    if found != lines(variant):
        return Verdict.wrong("the printed lines differ from the expected plan")
    if outcome.stdout and not outcome.stdout.endswith("\n"):
        return Verdict.wrong("the last line does not end with a newline")
    return Verdict.ok(deleted=len(gone))
