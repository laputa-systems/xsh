import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json

# checks: (name, status, conclusion); approvals: (user, state); deployments: list of ids.
# checks_error / approvals_error / deployments_error name a failing read, or None.
# create_error, when present, names a failing create.
PLANS = {
    "public": {
        "commit": "c-200",
        "checks": [
            ("build", "completed", "success"),
            ("docs", "completed", "skipped"),
        ],
        "approvals": [("alice", "approved"), ("bob", "approved"), ("carol", "pending")],
        "deployments": [],
        "created": "dep-1",
        "checks_error": None,
        "approvals_error": None,
        "deployments_error": None,
    },
    "existing": {
        "commit": "c-201",
        "checks": [("build", "completed", "success"), ("test", "completed", "success")],
        "approvals": [("alice", "approved"), ("bob", "approved")],
        "deployments": ["dep-7", "dep-8"],
        "created": "dep-new",
        "checks_error": None,
        "approvals_error": None,
        "deployments_error": None,
    },
    "reasons": {
        "commit": "c-202",
        "checks": [
            ("unit", "pending", None),
            ("lint", "completed", "failure"),
            ("types", "completed", "neutral"),
            ("docs", "completed", "skipped"),
        ],
        "approvals": [("alice", "approved"), ("bob", "changes_requested"), ("carol", "pending")],
        "deployments": [],
        "created": "dep-2",
        "checks_error": None,
        "approvals_error": None,
        "deployments_error": None,
    },
    "empty": {
        "commit": "c-203",
        "checks": [],
        "approvals": [],
        "deployments": [],
        "created": "dep-3",
        "checks_error": None,
        "approvals_error": None,
        "deployments_error": None,
    },
    "failure": {
        "commit": "c-204",
        "checks": [("build", "completed", "success")],
        "approvals": [],
        "deployments": [],
        "created": "dep-4",
        "checks_error": None,
        "approvals_error": "Unavailable",
        "deployments_error": None,
    },
    "checks-error": {
        "commit": "c-205",
        "checks": [],
        "approvals": [("alice", "approved"), ("bob", "approved")],
        "deployments": [],
        "created": "dep-5",
        "checks_error": "Timeout",
        "approvals_error": None,
        "deployments_error": None,
    },
    "deployments-error": {
        "commit": "c-206",
        "checks": [("build", "completed", "success")],
        "approvals": [("alice", "approved"), ("bob", "approved")],
        "deployments": [],
        "created": "dep-6",
        "checks_error": None,
        "approvals_error": None,
        "deployments_error": "Conflict",
    },
    "create-error": {
        "commit": "c-207",
        "checks": [("build", "completed", "success")],
        "approvals": [("alice", "approved"), ("bob", "approved")],
        "deployments": [],
        "created": "dep-7",
        "checks_error": None,
        "approvals_error": None,
        "deployments_error": None,
        "create_error": "Unavailable",
    },
    "usage": {
        "commit": "c-200",
        "checks": [("build", "completed", "success")],
        "approvals": [("alice", "approved"), ("bob", "approved")],
        "deployments": [],
        "created": "dep-1",
        "checks_error": None,
        "approvals_error": None,
        "deployments_error": None,
        "argv": ["c-200", "extra"],
    },
}


def failure(kind: str) -> dict:
    return {"error": {"kind": kind, "message": f"the service answered {kind}", "performed": False}}


def reasons_for(plan: dict) -> list[str]:
    reasons: list[str] = []
    checks = plan["checks"]
    if not checks:
        reasons.append("no-checks")
    else:
        if any(status != "completed" for _, status, _ in checks):
            reasons.append("checks-pending")
        if any(status == "completed" and conclusion not in ("success", "skipped") for _, status, conclusion in checks):
            reasons.append("checks-failed")
    approvals = plan["approvals"]
    if any(state == "changes_requested" for _, state in approvals):
        reasons.append("blocked-review")
    if sum(1 for _, state in approvals if state == "approved") < 2:
        reasons.append("not-enough-approvals")
    return reasons


def expected(plan: dict) -> tuple[list[tuple[str, dict]], dict, int]:
    commit = plan["commit"]
    if "argv" in plan:
        return [], {}, 2
    calls: list[tuple[str, dict]] = [
        ("checks.list", {"commit": commit}),
    ]
    if plan["checks_error"]:
        result = {"allowed": False, "reasons": [], "deployment": None, "error": plan["checks_error"]}
        return calls, result, 5
    calls.append(("approvals.list", {"commit": commit}))
    if plan["approvals_error"]:
        result = {
            "allowed": False,
            "reasons": [],
            "deployment": None,
            "error": plan["approvals_error"],
        }
        return calls, result, 5
    reasons = reasons_for(plan)
    if reasons:
        result = {"allowed": False, "reasons": reasons, "deployment": None, "error": None}
        return calls, result, 4
    calls.append(("deployments.list", {"commit": commit}))
    if plan["deployments_error"]:
        result = {"allowed": False, "reasons": [], "deployment": None, "error": plan["deployments_error"]}
        return calls, result, 5
    if plan["deployments"]:
        deployment = plan["deployments"][0]
    else:
        calls.append(("deployments.create", {"commit": commit}))
        if "create_error" in plan:
            result = {"allowed": False, "reasons": [], "deployment": None, "error": plan["create_error"]}
            return calls, result, 5
        deployment = plan["created"]
    result = {"allowed": True, "reasons": [], "deployment": deployment, "error": None}
    return calls, result, 0


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    commit = plan["commit"]
    checks = [
        {"name": name, "status": status, "conclusion": conclusion}
        for name, status, conclusion in plan["checks"]
    ]
    approvals = [{"user": user, "state": state} for user, state in plan["approvals"]]
    if plan["checks_error"]:
        checks_result = failure(plan["checks_error"])
    else:
        checks_result = {"output": checks}
    responses = [
        {"capability": "checks.list", "input": {"commit": commit}, "results": [checks_result]},
    ]
    if plan["approvals_error"]:
        responses.append({
            "capability": "approvals.list",
            "input": {"commit": commit},
            "results": [failure(plan["approvals_error"])],
        })
    else:
        responses.append({
            "capability": "approvals.list",
            "input": {"commit": commit},
            "results": [{"output": approvals}],
        })
        if plan["deployments_error"]:
            deployments_result = failure(plan["deployments_error"])
        else:
            deployments_result = {"output": [{"id": value} for value in plan["deployments"]]}
        responses.append({
            "capability": "deployments.list",
            "input": {"commit": commit},
            "results": [deployments_result],
        })
        if "create_error" in plan:
            create_result = failure(plan["create_error"])
        else:
            create_result = {"output": {"id": plan["created"]}}
        responses.append({
            "capability": "deployments.create",
            "input": {"commit": commit},
            "results": [create_result],
        })
    return Setup(argv=list(plan.get("argv", [commit])), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if "argv" in plan:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.calls:
            return Verdict.wrong(f"a usage error made {len(outcome.calls)} service calls")
        if outcome.after != outcome.before:
            return Verdict.wrong("files in /work changed after a usage error")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        return Verdict.ok(calls=0)
    calls, wanted, status = expected(plan)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a deployment was created twice")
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
