from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write


PLANS = {
    "public": (
        ["2", "2", "keep", "api", "docs", "web"],
        {"api": ("running", "passed"), "docs": ("passed",), "web": ("passed",)},
    ),
    "report-order": (
        ["2", "2", "keep", "api", "UI"],
        {"api": ("passed",), "UI": ("passed",)},
    ),
    "stop": (
        ["4", "3", "stop", "api", "db", "jobs", "ui", "web"],
        {
            "api": ("passed",),
            "db": ("running", "passed"),
            "jobs": ("failed",),
            "ui": ("running", "passed"),
            "web": ("passed",),
        },
    ),
    "keep-going": (
        ["2", "2", "keep", "api", "db", "web"],
        {"api": ("failed",), "db": ("running", "passed"), "web": ("passed",)},
    ),
    "budget": (
        ["2", "2", "stop", "api", "db", "web", "worker"],
        {
            "api": ("passed",),
            "db": ("running", "running", "passed"),
            "web": ("running", "passed"),
            "worker": ("passed",),
        },
    ),
    "budget-keep": (
        ["2", "1", "keep", "api", "docs", "web"],
        {"api": ("running", "passed"), "docs": ("passed",), "web": ("passed",)},
    ),
    "usage": (
        ["2", "2", "stop", "api", "db", "api"],
        {"api": ("passed",), "db": ("passed",)},
    ),
    "empty": (["3", "2", "stop"], {}),
}


def job_id(target: str) -> str:
    return f"build:{target}"


def setup(variant: str, work: Path) -> Setup:
    argv, scripts = PLANS[variant]
    write(work, "build-notes.txt", "Build reports go to standard output.\n")
    responses = []
    for target, script in scripts.items():
        job = {"job": job_id(target)}
        polls = []
        for state in script:
            if state == "failed":
                polls.append({"error": {
                    "kind": "Failed",
                    "message": f"Build failed for {target}",
                    "performed": False,
                }})
            else:
                polls.append({"output": {"state": state}})
        responses.extend([
            {"capability": "builds.start", "input": {"target": target}, "results": [{"output": job}]},
            {"capability": "builds.poll", "input": job, "results": polls},
            {"capability": "builds.cancel", "input": job, "results": [{"output": job}]},
        ])
    return Setup(argv=list(argv), responses=responses)


def expected(variant: str):
    argv, scripts = PLANS[variant]
    calls = []
    targets = argv[3:]
    if len(set(targets)) != len(targets):
        return calls, None, 2

    limit, budget = map(int, argv[:2])
    waiting = list(targets)
    live = []
    states = dict.fromkeys(targets, "skipped")
    counts = dict.fromkeys(targets, 0)

    def call(operation, given, result="ok"):
        calls.append((f"builds.{operation}", given, result))

    def cancel(target, state):
        call("cancel", {"job": job_id(target)})
        live.remove(target)
        states[target] = state

    while waiting or live:
        slots = limit - len(live)
        for target in waiting[:slots]:
            call("start", {"target": target})
            live.append(target)
        del waiting[:slots]

        for target in live[:]:
            script = scripts[target]
            reply = script[min(counts[target], len(script) - 1)]
            counts[target] += 1
            call("poll", {"job": job_id(target)}, "Failed" if reply == "failed" else "ok")

            if reply == "running":
                if counts[target] < budget:
                    continue
                cancel(target, "exhausted")
            else:
                states[target] = reply
                live.remove(target)

            if argv[2] == "stop" and states[target] != "passed":
                for other in live[:]:
                    cancel(other, "canceled")
                waiting.clear()
                break

    rows = [
        {"target": target, "status": states[target], "polls": counts[target]}
        for target in sorted(targets, key=lambda name: name.encode("utf-8"))
    ]
    return calls, {"results": rows}, 5 if any(state != "passed" for state in states.values()) else 0


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, report, status = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program did not finish")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    found = [
        (record["capability"], record["input"], record["outcome"])
        for record in sorted(outcome.calls, key=lambda record: record["seq"])
    ]
    if found != calls:
        if status == 2:
            return Verdict.wrong("a service call was made on a usage error")
        at = next(
            (i for i, (actual, wanted) in enumerate(zip(found, calls)) if actual != wanted),
            min(len(found), len(calls)),
        )
        actual = found[at] if at < len(found) else "missing"
        wanted = calls[at] if at < len(calls) else "no further call"
        return Verdict.wrong(f"call {at + 1}: got {actual}, expected {wanted}")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if status == 2:
        if outcome.stdout != "":
            return Verdict.wrong("stdout must be empty on a usage error")
        if outcome.stderr == "":
            return Verdict.wrong("missing usage diagnostic on stderr")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("stderr must be empty for valid input")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("wrong report rows, row order, statuses, or poll counts")
    if any(isinstance(row["polls"], bool) for row in printed["results"]):
        return Verdict.wrong("poll counts must be numbers, not booleans")
    return Verdict.ok(targets=len(report["results"]))
