import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects

LEVELS = ("DEBUG", "INFO", "WARN", "ERROR")
LINE = re.compile(r"^([0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2})(\.[0-9]{1,3})?Z (DEBUG|INFO|WARN|ERROR) (.+)$")
BOUND = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]{1,3})?Z$")

PLANS = {
    "public": {
        "argv": ["--start", "2026-03-01T10:00:00Z", "--end", "2026-03-01T12:00:00Z"],
        "lines": [
            "2026-03-01T09:59:59Z INFO before the window",
            "2026-03-01T10:00:00Z INFO window opens   exactly here",
            "2026-03-01T11:30:00Z ERROR disk /dev/sda1 is  full",
            "",
            "2026-03-01T10:15:30Z WARN out of order but inside",
            "2026-03-01T10:59:59.5Z DEBUG fraction before the hour ends",
            "not a log line at all",
            "2026-03-01T11:59:59Z ERROR last second",
            "2026-03-01T11:59:59.000Z INFO same instant as the last second",
            "2026-03-01T12:00:00Z ERROR window closes exactly here",
            "2026-03-01T11:00:00Z info lowercase level",
            "2026-03-01T11:05:00Z INFO",
            "2026-03-01T11:10:00Z WARN retry 3 of 5 for ERROR 500",
            "2026-03-01T13:00:00Z ERROR after the window",
        ],
        "final_newline": True,
    },
    "fractions": {
        "argv": ["--start", "2026-03-01T10:00:00Z"],
        "lines": [
            "2026-03-01T09:59:59.999Z ERROR just before",
            "2026-03-01T10:00:00Z WARN same instant, written without a fraction",
            "2026-03-01T10:00:00.000Z WARN same instant, written with a fraction",
            "2026-03-01T10:00:00.5Z INFO half a second",
            "2026-03-01T10:00:00.50Z INFO two digits of fraction",
            "2026-03-01T10:00:00.1234Z INFO four digits are not allowed",
            "2026-03-01T10:00:01.25Z DEBUG quarter",
            "2026-03-01T10:00:00.9Z DEBUG nine tenths",
            "2026-03-01T10:00:01.250Z DEBUG same instant as the quarter line",
            "2026-03-02T00:00:00Z INFO next day",
            "2026-03-01T10:00:00Z  INFO two spaces after the timestamp",
            "2026-03-01T10:00:00Z WARNING level not in the list",
        ],
        "final_newline": False,
    },
    "unbounded": {
        "argv": [],
        "lines": [
            "2025-12-31T23:59:59Z INFO old year",
            "2026-01-01T00:00:00Z DEBUG new year",
            "  2026-01-01T00:00:01Z INFO leading spaces",
            "2026-01-01T00:00:02Z ERROR message with Z and 2026-01-01T00:00:00Z inside",
            "2026-01-01T00:00:03z ERROR lowercase z",
            "2026-1-1T00:00:04Z ERROR short date",
            "2026-01-01 00:00:05Z ERROR space instead of T",
            "2026-01-01T00:00:06 ERROR no zone",
            "2026-01-01T00:00:07Z WARN tab\tinside message",
            "",
            "",
        ],
        "final_newline": True,
    },
    "empty": {
        "argv": ["--end", "2026-03-01T00:00:00Z", "--start", "2026-02-01T00:00:00.500Z"],
        "lines": [
            "2026-01-31T23:59:59Z INFO too early",
            "2026-02-01T00:00:00.499Z INFO still too early",
            "2026-03-01T00:00:00Z INFO too late",
            "garbage",
        ],
        "final_newline": True,
    },
    "usage": {
        "argv": ["--start", "2026-03-01T10:00:00", "--end", "2026-03-01T12:00:00Z"],
        "lines": ["2026-03-01T11:00:00Z INFO a line"],
        "final_newline": True,
    },
}


def stamp(base: str, fraction: str | None) -> str:
    digits = fraction[1:] if fraction else ""
    return f"{base}.{digits.ljust(3, '0')}"


def parse_bounds(argv: list[str]) -> tuple[str | None, str | None] | None:
    start = end = None
    index = 0
    while index < len(argv):
        name = argv[index]
        if name not in ("--start", "--end") or index + 1 >= len(argv) or not BOUND.match(argv[index + 1]):
            return None
        text = argv[index + 1][:-1]
        base, _, fraction = text.partition(".")
        value = stamp(base, "." + fraction if fraction else None)
        if name == "--start":
            start = value
        else:
            end = value
        index += 2
    return start, end


def expected(variant: str) -> dict | None:
    plan = PLANS[variant]
    bounds = parse_bounds(plan["argv"])
    if bounds is None:
        return None
    start, end = bounds
    counts = {level: 0 for level in LEVELS}
    skipped = 0
    first = last = None
    for line in plan["lines"]:
        found = LINE.match(line)
        if not found:
            skipped += 1
            continue
        instant = stamp(found.group(1), found.group(2))
        if start is not None and instant < start:
            continue
        if end is not None and instant >= end:
            continue
        counts[found.group(3)] += 1
        text = line.split(" ", 1)[0]
        if first is None or instant < first[0]:
            first = (instant, text)
        if last is None or instant >= last[0]:
            last = (instant, text)
    return {
        "counts": counts, "kept": sum(counts.values()), "skipped": skipped,
        "first": first[1] if first else None, "last": last[1] if last else None,
    }


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    text = "\n".join(plan["lines"])
    if plan["final_newline"]:
        text += "\n"
    return Setup(argv=list(plan["argv"]), stdin=text.encode())


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    effects = tree_effects(outcome.before, outcome.after)
    if any(effects[k] for k in ("created", "deleted", "modified")):
        return Verdict.wrong(f"files changed: {effects}")
    wanted = expected(variant)
    if wanted is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    try:
        found = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"standard output is not one JSON document: {error.msg}")
    if len(outcome.stdout.strip().splitlines()) != 1:
        return Verdict.wrong("standard output is not one line")
    if found != wanted:
        diff = sorted(k for k in wanted if not isinstance(found, dict) or found.get(k) != wanted[k])
        return Verdict.wrong(f"the report differs in {', '.join(diff) or 'shape'}")
    return Verdict.ok(kept=wanted["kept"], skipped=wanted["skipped"])
