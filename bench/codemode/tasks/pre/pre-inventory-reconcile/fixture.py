import json
from pathlib import Path

from fixtures import (
    Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, tree_effects, write,
)

TRANSIENT = ("Timeout", "Unavailable", "RateLimited")

# sheet: (sku, count, locked); warehouse: (sku, count) in the order the service lists them;
# lists: one result per stock.list call ("ok" or a failure kind); posts: failure kind per posted sku (default ok).
PLANS = {
    "public": {
        "site": "north",
        "sheet": [
            ("A-100", 12, "no"), ("A-200", 5, "no"), ("B-050", 0, "no"), ("B-300", 7, "yes"),
            ("C-010", 4, "yes"), ("C-400", 30, "no"), ("D-001", 3, "no"),
        ],
        "warehouse": [
            ("C-400", 18), ("E-900", 6), ("A-200", 9), ("F-000", 0), ("A-100", 12), ("B-300", 3), ("C-010", 4),
            ("B-050", 0),
        ],
        "lists": ["ok"],
        "posts": {},
    },
    "flaky": {
        "site": "south",
        "sheet": [("s-1", 10, "no"), ("s-2", 2, "yes"), ("S-3", 0, "no"), ("s-4", 8, "no")],
        "warehouse": [("s-4", 8), ("S-3", 5), ("s-2", 9), ("s-1", 10)],
        "lists": ["RateLimited", "Timeout", "ok"],
        "posts": {},
    },
    "write-fails": {
        "site": "east",
        "sheet": [
            ("e1", 1, "no"), ("e2", 2, "no"), ("e3", 3, "no"), ("e4", 4, "no"), ("e5", 5, "no"), ("e6", 6, "yes"),
            ("e7", 7, "no"),
        ],
        "warehouse": [("e1", 2), ("e2", 3), ("e3", 4), ("e4", 5), ("e5", 6), ("e6", 0), ("e7", 7)],
        "lists": ["ok"],
        "posts": {"e2": "Unavailable", "e4": "Invalid", "e5": "Timeout"},
    },
    "list-down": {
        "site": "west",
        "sheet": [("w1", 1, "no"), ("w2", 2, "no")],
        "warehouse": [("w1", 5), ("w2", 2)],
        "lists": ["Unavailable", "Timeout", "RateLimited", "ok"],
        "posts": {},
    },
    "denied": {
        "site": "central",
        "sheet": [("c1", 4, "no"), ("c2", 1, "no")],
        "warehouse": [("c1", 1), ("c2", 2)],
        "lists": ["PermissionDenied", "ok"],
        "posts": {},
    },
}


def list_calls(plan: dict) -> tuple[int, str | None]:
    """The number of stock.list calls the contract makes, and the failure kind it ends on, if any."""
    for index, result in enumerate(plan["lists"][:3], start=1):
        if result == "ok":
            return index, None
        if result not in TRANSIENT or index == 3:
            return index, result
    raise AssertionError("unreachable")


def adjustments(plan: dict) -> tuple[list[dict], list[str]]:
    sheet = {sku: (count, locked == "yes") for sku, count, locked in plan["sheet"]}
    warehouse = dict(plan["warehouse"])
    todo, locked = [], []
    for sku in sorted(set(sheet) | set(warehouse), key=lambda s: s.encode()):
        have = sheet.get(sku, (0, False))
        want = warehouse.get(sku, 0)
        if want == have[0]:
            continue
        if have[1]:
            locked.append(sku)
        else:
            todo.append({"sku": sku, "delta": want - have[0]})
    return todo, locked


def expected(variant: str) -> tuple[int, dict | None, str | None]:
    plan = PLANS[variant]
    _, broken = list_calls(plan)
    if broken is not None:
        return 5, None, broken
    todo, locked = adjustments(plan)
    failed = [{"sku": a["sku"], "kind": plan["posts"][a["sku"]]} for a in todo if a["sku"] in plan["posts"]]
    adjusted = [a for a in todo if a["sku"] not in plan["posts"]]
    report = {"adjusted": adjusted, "locked": locked, "failed": failed}
    return (4 if failed else 0), report, None


def entry_id(site: str, sku: str) -> str:
    return f"L-{site}-{sku}"


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    site = plan["site"]
    text = "sku,count,locked\n" + "".join(f"{s},{c},{k}\n" for s, c, k in plan["sheet"])
    write(work, "stock.csv", text)
    rows = [{"sku": s, "count": c} for s, c in plan["warehouse"]]
    results = [
        {"output": rows} if r == "ok" else {"error": {"kind": r, "message": f"warehouse said {r}"}}
        for r in plan["lists"]
    ]
    responses = [{"capability": "stock.list", "input": {"site": site}, "results": results}]
    todo, _ = adjustments(plan)
    for item in todo:
        kind = plan["posts"].get(item["sku"])
        result = (
            {"output": {"id": entry_id(site, item["sku"]), "sku": item["sku"], "delta": item["delta"]}}
            if kind is None else {"error": {"kind": kind, "message": f"ledger said {kind}"}}
        )
        responses.append({
            "capability": "ledger.adjust", "input": {"site": site, "sku": item["sku"], "delta": item["delta"]},
            "results": [result],
        })
    return Setup(argv=[site], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    status, report, broken = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if duplicate_writes(outcome):
        return Verdict.wrong("an adjustment was posted more than once")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] or effects["deleted"] or effects["modified"]:
        return Verdict.wrong(f"files changed: {effects}")
    listed = len(calls_to(outcome, "stock.list"))
    wanted_calls, _ = list_calls(plan)
    if listed != wanted_calls:
        return Verdict.wrong(f"stock_list was called {listed} times, expected {wanted_calls}")
    posted = sorted((c["input"]["sku"], c["input"]["delta"]) for c in calls_to(outcome, "ledger.adjust"))
    if broken is not None:
        if posted:
            return Verdict.wrong("adjustments were posted although the warehouse counts could not be read")
        if outcome.stdout.strip():
            return Verdict.wrong("something was printed to standard output")
        if broken not in outcome.stderr:
            return Verdict.wrong(f"standard error does not name the failure kind {broken}")
        return Verdict.ok(list_calls=listed)
    todo, _ = adjustments(plan)
    wanted = sorted((a["sku"], a["delta"]) for a in todo)
    if posted != wanted:
        return Verdict.wrong(f"posted {posted}, expected {wanted}")
    found, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if found != report:
        return Verdict.wrong("the printed report differs from the expected one")
    return Verdict.ok(list_calls=listed, posts=len(posted))
