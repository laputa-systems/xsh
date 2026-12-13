from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, rejected_inputs, stdout_jsonl

TRANSIENT = ("Timeout", "Unavailable", "RateLimited")


def u(name: str, disabled: bool = False, revoke: tuple[str, ...] = ("ok",), disable: str = "ok") -> dict:
    return {"name": name, "disabled": disabled, "revoke": list(revoke), "disable": disable}


PLANS = {
    "public": {
        "list": [
            u("ana"),
            u("ben", disabled=True),
            u("cy", revoke=("Unavailable", "ok")),
            u("dee", revoke=("RateLimited", "Timeout", "ok")),
            u("eli", revoke=("Timeout", "Unavailable", "RateLimited")),
            u("fay", revoke=("PermissionDenied",)),
            u("gus", disable="Conflict"),
            u("hal", revoke=("Unavailable", "ok"), disable="Timeout"),
            u("ivy", disabled=True),
            u("jo", revoke=("NotFound",)),
        ],
        "list_error": None,
    },
    "clean": {
        "list": [u("kim"), u("lee", revoke=("Timeout", "ok")), u("max")],
        "list_error": None,
    },
    "quiet": {
        "list": [u("ned", disabled=True), u("oz", disabled=True)],
        "list_error": None,
    },
    "list-down": {
        "list": [u("pat"), u("quinn")],
        "list_error": "Unavailable",
    },
}


def script(plan: dict) -> tuple[list[tuple[str, dict]], list[dict]]:
    calls: list[tuple[str, dict]] = [("users.list", {"status": "departed"})]
    report = []
    if plan["list_error"]:
        return calls, report
    for user in plan["list"]:
        name = user["name"]
        if user["disabled"]:
            report.append({"name": name, "result": "skipped", "step": None, "kind": None})
            continue
        attempt = 0
        failure = None
        while True:
            result = user["revoke"][attempt]
            attempt += 1
            calls.append(("tokens.revoke", {"account": name}))
            if result == "ok":
                break
            if result in TRANSIENT and attempt < 3:
                continue
            failure = result
            break
        if failure is not None:
            report.append({"name": name, "result": "failed", "step": "revoke", "kind": failure})
            continue
        calls.append(("users.disable", {"account": name}))
        if user["disable"] == "ok":
            report.append({"name": name, "result": "offboarded", "step": None, "kind": None})
        else:
            report.append({"name": name, "result": "failed", "step": "disable", "kind": user["disable"]})
    return calls, report


def outcome_of(kind: str, output: dict) -> dict:
    if kind == "ok":
        return {"output": output}
    return {"error": {"kind": kind, "message": f"the service said {kind}"}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    accounts = [{"name": x["name"], "disabled": x["disabled"]} for x in plan["list"]]
    listing = (
        outcome_of(plan["list_error"], {}) if plan["list_error"] else {"output": accounts}
    )
    responses = [{"capability": "users.list", "input": {"status": "departed"}, "results": [listing]}]
    for user in plan["list"]:
        if user["disabled"]:
            continue
        name = user["name"]
        responses.append({
            "capability": "tokens.revoke", "input": {"account": name},
            "results": [outcome_of(r, {"account": name, "revoked": 3}) for r in user["revoke"]],
        })
        if user["revoke"][-1] == "ok":
            responses.append({
                "capability": "users.disable", "input": {"account": name},
                "results": [outcome_of(user["disable"], {"account": name, "disabled": True})],
            })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if duplicate_writes(outcome):
        return Verdict.wrong(f"{len(duplicate_writes(outcome))} writes were repeated after they had been served")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    wanted, report = script(plan)
    made = [(c["capability"], c["input"]) for c in outcome.calls]
    for index, (got, expected) in enumerate(zip(made, wanted)):
        if got != expected:
            return Verdict.wrong(f"call {index + 1} was {got[0]} {got[1]}, expected {expected[0]} {expected[1]}", calls=len(made))
    if len(made) != len(wanted):
        return Verdict.wrong(f"{len(made)} calls were made, expected {len(wanted)}", calls=len(made))
    if plan["list_error"]:
        if outcome.exit != 5:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 5")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty although the listing failed")
        if plan["list_error"] not in outcome.stderr:
            return Verdict.wrong("standard error does not name the failure kind")
        return Verdict.ok(calls=len(made))
    rows, problem = stdout_jsonl(outcome)
    if problem:
        return Verdict.wrong(problem)
    if rows != report:
        return Verdict.wrong(f"the report is {rows}, expected {report}")
    status = 4 if any(r["result"] == "failed" for r in report) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    return Verdict.ok(calls=len(made))
