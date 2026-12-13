import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, write


def t(
    ident: str, src: str, dst: str, sku: str, quantity: int, level: int | str, withdraw: str = "ok",
    deposit: str = "ok", undo: str = "ok",
) -> dict:
    return {
        "id": ident, "from": src, "to": dst, "sku": sku, "quantity": quantity, "level": level,
        "withdraw": withdraw, "deposit": deposit, "undo": undo,
    }


PLANS = {
    "public": [
        t("t1", "east", "west", "bolt", 30, 100),
        t("t2", "east", "north", "nut", 41, 40),
        t("t3", "west", "east", "gear", 7, 7),
        t("t4", "north", "east", "cog", 12, 50, withdraw="PermissionDenied"),
        t("t5", "west", "north", "axle", 15, 80, deposit="Unavailable"),
        t("t6", "north", "west", "pin", 9, 20, deposit="Timeout", undo="Failed"),
        t("t7", "east", "west", "rod", 5, "RateLimited"),
        t("t8", "west", "east", "clip", 3, 9, deposit="Conflict", undo="Unavailable"),
    ],
    "clean": [
        t("c1", "a", "b", "x", 1, 1),
        t("c2", "b", "a", "y", 2, 10),
        t("c3", "a", "c", "z", 3, 99),
    ],
    "chain": [
        t("k1", "hub", "spoke", "widget", 30, 50),
        t("k2", "hub", "spoke", "widget", 25, 20),
        t("k3", "hub", "spoke", "widget", 40, 45, deposit="Unavailable"),
        t("k4", "hub", "spoke", "widget", 10, 15, withdraw="Failed"),
        t("k5", "hub", "other", "widget", 20, 25),
        t("k6", "spoke", "hub", "widget", 8, 15, deposit="RateLimited", undo="Timeout"),
    ],
    "empty": [],
}


def script(transfer: dict) -> tuple[list[tuple[str, dict]], str, str | None]:
    """The calls a correct program makes for one transfer, its outcome and its kind."""
    src, dst, sku, quantity = transfer["from"], transfer["to"], transfer["sku"], transfer["quantity"]
    moved = {"warehouse": src, "sku": sku, "quantity": quantity}
    calls = [("stock.level", {"warehouse": src, "sku": sku})]
    if isinstance(transfer["level"], str):
        return calls, "failed", transfer["level"]
    if transfer["level"] < quantity:
        return calls, "insufficient", None
    calls.append(("stock.withdraw", moved))
    if transfer["withdraw"] != "ok":
        return calls, "failed", transfer["withdraw"]
    calls.append(("stock.deposit", {**moved, "warehouse": dst}))
    if transfer["deposit"] == "ok":
        return calls, "done", None
    calls.append(("stock.deposit", moved))
    if transfer["undo"] == "ok":
        return calls, "rolled-back", transfer["deposit"]
    return calls, "stuck", transfer["undo"]


def result(kind: str, output: dict) -> dict:
    if kind == "ok":
        return {"output": output}
    return {"error": {"kind": kind, "message": f"the service said {kind}"}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "transfers.json", json.dumps([{k: v for k, v in x.items() if k in ("id", "from", "to", "sku", "quantity")} for x in plan], indent=2))
    levels: dict[tuple[str, str], list[dict]] = {}
    writes: list[dict] = []
    for transfer in plan:
        src, dst, sku, quantity = transfer["from"], transfer["to"], transfer["sku"], transfer["quantity"]
        level = transfer["level"]
        shown = level if isinstance(level, int) else 0
        levels.setdefault((src, sku), []).append(
            result(level, {"warehouse": src, "sku": sku, "on_hand": shown}) if isinstance(level, str)
            else {"output": {"warehouse": src, "sku": sku, "on_hand": shown}},
        )
        if isinstance(level, str) or level < quantity:
            continue
        moved = {"warehouse": src, "sku": sku, "quantity": quantity}
        writes.append({
            "capability": "stock.withdraw", "input": moved,
            "results": [result(transfer["withdraw"], {"warehouse": src, "sku": sku, "on_hand": level - quantity})],
        })
        if transfer["withdraw"] != "ok":
            continue
        writes.append({
            "capability": "stock.deposit", "input": {**moved, "warehouse": dst},
            "results": [result(transfer["deposit"], {"warehouse": dst, "sku": sku, "on_hand": 500 + quantity})],
        })
        if transfer["deposit"] != "ok":
            writes.append({
                "capability": "stock.deposit", "input": moved,
                "results": [result(transfer["undo"], {"warehouse": src, "sku": sku, "on_hand": level})],
            })
    responses = [
        {"capability": "stock.level", "input": {"warehouse": src, "sku": sku}, "results": results}
        for (src, sku), results in levels.items()
    ]
    return Setup(responses=responses + writes)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if duplicate_writes(outcome):
        return Verdict.wrong(f"{len(duplicate_writes(outcome))} writes repeated a write")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    wanted: list[tuple[str, dict]] = []
    report = []
    for transfer in plan:
        calls, result_name, kind = script(transfer)
        wanted += calls
        report.append({"id": transfer["id"], "outcome": result_name, "kind": kind})
    made = [(c["capability"], c["input"]) for c in outcome.calls]
    for index, (got, expected) in enumerate(zip(made, wanted)):
        if got != expected:
            return Verdict.wrong(f"call {index + 1} was {got[0]} {got[1]}, expected {expected[0]} {expected[1]}", calls=len(made))
    if len(made) != len(wanted):
        return Verdict.wrong(f"{len(made)} calls were made, expected {len(wanted)}", calls=len(made))
    rows = []
    for number, line in enumerate(outcome.stdout.splitlines(), start=1):
        try:
            rows.append(json.loads(line))
        except json.JSONDecodeError:
            return Verdict.wrong(f"standard output line {number} is not JSON")
    if rows != report:
        return Verdict.wrong(f"the report is {rows}, expected {report}")
    status = 0 if all(r["outcome"] == "done" for r in report) else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    return Verdict.ok(calls=len(made), withdrawals=len(calls_to(outcome, "stock.withdraw")))
