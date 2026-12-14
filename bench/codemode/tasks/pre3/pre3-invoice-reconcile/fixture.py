import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, peak_in_flight, rejected_inputs, stdout_json

# A page is (cursor, script, items, next). The script lists what each request for the page
# gets: a failure kind, or "ok" (which serves the page). Items are (ref, cents) for an
# invoice page and (id, ref, cents) for a payment page.
PLANS = {
    "public": {
        "invoices": [
            (None, ["ok"], [("INV-0004", 2500), ("INV-0003", 8000), ("INV-0001", 12000)], "iv-7c1"),
            ("iv-7c1", ["ok"], [("INV-0005", 9900), ("INV-0002", 5000)], None),
        ],
        "payments": [
            (None, ["RateLimited", "ok"], [("p-01", "INV-0001", 12000), ("p-02", "INV-0002", 2000),
                                          ("p-03", "INV-0003", 9000), ("p-04", "INV-0099", 700)], "py-3d9"),
            ("py-3d9", ["ok"], [("p-05", "INV-0002", 2000), ("p-06", "INV-0005", 4900),
                               ("p-07", "INV-0005", 5000)], None),
        ],
    },
    "normalized": {
        "invoices": [
            (None, ["ok"], [("INV-100", 400), ("INV-101", 250)], "ix-a"),
            ("ix-a", ["RateLimited", "RateLimited", "ok"], [("INV-102", 1000), ("INV-103", 60)], None),
        ],
        "payments": [
            (None, ["ok"], [("q1", "inv-100", 400), ("q2", " INV-101 ", 100), ("q3", "Inv-101", 150)], "px-b"),
            ("px-b", ["ok"], [], "px-c"),
            ("px-c", ["RateLimited", "ok"], [("q4", "INV-102", 600), ("q5", "inv-102 ", 300),
                                            ("q6", "INV-1O3", 60), ("q7", " inv-104", 5)], None),
        ],
    },
    "exhausted": {
        "invoices": [
            (None, ["ok"], [("INV-1", 100)], "ie-1"),
            ("ie-1", ["RateLimited", "RateLimited", "RateLimited"], [], None),
        ],
        "payments": [(None, ["ok"], [("z1", "INV-1", 100)], None)],
    },
    "no-retry": {
        "invoices": [(None, ["ok"], [("INV-7", 700), ("INV-8", 800)], None)],
        "payments": [
            (None, ["Timeout", "ok"], [("n1", "INV-7", 700), ("n2", "INV-8", 800)], "pn-2"),
            ("pn-2", ["ok"], [], None),
        ],
    },
    "clean": {
        "invoices": [(None, ["ok"], [("A-1", 500), ("A-2", 1500)], None)],
        "payments": [(None, ["ok"], [("c1", "a-1", 200), ("c2", " A-1", 300), ("c3", "A-2 ", 1500)], None)],
    },
}


def canon(ref: str) -> str:
    return ref.strip(" ").upper()


def walk(variant: str) -> tuple[list[tuple[str, object]], str | None]:
    """Returns the requests the rules make, in order, and the final failure kind if any."""
    plan = PLANS[variant]
    calls: list[tuple[str, object]] = []
    for capability, key in (("invoices.page", "invoices"), ("payments.page", "payments")):
        for cursor, script, _, _ in plan[key]:
            for attempt, step in enumerate(script, start=1):
                calls.append((capability, cursor))
                if step == "ok":
                    break
                if step != "RateLimited" or attempt == 3:
                    return calls, step
    return calls, None


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    invoices = [(r, c) for _, _, items, _ in plan["invoices"] for r, c in items]
    paid: dict[str, int] = {}
    orphans = []
    known = {canon(r) for r, _ in invoices}
    for _, _, items, _ in plan["payments"]:
        for pid, ref, cents in items:
            if canon(ref) in known:
                paid[canon(ref)] = paid.get(canon(ref), 0) + cents
            else:
                orphans.append(pid)
    unpaid, overpaid = [], []
    for ref, cents in sorted(invoices, key=lambda i: i[0].encode()):
        total = paid.get(canon(ref), 0)
        if total < cents:
            unpaid.append({"ref": ref, "cents": cents - total})
        elif total > cents:
            overpaid.append({"ref": ref, "cents": total - cents})
    return {"unpaid": unpaid, "overpaid": overpaid, "orphans": orphans}


def failure_result(kind: str) -> dict:
    return {"error": {"kind": kind, "message": f"the service answered {kind}", "performed": False}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    responses = []
    for capability, key in (("invoices.page", "invoices"), ("payments.page", "payments")):
        for cursor, script, items, following in plan[key]:
            rows = [{"ref": r, "cents": c} for r, c in items] if key == "invoices" else [
                {"id": i, "ref": r, "cents": c} for i, r, c in items]
            results = [{"output": {"items": rows, "next": following}} if step == "ok" else failure_result(step)
                       for step in script]
            responses.append({"capability": capability, "input": {"cursor": cursor}, "results": results})
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    wanted_calls, failure = walk(variant)
    result = expected(variant)
    if failure is not None:
        status = 5
    else:
        status = 4 if any(result.values()) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("requests overlapped; they are made one at a time")
    found = [(c["capability"], c["input"]["cursor"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if found != wanted_calls:
        at = next((i for i, (a, b) in enumerate(zip(found, wanted_calls)) if a != b), min(len(found), len(wanted_calls)))
        return Verdict.wrong(
            f"request {at + 1} was {found[at] if at < len(found) else 'missing'}, "
            f"expected {wanted_calls[at] if at < len(wanted_calls) else 'none'}"
        )
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    if failure is not None:
        if outcome.stdout.strip():
            return Verdict.wrong("a failed run printed to standard output")
        if not any(line.strip() == f"failed: {failure}" for line in outcome.stderr.splitlines()):
            return Verdict.wrong(f"standard error lacks 'failed: {failure}'")
        return Verdict.ok(requests=len(found))
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != result:
        return Verdict.wrong(f"printed {json.dumps(printed)[:160]}, expected {json.dumps(result)[:160]}")
    return Verdict.ok(requests=len(found), payments=len(calls_to(outcome, "payments.page")))
