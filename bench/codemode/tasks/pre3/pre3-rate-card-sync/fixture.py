import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json, write

# A plan holds the card, the batch size, the local sheet and the service's first table
# (version, prices), then what the service answers: each update call in order ("ok", or a
# failure kind) and each re-read in order ((version, prices) or ("error", kind)). A new
# version after a successful update is the version it was sent with plus one.
PLANS = {
    "public": {
        "card": "eu-retail", "size": 3,
        "local": [("A1", 100), ("A2", 200), ("A3", 300), ("A4", 400), ("A5", 500), ("A6", 600),
                  ("A7", 700), ("A8", 800), ("A9", 900)],
        "table": (10, [("A1", 100), ("A2", 250), ("A3", 300), ("A4", 410), ("A5", 500), ("A6", 650), ("A8", 880)]),
        "updates": ["ok", "Conflict", "ok"],
        "rereads": [(15, [("A1", 100), ("A2", 200), ("A4", 400), ("A6", 600), ("A7", 700), ("A8", 880)])],
    },
    "current": {
        "card": "us-b2b", "size": 5,
        "local": [("P", 10), ("Q", 20), ("R", 30), ("S", 40)],
        "table": (3, [("S", 40), ("R", 30), ("Q", 20), ("P", 10), ("Z", 99)]),
        "updates": [], "rereads": [],
    },
    "emptied": {
        "card": "jp", "size": 2,
        "local": [("c1", 10), ("c2", 20), ("c3", 30), ("c4", 40), ("c5", 50)],
        "table": (7, [("c1", 11), ("c2", 21), ("c3", 31), ("c4", 41), ("c5", 51)]),
        "updates": ["ok", "Conflict", "ok"],
        "rereads": [(12, [("c1", 10), ("c2", 20), ("c3", 30), ("c4", 40), ("c5", 51)])],
    },
    "conflict-twice": {
        "card": "br", "size": 2,
        "local": [("D1", 5), ("D2", 6), ("D3", 7), ("D4", 8), ("D5", 9), ("D6", 10)],
        "table": (1, [("D1", 1), ("D2", 2), ("D3", 3), ("D4", 4), ("D5", 5), ("D6", 6)]),
        "updates": ["ok", "Conflict", "Conflict"],
        "rereads": [(9, [("D1", 5), ("D2", 6), ("D3", 3), ("D4", 4), ("D5", 5), ("D6", 6)])],
    },
    "denied": {
        "card": "ca", "size": 4,
        "local": [(f"E{i}", i * 100) for i in range(1, 13)],
        "table": (20, [("E1", 100), ("E2", 200)] + [(f"E{i}", i * 100 + 1) for i in range(3, 13)]),
        "updates": ["ok", "PermissionDenied"],
        "rereads": [],
    },
}


def entries(pairs: list[tuple]) -> list[dict]:
    return [{"sku": s, "cents": c} for s, c in pairs]


def walk(variant: str) -> tuple[list[tuple[str, dict]], dict]:
    """Returns the calls the rules make, in order, and the report they lead to."""
    plan = PLANS[variant]
    card, size = plan["card"], plan["size"]
    version, table = plan["table"]
    calls: list[tuple[str, dict]] = [("rates.list", {"card": card})]
    changes = [(s, c) for s, c in plan["local"] if dict(table).get(s) != c]
    skipped = len(plan["local"]) - len(changes)
    updates, rereads = iter(plan["updates"]), iter(plan["rereads"])
    updated = batches = 0
    failed = None
    for start in range(0, len(changes), size):
        pending = changes[start:start + size]
        for attempt in (1, 2):
            calls.append(("rates.update", {"card": card, "version": version, "changes": entries(pending)}))
            outcome = next(updates)
            if outcome == "ok":
                version += 1
                updated += len(pending)
                batches += 1
                break
            if outcome != "Conflict" or attempt == 2:
                failed = outcome
                break
            calls.append(("rates.list", {"card": card}))
            fresh = next(rereads)
            if fresh[0] == "error":
                failed = fresh[1]
                break
            version = fresh[0]
            kept = [(s, c) for s, c in pending if dict(fresh[1]).get(s) != c]
            skipped += len(pending) - len(kept)
            pending = kept
            if not pending:
                break
        if failed:
            break
    return calls, {"updated": updated, "skipped": skipped, "batches": batches, "version": version, "failed": failed}


def failure(kind: str) -> dict:
    return {"error": {"kind": kind, "message": f"the service answered {kind}", "performed": False}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "rates.json", json.dumps(entries(plan["local"]), indent=2) + "\n")
    calls, _ = walk(variant)
    updates, rereads = iter(plan["updates"]), iter(plan["rereads"])
    version, table = plan["table"]
    reads = [{"output": {"version": version, "rates": entries(table)}}]
    responses = []
    for capability, given in calls[1:]:
        if capability == "rates.list":
            fresh = next(rereads)
            reads.append(failure(fresh[1]) if fresh[0] == "error" else
                         {"output": {"version": fresh[0], "rates": entries(fresh[1])}})
        else:
            outcome = next(updates)
            result = {"output": {"version": given["version"] + 1}} if outcome == "ok" else failure(outcome)
            responses.append({"capability": capability, "input": given, "results": [result]})
    responses.append({"capability": "rates.list", "input": {"card": plan["card"]}, "results": reads})
    return Setup(argv=[plan["card"], str(plan["size"])], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, report = walk(variant)
    status = 0 if report["failed"] is None else 5
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("an update was sent twice")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls overlapped; they are made one at a time")
    found = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if found != calls:
        at = next((i for i, (a, b) in enumerate(zip(found, calls)) if a != b), min(len(found), len(calls)))
        return Verdict.wrong(
            f"call {at + 1} was {found[at] if at < len(found) else 'missing'}, "
            f"expected {calls[at] if at < len(calls) else 'none'}"
        )
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong(f"printed {json.dumps(printed)[:160]}, expected {json.dumps(report)[:160]}")
    return Verdict.ok(updates=len(calls_to(outcome, "rates.update")))
