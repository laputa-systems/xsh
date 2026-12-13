import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, write

# A change is (sku, expected_old, new, script). The script holds the answers the service gives, in the order
# the rules reach them: the read (a price or a failure kind), then the write ("ok" or a failure kind), then,
# after a Conflict, the re-read (a price or a failure kind) and the second write.
PLANS = {
    "public": {
        "changes": [
            ("A-100", 1000, 1200, [1000, "ok"]),
            ("B-200", 500, 450, [520]),
            ("C-300", 800, 800, [800]),
            ("D-400", 300, 350, [300, "Conflict", 300, "ok"]),
            ("E-500", 900, 950, [900, "Conflict", 910]),
            ("F-600", 100, 120, ["Unavailable"]),
            ("G-700", 250, 275, [250, "PermissionDenied"]),
            ("A-100", 1200, 1500, [1200, "ok"]),
        ],
    },
    "conflicts": {
        "changes": [
            ("h1", 100, 200, [100, "Conflict", 100, "Conflict"]),
            ("h2", 100, 200, [100, "Conflict", "NotFound"]),
            ("h3", 100, 200, [100, "Conflict", 200]),
            ("h5", 50, 60, [50, "Conflict", 50, "ok"]),
            ("h6", 70, 80, [90]),
            ("h7", 70, 80, ["NotFound"]),
            ("h8", 10, 11, [10, "Timeout"]),
            ("h9", 40, 45, [40, "Conflict", 40, "Unavailable"]),
            ("h3", 200, 250, [200, "ok"]),
        ],
    },
    "stale": {
        "changes": [
            ("p1", 100, 110, [120]),
            ("p2", 5, 6, [5, "ok"]),
            ("p3", 7, 7, [9]),
            ("p4", 20, 30, [30]),
        ],
    },
    "clean": {
        "csv": "sku,expected_old,new\n\nX-1 , 100 ,110\n  \t\nX-1,110,120\nY-2,5,5\nZ-3,0,10\n \nQ-4,300,299\nQ-4,299,301\nW-5,70,75\n",
        "changes": [
            ("X-1", 100, 110, [100, "ok"]),
            ("X-1", 110, 120, [110, "ok"]),
            ("Y-2", 5, 5, [5]),
            ("Z-3", 0, 10, [0, "ok"]),
            ("Q-4", 300, 299, [300, "ok"]),
            ("Q-4", 299, 301, [299, "ok"]),
            ("W-5", 70, 75, [70, "Conflict", 70, "ok"]),
        ],
    },
    "empty": {"csv": "sku,expected_old,new\n\n \n", "changes": []},
}


def text_of(plan: dict) -> str:
    if "csv" in plan:
        return plan["csv"]
    return "sku,expected_old,new\n" + "".join(f"{sku},{old},{new}\n" for sku, old, new, _ in plan["changes"])


def walk(change: tuple) -> tuple[list[tuple], str, object]:
    """Returns the calls the rules make for one change, its outcome and the detail that goes with it."""
    sku, expected, new, script = change
    answers = iter(script)
    calls: list[tuple] = [("prices.get", {"sku": sku})]
    read = next(answers)
    if isinstance(read, str):
        return calls, "failed", read
    if read != expected:
        return calls, "mismatched", read
    if read == new:
        return calls, "unchanged", read
    write = ("prices.set", {"sku": sku, "expected": expected, "cents": new})
    calls.append(write)
    first = next(answers)
    if first == "ok":
        return calls, "applied", None
    if first != "Conflict":
        return calls, "failed", first
    calls.append(("prices.get", {"sku": sku}))
    fresh = next(answers)
    if isinstance(fresh, str):
        return calls, "failed", fresh
    if fresh != expected:
        return calls, "mismatched", fresh
    calls.append(write)
    second = next(answers)
    return (calls, "applied", None) if second == "ok" else (calls, "failed", second)


def expected_report(variant: str) -> dict:
    report: dict = {"applied": [], "unchanged": [], "mismatched": [], "failed": []}
    for change in PLANS[variant]["changes"]:
        sku, expected, new, _ = change
        _, outcome, detail = walk(change)
        if outcome == "applied":
            report["applied"].append({"sku": sku, "old": expected, "new": new})
        elif outcome == "unchanged":
            report["unchanged"].append(sku)
        elif outcome == "mismatched":
            report["mismatched"].append({"sku": sku, "expected": expected, "current": detail})
        else:
            report["failed"].append({"sku": sku, "kind": detail})
    return report


def answer(kind: str, message: str) -> dict:
    return {"error": {"kind": kind, "message": message, "performed": False}, "delay_ms": 5}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "prices.csv", text_of(plan))
    entries: dict[str, dict] = {}
    for change in plan["changes"]:
        sku, expected, new, script = change
        calls, _, _ = walk(change)
        for step, (capability, given) in enumerate(calls):
            result = script[step]
            if capability == "prices.get":
                body = answer(result, f"{sku}: {result}") if isinstance(result, str) else {"output": {"sku": sku, "cents": result}, "delay_ms": 5}
            else:
                body = {"output": {"sku": sku, "cents": new}, "delay_ms": 5} if result == "ok" else answer(result, f"{sku}: {result}")
            key = capability + json.dumps(given, sort_keys=True)
            entries.setdefault(key, {"capability": capability, "input": given, "results": []})["results"].append(body)
    return Setup(responses=list(entries.values()))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    report = expected_report(variant)
    status = 4 if report["mismatched"] or report["failed"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a price was written or read again after its last answer")
    calls = sorted(outcome.calls, key=lambda c: c["seq"])
    if any(c["in_flight"] > 1 for c in calls):
        return Verdict.wrong("calls overlapped; the changes are handled one at a time")
    found = [(c["capability"], c["input"]) for c in calls]
    wanted = [call for change in plan["changes"] for call in walk(change)[0]]
    if found != wanted:
        at = next((i for i, (a, b) in enumerate(zip(found, wanted)) if a != b), min(len(found), len(wanted)))
        return Verdict.wrong(f"call {at + 1} was {found[at] if at < len(found) else 'missing'}, expected {wanted[at] if at < len(wanted) else 'none'}")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong(f"printed {json.dumps(printed)[:120]}, expected {json.dumps(report)[:120]}")
    return Verdict.ok(calls=len(calls), reads=len(calls_to(outcome, "prices.get")))
