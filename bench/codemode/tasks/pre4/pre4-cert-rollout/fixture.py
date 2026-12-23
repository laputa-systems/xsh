import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json

# health value: True (healthy), False (unhealthy), or a failure kind string.
PLANS = {
    "public": {
        "rollout": "web",
        "cert": "cert-2",
        "groups": [("g1", ["h2", "h1"]), ("g2", ["h0"]), ("g3", [])],
        "install_failures": {},
        "health": {"h2": True, "h1": True, "h0": True},
        "groups_error": None,
    },
    "unhealthy": {
        "rollout": "edge",
        "cert": "cert-3",
        "groups": [("g1", ["a2", "a1"]), ("g2", ["b1"])],
        "install_failures": {},
        "health": {"a2": True, "a1": False, "b1": True},
        "groups_error": None,
    },
    "install-fail": {
        "rollout": "batch",
        "cert": "cert-4",
        "groups": [("g1", ["x1", "x2", "x3"]), ("g2", ["y1"])],
        "install_failures": {"x2": "PermissionDenied"},
        "health": {"x1": True, "x2": True, "x3": True, "y1": True},
        "groups_error": None,
    },
    "health-error": {
        "rollout": "canary",
        "cert": "cert-5",
        "groups": [("g1", ["k1", "k2"]), ("g2", ["m1"])],
        "install_failures": {},
        "health": {"k1": "Timeout", "k2": True, "m1": True},
        "groups_error": None,
    },
    "groups-fail": {
        "rollout": "broken",
        "cert": "cert-6",
        "groups": [("g1", ["z1"])],
        "install_failures": {},
        "health": {"z1": True},
        "groups_error": "Unavailable",
    },
    "usage": {
        "rollout": "web",
        "cert": "cert-2",
        "groups": [("g1", ["h1"])],
        "install_failures": {},
        "health": {"h1": True},
        "groups_error": None,
        "argv": ["web", "cert-2", "extra"],
    },
}


def failure(kind: str) -> dict:
    return {"error": {"kind": kind, "message": f"the service answered {kind}", "performed": False}}


def expected(plan: dict) -> tuple[list[tuple[str, dict]], dict, int]:
    rollout = plan["rollout"]
    cert = plan["cert"]
    if "argv" in plan:
        return [], {}, 2
    calls: list[tuple[str, dict]] = [("groups.list", {"rollout": rollout})]
    if plan["groups_error"]:
        stopped = {"group": None, "host": None, "stage": "groups", "kind": plan["groups_error"]}
        return calls, {"installed": [], "healthy": [], "stopped": stopped}, 5
    installed: list[str] = []
    healthy: list[str] = []
    for group_name, hosts in plan["groups"]:
        for host in hosts:
            calls.append(("cert.install", {"host": host, "cert": cert}))
            kind = plan["install_failures"].get(host)
            if kind is not None:
                stopped = {"group": group_name, "host": host, "stage": "install", "kind": kind}
                return calls, {"installed": installed, "healthy": healthy, "stopped": stopped}, 5
            installed.append(host)
        for host in hosts:
            calls.append(("health.check", {"host": host}))
            value = plan["health"][host]
            if isinstance(value, str):
                stopped = {"group": group_name, "host": host, "stage": "health", "kind": value}
                return calls, {"installed": installed, "healthy": healthy, "stopped": stopped}, 5
            if value is False:
                stopped = {"group": group_name, "host": host, "stage": "health", "kind": None}
                return calls, {"installed": installed, "healthy": healthy, "stopped": stopped}, 4
            healthy.append(host)
    return calls, {"installed": installed, "healthy": healthy, "stopped": None}, 0


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    rollout = plan["rollout"]
    cert = plan["cert"]
    responses: list[dict] = []
    if plan["groups_error"]:
        groups_result = failure(plan["groups_error"])
    else:
        groups_output = [{"name": name, "hosts": list(hosts)} for name, hosts in plan["groups"]]
        groups_result = {"output": groups_output}
    responses.append({"capability": "groups.list", "input": {"rollout": rollout}, "results": [groups_result]})
    for group_name, hosts in plan["groups"]:
        for host in hosts:
            kind = plan["install_failures"].get(host)
            install_result = failure(kind) if kind else {"output": {"host": host, "cert": cert}}
            responses.append({
                "capability": "cert.install",
                "input": {"host": host, "cert": cert},
                "results": [install_result],
            })
        for host in hosts:
            value = plan["health"].get(host, True)
            if isinstance(value, str):
                health_result = failure(value)
            else:
                health_result = {"output": {"host": host, "healthy": value}}
            responses.append({
                "capability": "health.check",
                "input": {"host": host},
                "results": [health_result],
            })
    return Setup(argv=list(plan.get("argv", [rollout, cert])), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    calls, wanted, status = expected(plan)
    if "argv" in plan:
        if outcome.exit != status:
            return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
        if outcome.calls:
            return Verdict.wrong(f"a usage error made {len(outcome.calls)} service calls")
        if outcome.after != outcome.before:
            return Verdict.wrong("files in /work changed after a usage error")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        return Verdict.ok(calls=0)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a certificate was installed twice")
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
    if printed != wanted:
        return Verdict.wrong(f"printed {json.dumps(printed)[:200]}, expected {json.dumps(wanted)[:200]}")
    if outcome.stderr != "":
        return Verdict.wrong("the program wrote to standard error")
    return Verdict.ok(calls=len(found))
