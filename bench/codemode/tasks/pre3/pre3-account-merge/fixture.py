import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json

# (id, email, created)
PLANS = {
    "public": {
        "workspace": "acme",
        "accounts": [
            ("b-2", "SAM@corp.io", "2024-01-01T08:00:00Z"),
            ("a-101", " Pat@Example.com", "2023-11-15T09:30:00Z"),
            ("c-1", "lee@x.org", "2022-03-03T00:00:00Z"),
            ("a-300", "pat@example.com ", "2024-02-01T12:00:00Z"),
            ("b-1", "sam@corp.io", "2022-01-01T00:00:00Z"),
            ("a-250", "PAT@EXAMPLE.COM", "2023-05-01T10:00:00Z"),
            ("d-9", "lee@x.com", "2021-01-01T00:00:00Z"),
        ],
        "items": {"a-101": ["i-1", "i-2"], "a-300": [], "b-2": ["i-9"]},
        "failures": {},
    },
    "rerun": {
        "workspace": "globex",
        "accounts": [
            ("k-2", "kim@z.net", "2023-09-09T09:09:09Z"),
            ("k-1", "Kim@z.net", "2020-01-01T00:00:00Z"),
            ("p-7", "pat@globex.com", "2024-05-05T05:05:05Z"),
            ("p-3", "pat@globex.com", "2022-02-02T02:02:02Z"),
            ("p-5", " PAT@globex.com ", "2023-03-03T03:03:03Z"),
            ("q-1", "quinn@globex.com", "2021-12-31T23:59:59Z"),
        ],
        "items": {"k-2": [], "p-5": [], "p-7": ["x-4"]},
        "failures": {},
    },
    "stop-move": {
        "workspace": "initech",
        "accounts": [
            ("m-4", "mia@initech.io", "2024-03-03T00:00:00Z"),
            ("m-2", "mia@initech.io", "2023-03-03T00:00:00Z"),
            ("m-9", "MIA@initech.io", "2022-03-03T00:00:00Z"),
            ("z-1", "zed@initech.io", "2021-01-01T00:00:00Z"),
            ("z-2", "zed@initech.io", "2022-01-01T00:00:00Z"),
        ],
        "items": {"m-2": ["t-1"], "m-4": ["t-2", "t-3", "t-4"], "z-2": ["t-8"]},
        "failures": {("items.move", "t-3"): "Unavailable"},
    },
    "stop-delete": {
        "workspace": "umbrella",
        "accounts": [
            ("u-1", "ann@umbrella.org", "2020-06-06T06:06:06Z"),
            ("u-2", "ANN@umbrella.org", "2021-06-06T06:06:06Z"),
            ("v-1", "ben@umbrella.org", "2019-01-01T00:00:00Z"),
            ("v-2", "ben@umbrella.org", "2019-01-02T00:00:00Z"),
        ],
        "items": {"u-2": ["w-1", "w-2"], "v-2": ["w-5"]},
        "failures": {("accounts.delete", "u-2"): "PermissionDenied"},
    },
    "none": {
        "workspace": "solo",
        "accounts": [
            ("s-1", "a@x.com", "2020-01-01T00:00:00Z"),
            ("s-2", "a@x.org", "2020-01-02T00:00:00Z"),
            ("s-3", "b.a@x.com", "2020-01-03T00:00:00Z"),
            ("s-4", "ba@x.com", "2020-01-04T00:00:00Z"),
        ],
        "items": {},
        "failures": {},
    },
}


def walk(variant: str) -> tuple[list[tuple[str, dict]], list[dict], dict | None]:
    """Returns the calls the rules make, the merges they complete and the stop, if any."""
    plan = PLANS[variant]
    groups: dict[str, list[tuple]] = {}
    for account in plan["accounts"]:
        groups.setdefault(account[1].strip(" ").lower(), []).append(account)
    calls: list[tuple[str, dict]] = [("accounts.list", {"workspace": plan["workspace"]})]
    merged: list[dict] = []
    for key in sorted(groups, key=lambda k: k.encode()):
        group = sorted(groups[key], key=lambda a: a[2])
        for duplicate in group[1:]:
            account = duplicate[0]
            moved = 0
            calls.append(("items.list", {"account": account}))
            for item in plan["items"].get(account, []):
                calls.append(("items.move", {"item": item, "to": group[0][0]}))
                if ("items.move", item) in plan["failures"]:
                    return calls, merged, {"account": account, "kind": plan["failures"][("items.move", item)]}
                moved += 1
            calls.append(("accounts.delete", {"id": account}))
            if ("accounts.delete", account) in plan["failures"]:
                return calls, merged, {"account": account, "kind": plan["failures"][("accounts.delete", account)]}
            merged.append({"keep": group[0][0], "removed": account, "moved": moved})
    return calls, merged, None


def failure(kind: str) -> dict:
    return {"error": {"kind": kind, "message": f"the service answered {kind}", "performed": False}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    calls, _, _ = walk(variant)
    rows = [{"id": i, "email": e, "created": c} for i, e, c in plan["accounts"]]
    responses = [{"capability": "accounts.list", "input": {"workspace": plan["workspace"]}, "results": [{"output": rows}]}]
    for capability, given in calls[1:]:
        if capability == "items.list":
            items = [{"id": i, "name": f"item {i}"} for i in plan["items"].get(given["account"], [])]
            responses.append({"capability": capability, "input": given, "results": [{"output": items}]})
        elif capability == "items.move":
            kind = plan["failures"].get(("items.move", given["item"]))
            result = failure(kind) if kind else {"output": {"id": given["item"], "name": f"item {given['item']}"}}
            responses.append({"capability": capability, "input": given, "results": [result]})
        else:
            kind = plan["failures"].get(("accounts.delete", given["id"]))
            result = failure(kind) if kind else {"output": {"id": given["id"]}}
            responses.append({"capability": capability, "input": given, "results": [result]})
    return Setup(argv=[plan["workspace"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, merged, stopped = walk(variant)
    status = 0 if stopped is None else 5
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a move or a deletion was made twice")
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
    wanted = {"merged": merged, "stopped": stopped}
    if printed != wanted:
        return Verdict.wrong(f"printed {json.dumps(printed)[:160]}, expected {json.dumps(wanted)[:160]}")
    return Verdict.ok(calls=len(found), moves=len(calls_to(outcome, "items.move")))
