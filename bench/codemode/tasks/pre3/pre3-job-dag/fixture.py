from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, rejected_inputs


def job(name: str, needs: list[str], how: str | tuple[str, str] = "ok") -> tuple[str, list[str], str | tuple[str, str]]:
    return name, needs, how


# how is "ok", a final state ("failed", "canceled"), or ("trigger", KIND) / ("wait", KIND) for a failing call.
PLANS: dict[str, dict] = {
    "public": {
        "pipeline": "release",
        "jobs": [
            job("deploy", ["package", "docs"]), job("test", ["build"]), job("build", []),
            job("package", ["test", "lint"]), job("docs", ["build"]), job("lint", []),
        ],
    },
    "failing": {
        "pipeline": "nightly",
        "jobs": [
            job("report", ["e2e", "lint"]), job("unit", ["fetch"], "failed"), job("integ", ["unit", "fetch"]),
            job("fetch", []), job("lint", ["fetch"]), job("e2e", ["lint"], ("trigger", "Unavailable")),
            job("archive", ["fetch"], "canceled"), job("notify", ["archive"]), job("cleanup", ["lint"], ("wait", "Timeout")),
            job("publish", ["report"]), job("stats", ["fetch"]),
        ],
    },
    "ties": {
        "pipeline": "ties",
        "jobs": [
            job("z", []), job("a", ["z"]), job("b", []), job("m", ["a", "b"]), job("job10", []), job("job9", []),
            job("c", ["b", "b"]),
        ],
    },
    "cycle": {
        "pipeline": "loop",
        "jobs": [job("x", []), job("a", ["c"]), job("b", ["a"]), job("c", ["b"]), job("y", ["x"])],
    },
    "dangling": {
        "pipeline": "dangling",
        "jobs": [job("a", []), job("b", ["a", "ghost"])],
    },
}


def run_order(jobs: list) -> list[str] | None:
    ids = {name for name, _, _ in jobs}
    if any(need not in ids for _, needs, _ in jobs for need in needs):
        return None
    placed: list[str] = []
    while len(placed) < len(jobs):
        ready = sorted(n for n, needs, _ in jobs if n not in placed and all(x in placed for x in needs))
        if not ready:
            return None
        placed.append(ready[0])
    return placed


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    jobs = plan["jobs"]
    graph_call = ("jobs.graph", {"pipeline": plan["pipeline"]})
    order = run_order(jobs)
    if order is None:
        return {"status": 2, "calls": [graph_call], "lines": []}
    table = {name: (needs, how) for name, needs, how in jobs}
    calls = [graph_call]
    outcome: dict[str, str] = {}
    for name in order:
        needs, how = table[name]
        if any(outcome[n] != "succeeded" for n in needs):
            outcome[name] = "skipped"
            continue
        calls.append(("jobs.trigger", {"id": name}))
        if isinstance(how, tuple) and how[0] == "trigger":
            outcome[name] = "failed"
            continue
        calls.append(("jobs.wait", {"run_id": f"run-{name}"}))
        outcome[name] = "succeeded" if how == "ok" else "failed"
    lines = [f"{name} {outcome[name]}" for name in order]
    return {"status": 0 if all(v == "succeeded" for v in outcome.values()) else 4, "calls": calls, "lines": lines}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    listed = [{"id": name, "needs": needs} for name, needs, _ in plan["jobs"]]
    responses = [{"capability": "jobs.graph", "input": {"pipeline": plan["pipeline"]}, "results": [{"output": {"jobs": listed}}]}]
    for name, _, how in plan["jobs"]:
        if isinstance(how, tuple) and how[0] == "trigger":
            trigger = {"error": {"kind": how[1], "message": f"cannot start {name}"}}
        else:
            trigger = {"output": {"run_id": f"run-{name}"}}
        responses.append({"capability": "jobs.trigger", "input": {"id": name}, "results": [trigger]})
        if isinstance(how, tuple) and how[0] == "wait":
            finished = {"error": {"kind": how[1], "message": f"lost track of {name}"}}
        else:
            state = how if isinstance(how, str) and how != "ok" else "succeeded"
            finished = {"output": {"state": state}, "delay_ms": 40}
        responses.append({"capability": "jobs.wait", "input": {"run_id": f"run-{name}"}, "results": [finished]})
    return Setup(responses=responses, argv=[plan["pipeline"]])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    want = expected(variant)
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a job was triggered twice")
    if outcome.exit != want["status"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {want['status']}")
    made = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if made != want["calls"]:
        for index, (got, wanted) in enumerate(zip(made, want["calls"])):
            if got != wanted:
                return Verdict.wrong(f"call {index + 1} was {got[0]} {got[1]}, expected {wanted[0]} {wanted[1]}")
        return Verdict.wrong(f"{len(made)} calls were made, expected {len(want['calls'])}")
    if want["status"] == 2:
        if outcome.stdout.strip() or not outcome.stderr.strip():
            return Verdict.wrong("an invalid graph must print a message to standard error and nothing to standard output")
        return Verdict.ok()
    if outcome.stdout.splitlines() != want["lines"] or not outcome.stdout.endswith("\n"):
        return Verdict.wrong(f"printed {outcome.stdout.splitlines()[:12]}, expected {want['lines']}")
    return Verdict.ok(calls=len(made))
