import re
from datetime import datetime, timedelta, timezone
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

STAMP = re.compile(r"([0-9]{4}-[0-9]{2}-[0-9]{2})T([0-9]{2}:[0-9]{2}):[0-9]{2}(Z|[+-][0-9]{2}:[0-9]{2}) .+")
WINDOW = re.compile(r"[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])T([01][0-9]|2[0-3]):[0-5][0-9]")

PLANS = {
    "public": {
        "argv": ["2026-03-01T10:05", "2026-03-01T10:09"],
        "log": "\n".join([
            "2026-03-01T10:04:59Z GET /early",
            "2026-03-01T10:05:00Z GET /first",
            "2026-03-01T10:05:41Z GET /a",
            "2026-03-01T12:05:10+02:00 GET /offset-same-minute",
            "",
            "2026-03-01T10:06:30Z POST /b",
            "2026-03-01T10:07:15Z GET /c",
            "2026-03-01T10:07:20Z",
            "2026-03-01T10:07:20z GET /lowercase",
            "2026-03-01T10:07:20+0200 GET /nocolon",
            "   ",
            "2026-03-01T05:07:59-05:00 GET /negative",
            "2026-03-01T10:08:59Z GET /last-in-window",
            "2026-03-01T10:09:00Z GET /end-excluded",
            "garbage",
            "2026-03-01T10:06:00Z GET /no-trailing-newline",
        ]),
    },
    "offsets": {
        "argv": ["2028-02-29T23:00", "2028-03-01T03:00"],
        "log": "\n".join([
            "2028-02-29T23:58:10Z start",
            "2028-02-29T23:59:59Z x",
            "2028-02-29T21:58:00-02:00 shifted past midnight",
            "2028-03-01T06:28:30+05:30 half hour",
            "2028-03-01T00:58:00+01:00 before midnight utc",
            "2028-02-28T23:59:00-05:00 too early",
            "2028-03-01T03:00:00Z at end",
            "2028-03-01T02:59:59Z last second",
            "2027-12-31T23:59:30-05:00 new year elsewhere",
            "2028-02-29T22:59:59Z just before start",
            "2028-03-01T00:00:00Z midnight",
            "2028-03-01T02:30:00-00:30 odd",
            "",
        ]),
    },
    "ties": {
        "argv": ["2026-12-31T23:58", "2027-01-01T00:04"],
        "log": "\n".join([
            "2026-12-31T23:58:01Z a",
            "2026-12-31T23:58:02Z b",
            "2027-01-01T01:02:00+01:00 c",
            "2026-12-31T23:59:00Z d",
            "2026-12-31T18:59:30-05:00 e",
            "2027-01-01T00:01:00Z f",
            "2027-01-01T00:01:59Z g",
            "2027-01-01T00:03:00Z h",
            "2027-01-01T00:03:30Z i",
            "oops",
            "",
        ]),
    },
    "empty": {
        "argv": ["2026-05-05T08:00", "2026-05-05T09:00"],
        "log": "\n".join([
            "2026-05-05T07:59:59Z before",
            "2026-05-05T09:00:00Z after",
            "not a request",
            "2026-05-05T09:00:00 missing zone",
            "",
            "",
            "2026-05-05T12:00:00+02:00 two hours off",
            "2026-05-05T09:59:00+02:00 almost",
            "2026-05-05T09:30:00-02:00 two hours the other way",
            "2026-05-05T08:00:00Z",
        ]),
    },
    "usage": {
        "argv": ["2026-03-01T10:05", "2026-03-01T10:05"],
        "log": "2026-03-01T10:05:00Z a\n",
    },
}


def minute_of(line: str) -> str | None:
    found = STAMP.fullmatch(line)
    if found is None:
        return None
    day, clock, zone = found.groups()
    moment = datetime.strptime(f"{day}T{clock}", "%Y-%m-%dT%H:%M")
    if zone != "Z":
        sign = 1 if zone[0] == "+" else -1
        offset = timedelta(hours=int(zone[1:3]), minutes=int(zone[4:6]))
        moment -= sign * offset
    return moment.strftime("%Y-%m-%dT%H:%M")


def expected(variant: str) -> list[str] | None:
    plan = PLANS[variant]
    first, stop = plan["argv"]
    if not (WINDOW.fullmatch(first) and WINDOW.fullmatch(stop)) or first >= stop:
        return None
    lines = plan["log"].split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    counts: dict[str, int] = {}
    skipped = 0
    for line in lines:
        if line == "":
            continue
        minute = minute_of(line)
        if minute is None:
            skipped += 1
        elif first <= minute < stop:
            counts[minute] = counts.get(minute, 0) + 1
    total = sum(counts.values())
    best = max(counts.values(), default=0)
    busiest = ",".join(m for m in sorted(counts) if counts[m] == best)
    out = [f"requests {total}", f"skipped {skipped}", f"busiest {busiest} {best}" if counts else "busiest none"]
    return out + [f"{m} {counts[m]} {'#' * counts[m]}" for m in sorted(counts)]


def setup(variant: str, work: Path) -> Setup:
    write(work, "requests.log", PLANS[variant]["log"])
    return Setup(argv=list(PLANS[variant]["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    want = expected(variant)
    if want is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed something to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if outcome.stdout.splitlines() != want:
        return Verdict.wrong("the printed lines differ from the expected ones")
    if outcome.after != outcome.before:
        return Verdict.wrong("the files under /work changed")
    return Verdict.ok(lines=len(want))
