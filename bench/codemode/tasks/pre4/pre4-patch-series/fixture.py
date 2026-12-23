from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

PLANS = {
    "public": {
        "series": "# quilt series\na.patch\n  b.patch\nc.patch\n",
        "patches": {"a.patch": "a\n", "b.patch": "b\n", "c.patch": "c\n"},
        "dirs": ["nested"],
    },
    "missing": {
        "series": "a.patch\n  \t# indented comment\n\t \ngone.txt\nz\n",
        "patches": {"a.patch": "a\n", "z": "z\n"},
        "dirs": [],
    },
    "unlisted": {
        "series": "a.patch\n",
        "patches": {"a.patch": "a\n", "extra": "x\n", "zzz.patch": "yy\n"},
        "dirs": [],
    },
    "duplicate": {
        "series": "keep.patch\ndup.patch\ndup.patch\nkeep.patch\n",
        "patches": {"keep.patch": "k\n"},
        "dirs": [],
    },
    "empty": {
        "series": "a.patch\nzero.patch\n",
        "patches": {"a.patch": "a\n", "zero.patch": "", "lonely.patch": "", "extra": " "},
        "dirs": [],
    },
    "empty-series": {
        "series": "",
        "patches": {"extra.patch": "x\n", "plain": "y\n"},
        "dirs": [],
    },
    "empty-patches": {
        "series": "a.patch\n  \t# indented comment\n\t \n",
        "patches": {},
        "dirs": [],
    },
}


def expected(variant: str) -> list[str]:
    plan = PLANS[variant]
    counts: dict[str, int] = {}
    for line in plan["series"].split("\n"):
        name = line.strip(" \t")
        if not name or name.startswith("#"):
            continue
        counts[name] = counts.get(name, 0) + 1
    files = {name: len(content.encode()) for name, content in plan["patches"].items()}
    lines: list[str] = []
    for name in sorted((n for n, count in counts.items() if count > 1), key=lambda n: n.encode()):
        lines.append(f"duplicate {name}")
    for name in sorted((n for n in counts if n not in files), key=lambda n: n.encode()):
        lines.append(f"missing {name}")
    for name in sorted((n for n in files if n not in counts), key=lambda n: n.encode()):
        lines.append(f"unlisted {name}")
    for name in sorted((n for n, size in files.items() if size == 0), key=lambda n: n.encode()):
        lines.append(f"empty {name}")
    return lines


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "series", plan["series"])
    (work / "patches").mkdir(parents=True, exist_ok=True)
    for name in plan["dirs"]:
        (work / "patches" / name).mkdir(parents=True, exist_ok=True)
    for name, content in plan["patches"].items():
        write(work, f"patches/{name}", content)
    return Setup(argv=[])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed")
    if outcome.stderr != "":
        return Verdict.wrong("standard error was not empty")
    lines = expected(variant)
    status = 4 if lines else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    wanted = "".join(line + "\n" for line in lines)
    if outcome.stdout != wanted:
        return Verdict.wrong("standard output differs from the expected lines")
    return Verdict.ok(findings=len(lines))
