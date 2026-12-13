import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, tree_effects

LIMIT = 3

# A receive answer is a list of (id, body) messages, or ("err", KIND). An id's write answer is "ok" or a
# failure kind; ids not listed in "writes" succeed.
PLANS = {
    "public": {
        "receives": [
            [("m1", '{"type": "resize", "n": 3}'), ("m2", "not json at all"), ("m3", '{"type":"email","to":"ana"}')],
            [("m4", ' {"type": "resize"}\n'), ("m2", "not json at all"), ("m5", '{"type": 5}')],
            [("m6", '{"kind": "resize"}'), ("m1", '{"type": "resize", "n": 3}'), ("m7", '{"type":"email"}')],
            [("m8", "[1, 2]"), ("m9", ""), ("m10", '"just a string"')],
            [("m11", '{"type":"index","extra":{"deep":[1,2,3]}}')],
            [],
        ],
        "writes": {},
    },
    "failures": {
        "receives": [
            [("f1", '{"type": "a"}'), ("f2", "{"), ("f3", '{"type": "b"}')],
            [("f4", '{"type": "a"}'), ("f2", "{"), ("f5", "null"), ("f1", '{"type": "a"}')],
            [],
        ],
        "writes": {"f1": "Unavailable", "f2": "Timeout", "f4": "Conflict", "f5": "RateLimited"},
    },
    "recover": {
        "receives": [
            ("err", "Unavailable"), ("err", "RateLimited"),
            [("r1", '{"type": "x"}'), ("r2", "oops")],
            ("err", "Timeout"),
            [("r3", '{"type": "y"}')],
            [],
        ],
        "writes": {},
    },
    "abort": {
        "receives": [
            [("a1", '{"type": "x"}'), ("a2", "oops")],
            ("err", "Unavailable"), ("err", "Unavailable"), ("err", "Failed"),
            [("never", '{"type": "z"}')],
        ],
        "writes": {},
    },
    "empty": {
        "receives": [[]],
        "writes": {},
    },
}


def classify(body: str) -> str | None:
    """The message's type when the body is JSON for an object with a string type, else None."""
    try:
        value = json.loads(body)
    except json.JSONDecodeError:
        return None
    if isinstance(value, dict) and isinstance(value.get("type"), str):
        return value["type"]
    return None


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    summary = {"acked": 0, "dead_lettered": 0, "failed": 0, "duplicates": 0, "batches": 0, "drained": False, "by_type": {}}
    handled: set[str] = set()
    acks: list[str] = []
    dead: list[str] = []
    calls = 0
    consecutive = 0
    for answer in plan["receives"]:
        calls += 1
        if isinstance(answer, tuple):
            consecutive += 1
            if consecutive == 3:
                break
            continue
        consecutive = 0
        if not answer:
            summary["drained"] = True
            break
        summary["batches"] += 1
        for message_id, body in answer:
            if message_id in handled:
                summary["duplicates"] += 1
                continue
            handled.add(message_id)
            kind = classify(body)
            result = plan["writes"].get(message_id, "ok")
            (acks if kind is not None else dead).append(message_id)
            if result != "ok":
                summary["failed"] += 1
            elif kind is not None:
                summary["acked"] += 1
                summary["by_type"][kind] = summary["by_type"].get(kind, 0) + 1
            else:
                summary["dead_lettered"] += 1
    return {"summary": summary, "acks": acks, "dead": dead, "receives": calls}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    results = []
    for answer in plan["receives"]:
        if isinstance(answer, tuple):
            results.append({"error": {"kind": answer[1], "message": f"receive failed: {answer[1].lower()}"}})
        else:
            results.append({"output": {"messages": [{"id": i, "body": b} for i, b in answer]}})
    responses = [{"capability": "queue.receive", "input": {"limit": LIMIT}, "results": results}]
    seen: set[str] = set()
    for answer in plan["receives"]:
        if isinstance(answer, tuple):
            continue
        for message_id, body in answer:
            if message_id in seen:
                continue
            seen.add(message_id)
            outcome = plan["writes"].get(message_id, "ok")
            result = (
                {"output": {"id": message_id}} if outcome == "ok"
                else {"error": {"kind": outcome, "message": f"{message_id}: {outcome.lower()}"}}
            )
            if classify(body) is not None:
                responses.append({"capability": "queue.ack", "input": {"id": message_id}, "results": [result]})
            else:
                responses.append({
                    "capability": "queue.dead_letter", "input": {"id": message_id, "reason": "malformed"},
                    "results": [result],
                })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    wanted = expected(variant)
    summary = wanted["summary"]
    status = 0 if summary["drained"] and summary["failed"] == 0 else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a message was acknowledged or dead-lettered twice")
    acked = [c["input"]["id"] for c in calls_to(outcome, "queue.ack")]
    dead = [c["input"]["id"] for c in calls_to(outcome, "queue.dead_letter")]
    if sorted(acked) != sorted(wanted["acks"]):
        return Verdict.wrong(f"acknowledged {sorted(acked)}, expected {sorted(wanted['acks'])}")
    if sorted(dead) != sorted(wanted["dead"]):
        return Verdict.wrong(f"dead-lettered {sorted(dead)}, expected {sorted(wanted['dead'])}")
    if len(set(acked) & set(dead)):
        return Verdict.wrong("a message was both acknowledged and dead-lettered")
    received = len(calls_to(outcome, "queue.receive"))
    if received != wanted["receives"]:
        return Verdict.wrong(f"{received} receive calls, expected {wanted['receives']}")
    effects = tree_effects(outcome.before, outcome.after)
    if any(effects[k] for k in ("created", "deleted", "modified")):
        return Verdict.wrong(f"files changed: {effects}")
    if len(outcome.stdout.strip().splitlines()) != 1:
        return Verdict.wrong("standard output is not one line")
    try:
        found = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"standard output is not JSON: {error.msg}")
    if found != summary:
        diff = sorted(k for k in summary if not isinstance(found, dict) or found.get(k) != summary[k])
        return Verdict.wrong(f"the counts differ in {', '.join(diff) or 'shape'}")
    return Verdict.ok(received=received)
