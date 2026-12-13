from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, tree_effects

TRANSIENT = ("Timeout", "Unavailable", "RateLimited")
WAIT_MS = 100

# statuses: one entry per status call: (state, detail) for an answer, or a failure kind; the last entry repeats.
PLANS = {
    "public": {
        "name": "nightly-index", "budget": 10, "job": "job-7f3a", "submit": "ok",
        "statuses": [("queued", None), "Unavailable", ("running", "step 2 of 5"), ("done", "indexed 1204 rows")],
    },
    "failed": {
        "name": "export-ledger", "budget": 6, "job": "job-0c91", "submit": "ok",
        "statuses": [("queued", None), ("running", "step 1 of 3"), ("failed", "disk full"), ("done", "never seen")],
    },
    "exhausted": {
        "name": "rebuild-cache", "budget": 3, "job": "job-5e20", "submit": "ok",
        "statuses": [("running", "step 1 of 9"), ("running", "step 2 of 9"), "RateLimited", ("done", "too late")],
    },
    "outage": {
        "name": "sync-users", "budget": 2, "job": "job-b4d8", "submit": "ok",
        "statuses": ["Unavailable", "Timeout", ("done", "too late")],
    },
    "denied": {
        "name": "purge-temp", "budget": 5, "job": "job-92aa", "submit": "ok",
        "statuses": [("running", "step 1 of 2"), "NotFound", ("done", "never seen")],
    },
}


def play(plan: dict) -> tuple[int, dict | None, str | None]:
    """Returns (status calls, the report, the non-transient failure kind that stops the run)."""
    state, detail, polls = "unknown", None, 0
    for index in range(plan["budget"]):
        answer = plan["statuses"][min(index, len(plan["statuses"]) - 1)]
        polls += 1
        if isinstance(answer, str):
            if answer not in TRANSIENT:
                return polls, None, answer
            continue
        state, detail = answer
        if state in ("done", "failed"):
            break
    return polls, {"id": plan["job"], "state": state, "detail": detail, "polls": polls}, None


def expected(variant: str) -> tuple[int, int, dict | None, str | None]:
    polls, report, broken = play(PLANS[variant])
    if broken is not None:
        return 5, polls, None, broken
    return (0 if report["state"] == "done" else 4), polls, report, None


def status_result(plan: dict, answer: object) -> dict:
    if isinstance(answer, str):
        return {"error": {"kind": answer, "message": f"status store said {answer}"}}
    state, detail = answer
    return {"output": {"id": plan["job"], "state": state, "detail": detail}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    responses = [
        {"capability": "jobs.submit", "input": {"name": plan["name"]}, "results": [{"output": {"id": plan["job"]}}]},
        {"capability": "jobs.status", "input": {"id": plan["job"]},
         "results": [status_result(plan, a) for a in plan["statuses"]]},
    ]
    return Setup(argv=[plan["name"], str(plan["budget"])], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, polls, report, broken = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if duplicate_writes(outcome):
        return Verdict.wrong("the job was submitted more than once")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] or effects["deleted"] or effects["modified"]:
        return Verdict.wrong(f"files changed: {effects}")
    submits = calls_to(outcome, "jobs.submit")
    if len(submits) != 1:
        return Verdict.wrong(f"{len(submits)} submissions, expected 1")
    checks = sorted(calls_to(outcome, "jobs.status"), key=lambda c: c["seq"])
    if len(checks) != polls:
        return Verdict.wrong(f"{len(checks)} status calls, expected {polls}")
    if checks and checks[0]["seq"] < submits[0]["seq"]:
        return Verdict.wrong("the job was polled before it was submitted")
    for previous, following in zip(checks, checks[1:]):
        if following["start_ms"] - previous["end_ms"] < WAIT_MS - 10:
            return Verdict.wrong("a status call followed the previous one without the 100 ms wait")
    if broken is not None:
        if outcome.stdout.strip():
            return Verdict.wrong("something was printed to standard output")
        if broken not in outcome.stderr:
            return Verdict.wrong(f"standard error does not name the failure kind {broken}")
        return Verdict.ok(polls=len(checks))
    found, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if found != report:
        return Verdict.wrong("the printed object differs from the expected one")
    return Verdict.ok(polls=len(checks))
