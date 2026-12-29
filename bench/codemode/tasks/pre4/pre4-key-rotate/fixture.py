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
        "group": "prod",
        "accounts": [("web", "k-web-1"), ("api", "k-api-1"), ("db", "k-db-1")],
        "keys": {
            "api": ("k-api-2", "s-api-2"),
            "db": ("k-db-2", "s-db-2"),
            "web": ("k-web-2", "s-web-2"),
        },
        "failures": {},
    },
    "create-fail": {
        "group": "stage",
        "accounts": [("mail", "k-mail-1"), ("auth", "k-auth-1")],
        "keys": {
            "auth": ("k-auth-2", "s-auth-2"),
            "mail": ("k-mail-2", "s-mail-2"),
        },
        "failures": {("create", "auth"): "Unavailable"},
    },
    "store-fail": {
        "group": "storing",
        "accounts": [("cache", "k-cache-1"), ("billing", "k-billing-1")],
        "keys": {
            "billing": ("k-billing-2", "s-billing-2"),
            "cache": ("k-cache-2", "s-cache-2"),
        },
        "failures": {("store", "billing"): "Conflict"},
    },
    "verify-fail": {
        "group": "verify",
        "accounts": [("search", "k-search-1"), ("edge", "k-edge-1")],
        "keys": {
            "edge": ("k-edge-2", "s-edge-2"),
            "search": ("k-search-2", "s-search-2"),
        },
        "failures": {("verify", "edge"): "Invalid"},
    },
    "revoke-fail": {
        "group": "revoke",
        "accounts": [("media", "k-media-1"), ("auth", "k-auth-1")],
        "keys": {
            "auth": ("k-auth-2", "s-auth-2"),
            "media": ("k-media-2", "s-media-2"),
        },
        "failures": {("revoke", "auth"): "PermissionDenied"},
    },
    "empty": {
        "group": "empty",
        "accounts": [],
        "keys": {},
        "failures": {},
    },
}


def expected(variant: str) -> tuple[list[tuple[str, dict]], dict, int]:
    plan = PLANS[variant]
    calls: list[tuple[str, dict]] = [("accounts.list", {"group": plan["group"]})]
    results: list[dict] = []
    for name, current in sorted(plan["accounts"], key=lambda item: item[0].encode()):
        new_id, secret = plan["keys"][name]
        calls.append(("keys.create", {"account": name}))
        kind = plan["failures"].get(("create", name))
        if kind is not None:
            results.append({"account": name, "outcome": "failed", "stage": "create", "kind": kind})
            continue
        calls.append(("keys.store", {"account": name, "key": new_id, "secret": secret}))
        kind = plan["failures"].get(("store", name))
        if kind is not None:
            results.append({"account": name, "outcome": "failed", "stage": "store", "kind": kind})
            continue
        calls.append(("keys.verify", {"account": name, "key": new_id}))
        kind = plan["failures"].get(("verify", name))
        if kind is not None:
            results.append({"account": name, "outcome": "failed", "stage": "verify", "kind": kind})
            continue
        calls.append(("keys.revoke", {"account": name, "key": current}))
        kind = plan["failures"].get(("revoke", name))
        if kind is not None:
            results.append({"account": name, "outcome": "failed", "stage": "revoke", "kind": kind})
        else:
            results.append({"account": name, "outcome": "rotated", "stage": None, "kind": None})
    failed = any(row["outcome"] == "failed" for row in results)
    return calls, {"results": results}, 5 if failed else 0


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    responses = [{
        "capability": "accounts.list",
        "input": {"group": plan["group"]},
        "results": [{"output": [{"name": name, "current": current} for name, current in plan["accounts"]]}],
    }]
    for name, current in plan["accounts"]:
        new_id, secret = plan["keys"][name]

        def add(capability: str, given: dict, output: dict, stage: str) -> None:
            kind = plan["failures"].get((stage, name))
            if stage == "verify" and kind is None and ("store", name) in plan["failures"]:
                kind = "Invalid"
            if kind is None:
                result = {"output": output}
            else:
                result = {"error": {"kind": kind, "message": f"{name}: {kind}", "performed": False}}
            responses.append({"capability": capability, "input": given, "results": [result]})

        add("keys.create", {"account": name}, {"id": new_id, "secret": secret}, "create")
        add("keys.store", {"account": name, "key": new_id, "secret": secret}, {"key": new_id}, "store")
        add("keys.verify", {"account": name, "key": new_id}, {"key": new_id}, "verify")
        add("keys.revoke", {"account": name, "key": current}, {"key": current}, "revoke")
    return Setup(argv=[plan["group"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, wanted, status = expected(variant)
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a write call was repeated")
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
    if outcome.stderr != "":
        return Verdict.wrong("the program wrote to standard error")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != wanted:
        return Verdict.wrong("the printed report differs from the expected report")
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed")
    return Verdict.ok(accounts=len(wanted["results"]))
