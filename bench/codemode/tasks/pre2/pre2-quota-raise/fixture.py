import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, write


def r(team: str, resource: str, limit: int) -> dict:
    return {"team": team, "resource": resource, "limit": limit}


# Each scenario holds the requests as listed in the file, and the service's state for each
# distinct team and resource: (current limit, used) or the failure kind of the read, and the
# outcome of a write ("ok" or a failure kind).
PLANS = {
    "public": {
        "requests": [
            r("alpha", "cpu", 200),
            r("alpha", "disk", 50),
            r("beta", "cpu", 100),
            r("beta", "mem", 64),
            r("gamma", "cpu", 90),
            r("delta", "cpu", 300),
            r("alpha", "mem", 500),
            r("eps", "cpu", 70),
        ],
        "state": {
            ("alpha", "cpu"): ((100, 40), "ok"),
            ("alpha", "disk"): ((80, 10), "ok"),
            ("beta", "cpu"): ((100, 99), "ok"),
            ("beta", "mem"): ((32, 64), "ok"),
            ("gamma", "cpu"): ("Unavailable", "ok"),
            ("delta", "cpu"): ((100, 100), "Conflict"),
            ("alpha", "mem"): ((128, 127), "ok"),
            ("eps", "cpu"): ((60, 69), "ok"),
        },
    },
    "dupes": {
        "requests": [
            r("ops", "cpu", 120),
            r("web", "cpu", 40),
            r("ops", "cpu", 300),
            r("ops", "mem", 10),
            r("web", "cpu", 90),
            r("ops", "cpu", 200),
            r("ops", "mem", 20),
            r("web", "disk", 55),
            r("web", "disk", 55),
        ],
        "state": {
            ("ops", "cpu"): ((100, 250), "ok"),
            ("web", "cpu"): ((80, 10), "ok"),
            ("ops", "mem"): ((30, 5), "ok"),
            ("web", "disk"): ((50, 54), "RateLimited"),
        },
    },
    "policy": {
        "requests": [r("t1", "gpu", 4), r("t2", "gpu", 8), r("t3", "gpu", 9)],
        "state": {
            ("t1", "gpu"): ((8, 1), "ok"),
            ("t2", "gpu"): ((8, 2), "ok"),
            ("t3", "gpu"): ((4, 9), "ok"),
        },
    },
    "empty": {"requests": [], "state": {}},
}

TRANSIENT_NOTE = "the service said "


def merged(requests: list[dict]) -> list[dict]:
    found: dict[tuple[str, str], dict] = {}
    for request in requests:
        key = (request["team"], request["resource"])
        if key not in found:
            found[key] = dict(request)
        else:
            found[key]["limit"] = max(found[key]["limit"], request["limit"])
    return list(found.values())


def script(plan: dict) -> tuple[list[tuple[str, dict]], dict]:
    calls: list[tuple[str, dict]] = []
    applied: list[dict] = []
    rejected: list[dict] = []
    for request in merged(plan["requests"]):
        key = (request["team"], request["resource"])
        base = {"team": request["team"], "resource": request["resource"]}
        calls.append(("quota.get", base))
        current, write_result = plan["state"][key]
        if isinstance(current, str):
            rejected.append({**base, "reason": "unreadable"})
            continue
        limit, used = current
        if request["limit"] <= limit:
            rejected.append({**base, "reason": "not-higher"})
        elif used >= request["limit"]:
            rejected.append({**base, "reason": "in-use"})
        else:
            calls.append(("quota.set", {**base, "limit": request["limit"]}))
            if write_result == "ok":
                applied.append({**base, "limit": request["limit"]})
            else:
                rejected.append({**base, "reason": "write-failed"})
    return calls, {"applied": applied, "rejected": rejected}


def outcome_of(kind: str, output: dict) -> dict:
    if kind == "ok":
        return {"output": output}
    return {"error": {"kind": kind, "message": f"{TRANSIENT_NOTE}{kind}"}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "requests.json", json.dumps(plan["requests"], indent=2))
    responses = []
    for request in merged(plan["requests"]):
        key = (request["team"], request["resource"])
        base = {"team": key[0], "resource": key[1]}
        current, write_result = plan["state"][key]
        if isinstance(current, str):
            read = outcome_of(current, {})
        else:
            read = {"output": {**base, "limit": current[0], "used": current[1]}}
        responses.append({"capability": "quota.get", "input": base, "results": [read]})
        responses.append({
            "capability": "quota.set", "input": {**base, "limit": request["limit"]},
            "results": [outcome_of(write_result, {**base, "limit": request["limit"], "used": 0})],
        })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if duplicate_writes(outcome):
        return Verdict.wrong(f"{len(duplicate_writes(outcome))} writes were repeated")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    wanted, report = script(plan)
    made = [(c["capability"], c["input"]) for c in outcome.calls]
    for index, (got, expected) in enumerate(zip(made, wanted)):
        if got != expected:
            return Verdict.wrong(f"call {index + 1} was {got[0]} {got[1]}, expected {expected[0]} {expected[1]}", calls=len(made))
    if len(made) != len(wanted):
        return Verdict.wrong(f"{len(made)} calls were made, expected {len(wanted)}", calls=len(made))
    try:
        found = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"standard output is not one JSON document: {error.msg}")
    if found != report:
        return Verdict.wrong(f"the report is {found}, expected {report}")
    status = 4 if any(x["reason"] in ("unreadable", "write-failed") for x in report["rejected"]) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    return Verdict.ok(writes=len(calls_to(outcome, "quota.set")))
