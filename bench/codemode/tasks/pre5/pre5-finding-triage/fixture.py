import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write

COMMENT = "Still present in the latest scan."


def plan(findings=(), issues=(), *, invalid=None, failure=None,
         project="mill-maintenance", argv=None):
    return {
        "findings": findings,
        "issues": issues,
        "invalid": invalid,
        "failure": failure,
        "project": project,
        "argv": [project] if argv is None else list(argv),
    }


PLANS = {
    "public": plan(
        ("filter-dust", "Pump-A", "filter-dust", "Pump-A"),
        (("pump-a", "MT-12"), ("filter-dust", "MT-18")),
    ),
    "middle-failure": plan(
        ("belt-wear", "filter-dust"),
        (("filter-dust", "PK-18"), ("tank-residue", "PK-12")),
        failure="filter-dust",
        project="packing-maintenance",
    ),
    "bad-json": plan(invalid='["belt-wear",\n'),
    "bad-root": plan(invalid='{"finding":"belt-wear"}\n'),
    "bad-entry": plan(("belt-wear",), invalid='["belt-wear",17]\n'),
    "empty": plan(issues=(("drain-blocked", "WH-48"),), project="warehouse-maintenance"),
    "usage": plan(("belt-wear",), argv=("mill-maintenance", "second-project")),
    "usage-missing": plan(("belt-wear",), argv=()),
}


def writes_for(data: dict) -> list[tuple[str, str, dict]]:
    active = set(data["findings"])
    tickets = dict(data["issues"])
    tracked = set(tickets)
    jobs = [
        (key, "open", {"project": data["project"], "finding": key})
        for key in active - tracked
    ]
    jobs.extend(
        (key, "comment", {"id": tickets[key], "text": COMMENT})
        for key in active & tracked
    )
    jobs.extend(
        (key, "close", {"id": tickets[key]})
        for key in tracked - active
    )
    return sorted(jobs, key=lambda job: job[0].encode("utf-8"))


def setup(variant: str, work: Path) -> Setup:
    data = PLANS[variant]
    text = data["invalid"]
    if text is None:
        text = json.dumps(data["findings"]) + "\n"
    write(work, "report.json", text)
    issues = [{"id": issue_id, "finding": key} for key, issue_id in data["issues"]]
    responses = [{
        "capability": "issues.list",
        "input": {"project": data["project"]},
        "results": [{"output": issues}],
    }]
    for key, action, given in writes_for(data):
        if key == data["failure"]:
            result = {
                "delay_ms": 250,
                "error": {
                    "kind": "Timeout",
                    "message": "The tracker did not confirm the write.",
                    "performed": True,
                },
            }
        else:
            result = {
                "delay_ms": 250,
                "output": {"id": given.get("id", "new-" + key)},
            }
        responses.append({
            "capability": "issues." + action,
            "input": given,
            "results": [result],
        })
    return Setup(argv=list(data["argv"]), responses=responses)


def expected(data: dict) -> tuple[int, list[tuple[str, dict]], dict | None]:
    if len(data["argv"]) != 1:
        return 2, [], None
    if data["invalid"] is not None:
        return 4, [], None
    calls = [("issues.list", {"project": data["argv"][0]})]
    rows = []
    for key, action, given in writes_for(data):
        calls.append(("issues." + action, given))
        rows.append({
            "finding": key,
            "action": action,
            "kind": "Timeout" if key == data["failure"] else None,
        })
    status = 5 if any(row["kind"] is not None for row in rows) else 0
    return status, calls, {"results": rows}


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, calls, report = expected(PLANS[variant])
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.after != outcome.before:
        return Verdict.wrong("the program changed files in /work")
    ordered = sorted(outcome.calls, key=lambda call: call.get("seq", 0))
    made = [(call.get("capability"), call.get("input")) for call in ordered]
    if made != calls:
        at = 0
        while at < min(len(made), len(calls)) and made[at] == calls[at]:
            at += 1
        got = made[at] if at < len(made) else "no call"
        want = calls[at] if at < len(calls) else "no call"
        return Verdict.wrong(f"call {at + 1}: got {got!r}, expected {want!r}")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("tracker calls overlapped")
    if any(call.get("outcome") == "abandoned" for call in ordered):
        return Verdict.wrong("the program did not wait for a tracker response")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("printed to standard output on invalid input")
        if outcome.stderr == "":
            return Verdict.wrong("missing diagnostic on standard error")
        return Verdict.ok(calls=0)
    if outcome.stderr != "":
        return Verdict.wrong("printed to standard error for a valid report")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("results do not match the attempted actions and error kinds in call order")
    return Verdict.ok(calls=len(made))
