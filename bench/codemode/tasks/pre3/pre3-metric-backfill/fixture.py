import json
import re
from datetime import date, timedelta
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, write

# "have" lists the days (with values) the service already holds in the range; "csv" is the local file's rows.
PLANS = {
    "public": {
        "argv": ["cpu.load", "2026-12-29", "2027-01-03", "2"],
        "have": [("2026-12-30", 5), ("2027-01-02", 7)],
        "csv": [
            ("2026-12-28", 95), ("2026-12-29", 12), ("2026-12-30", 99), ("2026-12-31", 3), ("2027-01-03", -1),
            ("2027-01-04", 8),
        ],
        "fail": {},
    },
    "leap": {
        "argv": ["disk.used", "2028-02-27", "2028-03-02", "3"],
        "have": [],
        "csv": [
            ("2028-02-27", 10), ("2028-02-28", 11), ("2028-02-29", 12), ("2028-03-01", 13),
            ("2028-03-02", 14),
        ],
        "fail": {},
    },
    "failing": {
        "argv": ["queue.depth", "2026-06-01", "2026-06-10", "3"],
        "have": [("2026-06-04", 4), ("2026-06-05", 5)],
        "csv": [(f"2026-06-{d:02d}", d * 10) for d in range(1, 11)],
        "fail": {1: "Unavailable"},
    },
    "complete": {
        "argv": ["mem.free", "2026-09-01", "2026-09-03", "5"],
        "have": [("2026-09-01", 1), ("2026-09-02", 2), ("2026-09-03", 3)],
        "csv": [("2026-09-02", 20), ("2026-09-04", 40)],
        "fail": {},
    },
    "usage": {
        "argv": ["cpu.load", "2027-02-29", "2027-03-02", "3"],
        "have": [],
        "csv": [("2027-03-01", 1)],
        "fail": {},
    },
}
DAY = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}")


def parse_day(text: str) -> date | None:
    if not DAY.fullmatch(text):
        return None
    try:
        return date.fromisoformat(text)
    except ValueError:
        return None


def contract(variant: str):
    """None for a usage error; else (gaps, batches, unfilled)."""
    plan = PLANS[variant]
    if len(plan["argv"]) != 4:
        return None
    metric, first_text, last_text, size_text = plan["argv"]
    first, last = parse_day(first_text), parse_day(last_text)
    if first is None or last is None or first > last or not re.fullmatch(r"[0-9]+", size_text) or int(size_text) < 1:
        return None
    size = int(size_text)
    held = {day for day, _ in plan["have"]}
    local = dict(plan["csv"])
    gaps = []
    day = first
    while day <= last:
        if day.isoformat() not in held:
            gaps.append(day.isoformat())
        day += timedelta(days=1)
    fillable = [d for d in gaps if d in local]
    unfilled = [d for d in gaps if d not in local]
    batches = [fillable[i:i + size] for i in range(0, len(fillable), size)]
    return gaps, batches, unfilled


def expected(variant: str) -> tuple[dict, int]:
    plan = PLANS[variant]
    gaps, batches, unfilled = contract(variant)
    filled, failed = [], []
    for index, batch in enumerate(batches):
        (failed if index in plan["fail"] else filled).extend(batch)
    report = {"gaps": len(gaps), "filled": filled, "unfilled": unfilled, "failed": failed}
    return report, 4 if failed else 0


def points(variant: str, batch: list[str]) -> list[dict]:
    local = dict(PLANS[variant]["csv"])
    return [{"day": d, "value": local[d]} for d in batch]


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    rows = "".join(f"{d},{v}\n" for d, v in plan["csv"])
    write(work, "fill.csv", "day,value\n" + rows)
    wanted = contract(variant)
    if wanted is None:
        return Setup(argv=list(plan["argv"]), responses=[])
    metric, first, last, _ = plan["argv"]
    existing = [{"day": d, "value": v} for d, v in plan["have"]]
    responses = [{
        "capability": "series.points", "input": {"metric": metric, "from_day": first, "to_day": last},
        "results": [{"output": existing}],
    }]
    for index, batch in enumerate(wanted[1]):
        if index in plan["fail"]:
            result = {"error": {"kind": plan["fail"][index], "message": "the series store failed"}, "delay_ms": 20}
        else:
            result = {"output": {"written": len(batch)}, "delay_ms": 20}
        responses.append({
            "capability": "series.backfill", "input": {"metric": metric, "points": points(variant, batch)},
            "results": [result],
        })
    return Setup(argv=list(plan["argv"]), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    wanted = contract(variant)
    if wanted is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed something to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.calls:
            return Verdict.wrong("the service was called after a usage error")
        return Verdict.ok()
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a batch was written again after it had been served")
    if len(calls_to(outcome, "series.points")) != 1:
        return Verdict.wrong(f"series_points was called {len(calls_to(outcome, 'series.points'))} times, expected 1")
    writes = sorted(calls_to(outcome, "series.backfill"), key=lambda c: c["seq"])
    made = [c["input"]["points"] for c in writes]
    want = [points(variant, batch) for batch in wanted[1]]
    if made != want:
        return Verdict.wrong(f"the batches written were {[[p['day'] for p in b] for b in made]}, expected {[[p['day'] for p in b] for b in want]}")
    if peak_in_flight(writes) > 1:
        return Verdict.wrong("batches were not written one at a time")
    report, status = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    try:
        printed = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"standard output is not one JSON document: {error.msg}")
    if printed != report:
        return Verdict.wrong("the printed report differs from the expected one")
    return Verdict.ok(batches=len(writes))
