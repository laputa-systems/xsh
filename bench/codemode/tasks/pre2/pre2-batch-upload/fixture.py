import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, write

TRANSIENT = ("Timeout", "Unavailable", "RateLimited")
WAITS_MS = (100, 300)
TOLERANCE_MS = 15
SERVICE_MS = 30
SIZE = 10

# variant: (record count, {batch number: the service's answers in order}); a batch not listed answers "ok" in full.
# An answer is "ok", "ok:N" (stored N records), or a failure kind.
PLANS = {
    "public": (25, {2: ["Unavailable", "ok:9"]}),
    "invalid": (34, {2: ["Timeout", "ok"], 3: ["Invalid"]}),
    "exhausted": (12, {1: ["RateLimited", "Unavailable", "Timeout"]}),
    "exact": (20, {1: ["RateLimited", "RateLimited", "ok"], 2: ["ok:8"]}),
}


def records(count: int) -> list[dict]:
    return [{"id": f"rec-{n:03d}", "qty": (n * 7) % 50 + 1} for n in range(1, count + 1)]


def batches(variant: str) -> list[list[dict]]:
    rows = records(PLANS[variant][0])
    return [rows[at:at + SIZE] for at in range(0, len(rows), SIZE)]


def stored_by(step: str, size: int) -> int:
    return int(step.split(":")[1]) if ":" in step else size


def expected(variant: str) -> dict:
    sent: list[int] = []
    done = 0
    stored = 0
    failed = None
    for number, rows in enumerate(batches(variant), start=1):
        steps = PLANS[variant][1].get(number, ["ok"])
        for attempt, step in enumerate(steps[:3], start=1):
            sent.append(number)
            if step.startswith("ok"):
                done += 1
                stored += stored_by(step, len(rows))
                break
            if step not in TRANSIENT or attempt == 3:
                failed = {"batch": number, "kind": step}
                break
        if failed is not None:
            break
    return {"sent": sent, "report": {"batches": done, "stored": stored, "failed": failed}}


def answer(number: int, step: str, size: int) -> dict:
    if step.startswith("ok"):
        return {"output": {"batch": number, "stored": stored_by(step, size)}, "delay_ms": SERVICE_MS}
    return {"error": {"kind": step, "message": f"batch {number}: {step}", "performed": False}, "delay_ms": SERVICE_MS}


def setup(variant: str, work: Path) -> Setup:
    rows = records(PLANS[variant][0])
    lines = [json.dumps(row) for row in rows]
    if variant == "exact":
        lines = ["", *lines[:7], "   ", *lines[7:], "\t", ""]
    write(work, "records.jsonl", "\n".join(lines) + "\n")
    responses = []
    for number, batch in enumerate(batches(variant), start=1):
        steps = PLANS[variant][1].get(number, ["ok"])
        responses.append({
            "capability": "records.upload", "input": {"batch": number, "records": batch},
            "results": [answer(number, step, len(batch)) for step in steps],
        })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    want = expected(variant)
    status = 4 if want["report"]["failed"] is not None else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls (wrong batch number or contents)")
    if duplicate_writes(outcome):
        return Verdict.wrong("a batch was sent again after it had succeeded or failed for good")
    calls = sorted(calls_to(outcome, "records.upload"), key=lambda c: c["seq"])
    if any(c["in_flight"] > 1 for c in calls):
        return Verdict.wrong("uploads overlapped; batches are sent one at a time")
    order = [c["input"]["batch"] for c in calls]
    if order != want["sent"]:
        return Verdict.wrong(f"the batches were sent as {order}, expected {want['sent']}")
    for batch in set(order):
        mine = [c for c in calls if c["input"]["batch"] == batch]
        for index, (before, after) in enumerate(zip(mine, mine[1:])):
            gap = after["start_ms"] - before["end_ms"]
            if gap + TOLERANCE_MS < WAITS_MS[index]:
                return Verdict.wrong(f"batch {batch}: attempt {index + 2} began {gap} ms after the failure, expected at least {WAITS_MS[index]}")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    report, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if report != want["report"]:
        return Verdict.wrong(f"printed {json.dumps(report)[:80]}, expected {json.dumps(want['report'])}")
    return Verdict.ok(calls=len(calls))
