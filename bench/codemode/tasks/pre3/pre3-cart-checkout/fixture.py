from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, write
import json

# A line is (sku, quantity). "reserve" maps a merged sku to a failure kind, "release" maps a reservation to one,
# "confirm" is a failure kind for orders.confirm.
PLANS = {
    "public": {
        "order": "o-501",
        "lines": [("A", 2), ("B", 1), ("A", 3), ("C", 4)],
        "reserve": {}, "release": {}, "confirm": None,
    },
    "short": {
        "order": "o-502",
        "lines": [("P", 1), ("Q", 2), ("R", 1), ("S", 1)],
        "reserve": {"R": "Conflict"}, "release": {}, "confirm": None,
    },
    "leak": {
        "order": "o-503",
        "lines": [("X", 1), ("Y", 3), ("X", 1), ("Z", 2), ("W", 5)],
        "reserve": {"W": "Unavailable"}, "release": {"R-o-503-Y": "Timeout"}, "confirm": None,
    },
    "unconfirmed": {
        "order": "o-504",
        "lines": [("M", 1), ("N", 1)],
        "reserve": {}, "release": {}, "confirm": "PermissionDenied",
    },
    "empty": {
        "order": "o-505",
        "lines": [],
        "reserve": {}, "release": {}, "confirm": None,
    },
}


def merged(lines: list[tuple[str, int]]) -> list[tuple[str, int]]:
    totals: dict[str, int] = {}
    for sku, quantity in lines:
        totals[sku] = totals.get(sku, 0) + quantity
    return list(totals.items())


def reservation(order: str, sku: str) -> str:
    return f"R-{order}-{sku}"


def script(variant: str) -> tuple[list[tuple[str, dict]], list[str], int]:
    """The calls the contract makes, in order, the printed lines, and the exit status."""
    plan = PLANS[variant]
    order = plan["order"]
    lines = merged(plan["lines"])
    if not lines:
        return [], [f"empty {order}"], 0
    calls: list[tuple[str, dict]] = []
    held: list[str] = []
    headline = None
    for sku, quantity in lines:
        calls.append(("stock.reserve", {"order": order, "sku": sku, "quantity": quantity}))
        if sku in plan["reserve"]:
            headline = f"rejected {sku} {plan['reserve'][sku]}"
            break
        held.append(reservation(order, sku))
    if headline is None:
        calls.append(("orders.confirm", {"order": order, "reservations": list(held)}))
        if plan["confirm"] is None:
            return calls, [f"confirmed {order}"], 0
        headline = f"unconfirmed {plan['confirm']}"
    printed = [headline]
    for name in reversed(held):
        calls.append(("stock.release", {"reservation": name}))
        if name in plan["release"]:
            printed.append(f"leaked {name} {plan['release'][name]}")
    return calls, printed, 5 if len(printed) > 1 else 4


def failure(kind: str) -> dict:
    return {"error": {"kind": kind, "message": f"the service said {kind}"}, "delay_ms": 20}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    order = plan["order"]
    cart = {"order": order, "lines": [{"sku": s, "quantity": q} for s, q in plan["lines"]]}
    write(work, "cart.json", json.dumps(cart, indent=2) + "\n")
    responses = []
    held = []
    for sku, quantity in merged(plan["lines"]):
        if sku in plan["reserve"]:
            result = failure(plan["reserve"][sku])
        else:
            result = {"output": {"id": reservation(order, sku), "sku": sku, "quantity": quantity}, "delay_ms": 20}
            held.append(reservation(order, sku))
        responses.append({
            "capability": "stock.reserve", "input": {"order": order, "sku": sku, "quantity": quantity}, "results": [result],
        })
    for name in held:
        result = failure(plan["release"][name]) if name in plan["release"] else {"output": {"id": name}, "delay_ms": 20}
        responses.append({"capability": "stock.release", "input": {"reservation": name}, "results": [result]})
    if held:
        result = failure(plan["confirm"]) if plan["confirm"] else {
            "output": {"order": order, "status": "confirmed"}, "delay_ms": 20,
        }
        responses.append({
            "capability": "orders.confirm", "input": {"order": order, "reservations": held}, "results": [result],
        })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, printed, status = script(variant)
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a write was repeated after it had been served")
    seen = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if seen != calls:
        names = [f"{cap}:{json.dumps(inp, sort_keys=True)}" for cap, inp in seen]
        return Verdict.wrong(f"the calls differ from the expected ones: made {names}")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls were not made one at a time")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stdout.splitlines() != printed:
        return Verdict.wrong("the printed lines differ from the expected ones")
    return Verdict.ok(reserved=len(calls_to(outcome, "stock.reserve")), released=len(calls_to(outcome, "stock.release")))
