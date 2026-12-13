from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs

# An order row is (id, payment, refunded, cents); a refund script lists the answer of each call to
# refunds.issue for that order: "ok" or a failure kind.
PLANS = {
    "public": {
        "store": "north",
        "rows": [
            ("o-1001", "failed", False, 2500),
            ("o-1002", "paid", False, 1800),
            ("o-1003", "failed", True, 999),
            ("o-1004", "failed", False, 4200),
            ("o-1005", "failed", False, 150),
            ("o-1006", "pending", False, 700),
            ("o-1007", "failed", False, 3100),
        ],
        "scripts": {
            "o-1001": ["ok"],
            "o-1004": ["Timeout", "ok"],
            "o-1005": ["Unavailable"],
            "o-1007": ["ok"],
        },
    },
    "exhausted": {
        "store": "east-3",
        "rows": [
            ("e-1", "failed", False, 500),
            ("e-2", "failed", False, 1200),
            ("e-3", "Failed", False, 300),
            ("e-4", "failed", False, 800),
            ("e-1", "failed", False, 500),
            ("e-5", "failed", False, 90),
            ("e-6", "failed", False, 640),
            ("e-2", "failed", False, 1200),
            ("e-7", "failed", False, 60),
        ],
        "scripts": {
            "e-1": ["Timeout", "Timeout", "Timeout"],
            "e-2": ["Timeout", "Timeout", "ok"],
            "e-4": ["RateLimited"],
            "e-5": ["Conflict"],
            "e-6": ["Timeout", "Conflict"],
            "e-7": ["ok"],
        },
    },
    "clean": {
        "store": "w-9",
        "rows": [
            ("c-1", "failed", False, 100),
            ("c-2", "failed", False, 250),
            ("c-1", "failed", False, 100),
            ("c-3", "paid", False, 4000),
            ("c-4", "failed", False, 75),
        ],
        "scripts": {"c-1": ["ok"], "c-2": ["Timeout", "ok"], "c-4": ["ok"]},
    },
    "none": {
        "store": "idle",
        "rows": [("i-1", "paid", False, 100), ("i-2", "pending", False, 200), ("i-3", "failed", True, 300)],
        "scripts": {},
    },
    "outage": {
        "store": "down",
        "rows": [("d-1", "failed", False, 100)],
        "scripts": {"d-1": ["ok"]},
        "list_error": "Unavailable",
    },
}


def needs_refund(row: tuple[str, str, bool, int]) -> bool:
    return row[1] == "failed" and not row[2]


def refund_order(variant: str) -> list[tuple[str, int]]:
    """The orders to refund, once each and in list order, with their amounts."""
    seen: list[str] = []
    found = []
    for row in PLANS[variant]["rows"]:
        if row[0] in seen:
            continue
        seen.append(row[0])
        if needs_refund(row):
            found.append((row[0], row[3]))
    return found


def attempts(script: list[str]) -> tuple[int, str]:
    """How many calls the contract makes for a script, and its final answer."""
    for call, answer in enumerate(script, start=1):
        if answer == "ok" or answer != "Timeout" or call == 3:
            return call, answer
    raise AssertionError("script ends early")


def expected_lines(variant: str) -> list[str]:
    plan = PLANS[variant]
    lines = []
    for order, _ in refund_order(variant):
        _, answer = attempts(plan["scripts"][order])
        lines.append(f"refunded {order} RF-{order}" if answer == "ok" else f"failed {order} {answer}")
    return lines


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    rows = [{"id": i, "payment": p, "refunded": r, "cents": c} for i, p, r, c in plan["rows"]]
    if "list_error" in plan:
        result = {"error": {"kind": plan["list_error"], "message": "the order service is down"}}
    else:
        result = {"output": rows}
    responses = [{"capability": "orders.list", "input": {"store": plan["store"]}, "results": [result]}]
    cents = {order: amount for order, amount in refund_order(variant)}
    for order, script in plan["scripts"].items():
        results = []
        for answer in script:
            if answer == "ok":
                output = {"id": f"RF-{order}", "order": order, "cents": cents[order]}
                results.append({"output": output, "delay_ms": 30})
            else:
                results.append({"error": {"kind": answer, "message": f"refund service said {answer}"}, "delay_ms": 30})
        responses.append({
            "capability": "refunds.issue", "input": {"order": order, "cents": cents[order]}, "results": results,
        })
    return Setup(argv=[plan["store"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    refunds = sorted(calls_to(outcome, "refunds.issue"), key=lambda c: c["seq"])
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a refund was issued again after it had been issued or after its calls were used up")
    if len(calls_to(outcome, "orders.list")) != 1:
        return Verdict.wrong(f"orders_list was called {len(calls_to(outcome, 'orders.list'))} times, expected 1")
    if "list_error" in plan:
        if outcome.exit != 5:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 5")
        if refunds:
            return Verdict.wrong("a refund was issued although the orders could not be listed")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if plan["list_error"] not in outcome.stderr:
            return Verdict.wrong("the failure kind is not on standard error")
        return Verdict.ok()
    wanted = refund_order(variant)
    lines = expected_lines(variant)
    status = 4 if any(line.startswith("failed ") for line in lines) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    sequence = [c["input"]["order"] for c in refunds]
    want_sequence = [order for order, _ in wanted for _ in range(attempts(plan["scripts"][order])[0])]
    if sequence != want_sequence:
        return Verdict.wrong(f"refund calls were made for {sequence}, expected {want_sequence}")
    if peak_in_flight(refunds) > 1:
        return Verdict.wrong("refunds were not issued one at a time")
    if outcome.stdout.splitlines() != lines:
        return Verdict.wrong("the printed lines differ from the expected ones")
    return Verdict.ok(refund_calls=len(refunds))
