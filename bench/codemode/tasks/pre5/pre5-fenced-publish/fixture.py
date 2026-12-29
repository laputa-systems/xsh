import json
from dataclasses import dataclass
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write


RECORDS = ("west=on", "east=on", "central=off", "south=hold", "north=on")


@dataclass(frozen=True)
class Plan:
    name: str
    token: int
    records: tuple[str, ...] = RECORDS
    failure: tuple[str, str | int | None, str] | None = None
    bad_input: str | None = None
    wrong_argc: bool = False


PLANS = {
    "public": Plan(" routing/main ", 731, records=RECORDS + ("coast=on",)),
    "publish-fail": Plan("routing/stage", 812, failure=("publish", "north=on", "Unavailable")),
    "renew-fail": Plan("routing/canary", 924, failure=("renew", 2, "Conflict")),
    "take-fail": Plan("routing/backup", 1031, failure=("take", None, "Conflict")),
    "malformed-shape": Plan("routing/import", 1152, bad_input='"west=on"\n'),
    "malformed-record": Plan("routing/import", 1263, bad_input='["west=on", "east=on", 17]\n'),
    "empty": Plan("routing/spare", 1374, records=()),
    "usage": Plan("routing/main", 1485, wrong_argc=True),
}


def failure_kind(plan: Plan, stage: str, key: str | int | None) -> str | None:
    fault = plan.failure
    return fault[2] if fault is not None and fault[:2] == (stage, key) else None


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    content = plan.bad_input if plan.bad_input is not None else json.dumps(plan.records) + "\n"
    write(work, "records.json", content)
    argv = [plan.name, "extra"] if plan.wrong_argc else [plan.name]
    if plan.wrong_argc or plan.bad_input is not None:
        return Setup(argv=argv, responses=[])

    responses = []

    def result(stage: str, key: str | int | None, output: object) -> dict:
        kind = failure_kind(plan, stage, key)
        if kind is not None:
            return {"error": {"kind": kind, "message": f"{stage} failed", "performed": False}}
        return {"output": output}

    def add(capability: str, given: dict, results: list[dict]) -> None:
        responses.append({"capability": capability, "input": given, "results": results})

    held = {"name": plan.name, "token": plan.token}
    add("locks.take", {"name": plan.name}, [result("take", None, {"token": plan.token})])
    for record in plan.records:
        add("records.publish", {**held, "record": record}, [result("publish", record, "ok")])
    renewals = [result("renew", i, "ok") for i in range(1, (len(plan.records) + 1) // 2)]
    if renewals:
        add("locks.renew", held, renewals)
    add("locks.release", held, [{"output": "ok"}])
    return Setup(argv=argv, responses=responses)


def expected(plan: Plan) -> tuple[list[tuple[str, dict, str]], dict | None, int]:
    if plan.wrong_argc or plan.bad_input is not None:
        return [], None, 2

    calls: list[tuple[str, dict, str]] = []
    published: list[str] = []
    failure = None

    def step(capability: str, given: dict, key: str | int | None = None) -> dict | None:
        stage = capability.split(".")[1]
        kind = failure_kind(plan, stage, key)
        calls.append((capability, given, "ok" if kind is None else kind))
        return None if kind is None else {"stage": stage, "kind": kind}

    ordered = sorted(plan.records, key=lambda record: record.encode("utf-8"))
    if ordered:
        failure = step("locks.take", {"name": plan.name})
        if failure is None:
            held = {"name": plan.name, "token": plan.token}
            batches = [ordered[i:i + 2] for i in range(0, len(ordered), 2)]
            for index, batch in enumerate(batches):
                if index:
                    failure = step("locks.renew", held, index)
                    if failure is not None:
                        break
                for record in batch:
                    failure = step("records.publish", {**held, "record": record}, record)
                    if failure is not None:
                        break
                    published.append(record)
                if failure is not None:
                    break
            step("locks.release", held)

    return calls, {"published": published, "failure": failure}, 5 if failure is not None else 0


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, report, status = expected(PLANS[variant])
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.before != outcome.after:
        return Verdict.wrong("files changed")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    actual = [
        (c.get("capability"), c.get("input"), c.get("outcome"))
        for c in sorted(outcome.calls, key=lambda c: c["seq"])
    ]
    if actual != calls:
        index = next((i for i, (a, b) in enumerate(zip(actual, calls)) if a != b),
                     min(len(actual), len(calls)))
        got = actual[index] if index < len(actual) else "missing"
        want = calls[index] if index < len(calls) else "no further call"
        return Verdict.wrong(f"call {index + 1}: got {got!r}, expected {want!r}")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("usage error wrote to stdout")
        if outcome.stderr == "":
            return Verdict.wrong("usage error had no stderr diagnostic")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("unexpected stderr output")
    printed, problem = stdout_json(outcome)
    if problem is not None:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong(f"wrong report: expected {report!r}")
    return Verdict.ok(published=len(report["published"]))
