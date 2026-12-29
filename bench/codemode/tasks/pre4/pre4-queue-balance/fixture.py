from pathlib import Path

from fixtures import (
    Outcome,
    Setup,
    Verdict,
    duplicate_writes,
    peak_in_flight,
    rejected_inputs,
    stdout_json,
)

PLANS = {
    "public": {
        "pool": "main",
        "queues": [("web", 5, 3), ("api", 1, 4), ("db", 2, 2)],
        "failures": {},
    },
    "ties": {
        "pool": "ties",
        "queues": [("q-9", 4, 2), ("b", 0, 3), ("q-10", 4, 2), ("a", 0, 3)],
        "failures": {},
    },
    "failures": {
        "pool": "fail",
        "queues": [("src", 5, 3), ("dst", 0, 4)],
        "failures": {1: "Unavailable"},
    },
    "multi": {
        "pool": "multi",
        "queues": [("alpha", 7, 5), ("delta", 0, 5), ("beta", 6, 2), ("gamma", 0, 1)],
        "failures": {},
    },
    "empty": {
        "pool": "empty",
        "queues": [],
        "failures": {},
    },
}


def simulate(variant: str) -> tuple[list[tuple[str, dict]], dict, int]:
    plan = PLANS[variant]
    queues = {qid: [pending, limit] for qid, pending, limit in plan["queues"]}
    calls: list[tuple[str, dict]] = [("queues.list", {"pool": plan["pool"]})]
    moved: list[dict] = []
    failed: dict | None = None
    while True:
        over = [(qid, pending - limit) for qid, (pending, limit) in queues.items() if pending > limit]
        if not over:
            break
        source, _ = min(over, key=lambda item: (-item[1], item[0].encode()))
        under = [(qid, limit - pending) for qid, (pending, limit) in queues.items() if pending < limit]
        dest, _ = min(under, key=lambda item: (-item[1], item[0].encode()))
        attempt = len(moved)
        calls.append(("queues.move", {"from": source, "to": dest}))
        kind = plan["failures"].get(attempt)
        if kind is not None:
            failed = {"from": source, "to": dest, "kind": kind}
            break
        moved.append({"from": source, "to": dest})
        queues[source][0] -= 1
        queues[dest][0] += 1
    return calls, {"moved": moved, "failed": failed}, 4 if failed is not None else 0


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    responses = [{
        "capability": "queues.list",
        "input": {"pool": plan["pool"]},
        "results": [{"output": [{"id": qid, "pending": pending, "limit": limit} for qid, pending, limit in plan["queues"]]}],
    }]
    calls, _, _ = simulate(variant)
    order: list[tuple[str, str]] = []
    grouped: dict[tuple[str, str], list[tuple[int, dict]]] = {}
    for index, (_, given) in enumerate(calls[1:]):
        pair = (given["from"], given["to"])
        if pair not in grouped:
            grouped[pair] = []
            order.append(pair)
        grouped[pair].append((index, given))
    for pair in order:
        source, dest = pair
        results = []
        for index, _ in grouped[pair]:
            kind = plan["failures"].get(index)
            if kind is None:
                results.append({"output": {"from": source, "to": dest}})
            else:
                results.append({"error": {"kind": kind, "message": f"{source}->{dest}: {kind}", "performed": False}})
        responses.append({"capability": "queues.move", "input": {"from": source, "to": dest}, "results": results})
    return Setup(argv=[plan["pool"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, wanted, status = simulate(variant)
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a move call was repeated")
    found = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if found != calls:
        at = next((i for i, (a, b) in enumerate(zip(found, calls)) if a != b), min(len(found), len(calls)))
        return Verdict.wrong(
            f"call {at + 1} was {found[at] if at < len(found) else 'missing'}, "
            f"expected {calls[at] if at < len(calls) else 'none'}"
        )
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls overlapped; they are made one at a time")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != wanted:
        return Verdict.wrong("the printed report differs from the expected report")
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed")
    return Verdict.ok(moves=len(wanted["moved"]))
