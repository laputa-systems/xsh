import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json

# Each plan: runner, optional pause_error, poll snapshots (id, state), cancel failures, optional remove_error.
PLANS = {
    "public": {
        "runner": "ci-1",
        "pause_error": None,
        "polls": [
            [("job-b", "running")],
            [],
        ],
        "cancel_failures": {},
        "remove_error": None,
    },
    "budget": {
        "runner": "ci-2",
        "pause_error": None,
        "polls": [
            [("job-2", "queued"), ("job-10", "running"), ("job-1", "queued")],
            [("job-2", "queued"), ("job-10", "running"), ("job-1", "queued")],
            [("job-2", "queued"), ("job-10", "running"), ("job-1", "queued")],
            [("job-2", "queued"), ("job-10", "running"), ("job-1", "queued")],
        ],
        "cancel_failures": {},
        "remove_error": None,
    },
    "queued": {
        "runner": "ci-3",
        "pause_error": None,
        "polls": [
            [("job-9", "queued"), ("job-5", "finished"), ("job-8", "queued")],
        ],
        "cancel_failures": {},
        "remove_error": None,
    },
    "stop-cancel": {
        "runner": "ci-4",
        "pause_error": None,
        "polls": [
            [("job-1", "running"), ("job-2", "running"), ("job-3", "queued")],
            [("job-2", "running"), ("job-3", "queued"), ("job-1", "finished")],
            [("job-2", "queued"), ("job-3", "queued")],
        ],
        "cancel_failures": {("jobs.cancel", "job-2"): "Conflict"},
        "remove_error": None,
    },
    "stop-pause": {
        "runner": "ci-5",
        "pause_error": "Unavailable",
        "polls": [],
        "cancel_failures": {},
        "remove_error": None,
    },
    "usage": {
        "runner": "ci-6",
        "pause_error": None,
        "polls": [
            [("job-b", "running")],
            [],
        ],
        "cancel_failures": {},
        "remove_error": None,
        "argv": ["ci-6", "extra"],
    },
    "list-error": {
        "runner": "ci-7",
        "pause_error": None,
        "polls": [
            [("job-1", "running")],
        ],
        "list_error": "Unavailable",
        "list_error_after": 1,
        "cancel_failures": {},
        "remove_error": None,
    },
    "remove-error": {
        "runner": "ci-8",
        "pause_error": None,
        "polls": [
            [("job-1", "finished")],
        ],
        "cancel_failures": {},
        "remove_error": "Conflict",
    },
}


def failure(kind: str) -> dict:
    return {"error": {"kind": kind, "message": f"the service answered {kind}", "performed": False}}


def expected(plan: dict) -> tuple[list[tuple[str, dict]], dict, int]:
    runner = plan["runner"]
    calls: list[tuple[str, dict]] = [("runner.pause", {"runner": runner})]
    if plan["pause_error"]:
        result = {
            "polls": 0,
            "cancelled": [],
            "removed": False,
            "stopped": {"stage": "pause", "job": None, "kind": plan["pause_error"]},
        }
        return calls, result, 5
    polls = 0
    cancelled: list[str] = []
    last: list[tuple[str, str]] = []
    list_error = plan.get("list_error")
    list_error_after = plan.get("list_error_after", 0)
    while polls < 4:
        polls += 1
        calls.append(("jobs.list", {"runner": runner}))
        if list_error is not None and polls > list_error_after:
            result = {
                "polls": polls,
                "cancelled": cancelled,
                "removed": False,
                "stopped": {"stage": "list", "job": None, "kind": list_error},
            }
            return calls, result, 5
        last = plan["polls"][polls - 1] if polls - 1 < len(plan["polls"]) else plan["polls"][-1]
        if not any(state == "running" for _, state in last):
            break
    stopped = None
    targets = sorted(
        (job_id for job_id, state in last if state in ("running", "queued")),
        key=lambda value: value.encode(),
    )
    for job_id in targets:
        calls.append(("jobs.cancel", {"job": job_id}))
        kind = plan["cancel_failures"].get(("jobs.cancel", job_id))
        if kind is not None:
            stopped = {"stage": "cancel", "job": job_id, "kind": kind}
            break
        cancelled.append(job_id)
    removed = False
    if stopped is None:
        calls.append(("runner.remove", {"runner": runner}))
        if plan["remove_error"]:
            stopped = {"stage": "remove", "job": None, "kind": plan["remove_error"]}
        else:
            removed = True
    result = {"polls": polls, "cancelled": cancelled, "removed": removed, "stopped": stopped}
    return calls, result, 0 if stopped is None else 5


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    runner = plan["runner"]
    responses: list[dict] = []
    if plan["pause_error"]:
        pause_result = failure(plan["pause_error"])
    else:
        pause_result = {"output": {"runner": runner, "state": "draining"}}
    responses.append({"capability": "runner.pause", "input": {"runner": runner}, "results": [pause_result]})
    if plan["polls"]:
        results = [
            {"output": [{"id": job_id, "state": state} for job_id, state in page]}
            for page in plan["polls"]
        ]
        if plan.get("list_error") is not None:
            results.insert(plan.get("list_error_after", 0), failure(plan["list_error"]))
        responses.append({"capability": "jobs.list", "input": {"runner": runner}, "results": results})
        for job_id, _ in plan["polls"][-1]:
            kind = plan["cancel_failures"].get(("jobs.cancel", job_id))
            result = failure(kind) if kind else {"output": {"id": job_id, "state": "cancelled"}}
            responses.append({"capability": "jobs.cancel", "input": {"job": job_id}, "results": [result]})
        kind = plan["remove_error"]
        remove_result = failure(kind) if kind else {"output": {"runner": runner, "state": "removed"}}
        responses.append({"capability": "runner.remove", "input": {"runner": runner}, "results": [remove_result]})
    return Setup(argv=list(plan.get("argv", [runner])), responses=responses)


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
        return Verdict.wrong("a write call was made twice")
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
