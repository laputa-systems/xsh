import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, write

TRANSIENT = ("Timeout", "Unavailable", "RateLimited")
WAITS_MS = (100, 250)
TOLERANCE_MS = 15
SERVICE_MS = 40

# Each item: (id, title, body, the service's answers in order). An answer is "ok" or a failure kind.
PLANS = {
    "public": [
        ("post-101", "Spring release", "Notes for the spring release.\n", ["ok"]),
        ("post-102", "Pricing change", "New tiers start in May.", ["Unavailable", "Unavailable", "ok"]),
        ("post-103", "Maintenance window", "Saturday, 02:00 UTC.", ["RateLimited", "RateLimited", "RateLimited", "ok"]),
        ("post-104", "Bad markup", "<<broken", ["Invalid", "ok"]),
        ("post-105", "Ship it", "Done \u2713", ["ok"]),
    ],
    "kinds": [
        ("a-1", "First", "one", ["RateLimited", "Timeout", "Unavailable", "ok"]),
        ("a-2", "Second", "two", ["Conflict", "ok"]),
        ("a-3", "Third", "three", ["Timeout", "PermissionDenied", "ok"]),
        ("a-4", "Fourth", "four", ["Failed", "ok"]),
        ("a-5", "Fifth", "five", ["NotFound"]),
        ("a-6", "Sixth", "six", ["Timeout", "ok"]),
    ],
    "clean": [
        ("n1", "Alpha", "alpha body", ["ok"]),
        ("n2", "Beta", "beta body", ["Timeout", "ok"]),
        ("n3", "Gamma", "gamma body", ["ok"]),
    ],
    "empty": [],
}


def outcome_of(steps: list[str]) -> tuple[int, str]:
    """Attempts made and the final state: "ok" or the failure kind."""
    attempts = 0
    for step in steps[:3]:
        attempts += 1
        if step == "ok" or step not in TRANSIENT:
            return attempts, step
    return attempts, steps[2]


def expected(variant: str) -> list[dict]:
    rows = []
    for item_id, _, _, steps in PLANS[variant]:
        attempts, state = outcome_of(steps)
        if state == "ok":
            rows.append({"id": item_id, "status": "published", "attempts": attempts, "receipt": f"rcpt-{item_id}"})
        else:
            rows.append({"id": item_id, "status": "failed", "attempts": attempts, "kind": state})
    return rows


def answer(item_id: str, step: str) -> dict:
    if step == "ok":
        return {"output": {"id": item_id, "receipt": f"rcpt-{item_id}"}, "delay_ms": SERVICE_MS}
    return {"error": {"kind": step, "message": f"{item_id}: {step}", "performed": False}, "delay_ms": SERVICE_MS}


def setup(variant: str, work: Path) -> Setup:
    items = [{"id": i, "title": t, "body": b} for i, t, b, _ in PLANS[variant]]
    write(work, "items.json", json.dumps(items, indent=2, ensure_ascii=False) + "\n")
    responses = [
        {
            "capability": "feed.publish", "input": {"id": i, "title": t, "body": b},
            "results": [answer(i, s) for s in steps],
        }
        for i, t, b, steps in PLANS[variant]
    ]
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    rows = expected(variant)
    status = 4 if any(r["status"] == "failed" for r in rows) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("an item was published again after it had been published")
    calls = sorted(calls_to(outcome, "feed.publish"), key=lambda c: c["seq"])
    if any(c["in_flight"] > 1 for c in calls):
        return Verdict.wrong("publishes overlapped; items are published one at a time")
    order = [c["input"]["id"] for c in calls]
    collapsed = [i for n, i in enumerate(order) if n == 0 or order[n - 1] != i]
    if collapsed != [r["id"] for r in rows if r["attempts"] > 0]:
        return Verdict.wrong("items were not published one after another in file order")
    for row in rows:
        mine = [c for c in calls if c["input"]["id"] == row["id"]]
        if len(mine) != row["attempts"]:
            return Verdict.wrong(f"{row['id']} was published {len(mine)} times, expected {row['attempts']}")
        for index, (before, after) in enumerate(zip(mine, mine[1:])):
            gap = after["start_ms"] - before["end_ms"]
            if gap + TOLERANCE_MS < WAITS_MS[index]:
                return Verdict.wrong(f"{row['id']}: attempt {index + 2} began {gap} ms after the failure, expected at least {WAITS_MS[index]}")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    result, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if result != rows:
        return Verdict.wrong("the printed report differs from the expected report")
    return Verdict.ok(calls=len(calls))
