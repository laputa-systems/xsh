import csv
import io
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

HEADER = "date\tmetric\tvalue"

PLANS = {
    "public": {
        "tsv": "\n".join([
            HEADER,
            "2026-03-02\tlatency\t120",
            "2026-03-01\tcpu\t0.50",
            "2026-03-01\tlatency\t98",
            "",
            "2026-03-03\tcpu\t0.75",
            "2026-03-02\terrors\t3",
            "2026-03-03\tlatency\t-1",
            "2026-03-02\tcpu\t0.62",
        ]),
        "old": "stale,content\n1,2\n",
    },
    "dupes": {
        "tsv": "\n".join([
            HEADER,
            "2026-01-31\tcpu_user\t12.0",
            "2026-01-31\tCPU\t7",
            "2026-01-31\tcpu\t7",
            "2026-01-31\tcpu_user\t12.0",
            "2026-01-31\tcpu max\t100",
            "2026-01-31\tCpu.max\t99.5",
            "2026-01-31\tcpu\t7",
            "2026-01-31\tmem\t007",
            "",
        ]),
        "old": None,
    },
    "conflict": {
        "tsv": "\n".join([
            HEADER,
            "2026-04-02\tdisk\t10",
            "2026-04-01\tdisk\t55",
            "2026-04-02\tcpu\t1.5",
            "2026-04-02\tdisk\t10",
            "2026-04-01\tdisk\t56",
            "2026-04-03\tcpu\t2",
            "2026-04-02\tcpu\t1.50",
            "2026-04-01\tdisk\t55",
            "2026-04-01\tdisk\t57",
            "2026-04-03\tdisk\t4",
            "",
        ]),
        "old": "date,disk\n2026-03-31,1\n",
    },
    "quoted": {
        "tsv": "\n".join([
            HEADER,
            '2026-06-10\treq,total\t10',
            '2026-06-09\tsays "hi"\t2',
            "2026-06-09\treq,total\t8",
            '2026-06-10\t"quoted"\t0',
            "2026-06-10\tplain\t-4.25",
            "",
        ]),
        "old": None,
    },
    "malformed": {
        "tsv": "\n".join([
            HEADER,
            "2026-05-01\tcpu\t1",
            "2026-05-01\tcpu\t2",
            "2026-05-02\tcpu",
            "2026-05-02\tmem\t3",
            "",
        ]),
        "old": "date,cpu\n2026-04-30,9\n",
    },
}

DATE = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}")
NUMBER = re.compile(r"-?[0-9]+(\.[0-9]+)?")


def parse(text: str):
    """Returns ("malformed", None), ("conflict", sorted lines) or ("ok", (metrics, dates, cells))."""
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    if not lines or lines[0] != HEADER:
        return "malformed", None
    cells: dict[tuple[str, str], str] = {}
    clashes: set[tuple[str, str]] = set()
    for line in lines[1:]:
        if line == "":
            continue
        fields = line.split("\t")
        if len(fields) != 3 or not DATE.fullmatch(fields[0]) or fields[1] == "" or not NUMBER.fullmatch(fields[2]):
            return "malformed", None
        key = (fields[0], fields[1])
        if key in cells and cells[key] != fields[2]:
            clashes.add(key)
        cells.setdefault(key, fields[2])
    if clashes:
        return "conflict", sorted(f"conflict {d} {m}" for d, m in clashes)
    metrics = sorted({m for _, m in cells}, key=lambda s: s.encode())
    dates = sorted({d for d, _ in cells})
    return "ok", (metrics, dates, cells)


def expected_rows(metrics, dates, cells) -> list[list[str]]:
    return [["date", *metrics]] + [[d, *[cells.get((d, m), "") for m in metrics]] for d in dates]


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "metrics.tsv", plan["tsv"])
    if plan["old"] is not None:
        write(work, "wide.csv", plan["old"])
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    kind, found = parse(plan["tsv"])
    created = set(outcome.after) - set(outcome.before)
    if kind != "ok":
        status = 2 if kind == "malformed" else 4
        if outcome.exit != status:
            return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if outcome.after != outcome.before:
            return Verdict.wrong("the files under /work changed although the input was rejected")
        if kind == "malformed":
            if not outcome.stderr.strip():
                return Verdict.wrong("a malformed input printed nothing to standard error")
        elif outcome.stderr.splitlines() != found:
            return Verdict.wrong("the conflict lines on standard error differ from the expected ones")
        return Verdict.ok()
    metrics, dates, cells = found
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if created - {"wide.csv"} or set(outcome.before) - set(outcome.after):
        return Verdict.wrong(f"files appeared or vanished in /work: {sorted(created)}")
    if outcome.stderr.strip():
        return Verdict.wrong("something was written to standard error")
    if outcome.stdout.strip() != f"{len(dates)} dates, {len(metrics)} metrics":
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:60]!r}")
    target = work / "wide.csv"
    if not target.is_file():
        return Verdict.wrong("wide.csv was not written")
    raw = target.read_text()
    if not raw.endswith("\n"):
        return Verdict.wrong("wide.csv does not end with a newline")
    rows = list(csv.reader(io.StringIO(raw, newline="")))
    if rows != expected_rows(metrics, dates, cells):
        return Verdict.wrong("wide.csv differs from the expected table")
    return Verdict.ok(rows=len(rows) - 1, columns=len(metrics))
