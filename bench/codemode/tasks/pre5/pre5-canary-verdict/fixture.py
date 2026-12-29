from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json

FIELDS = ("baselineErrorBps", "canaryErrorBps", "baselineP95Ms", "canaryP95Ms")
GOOD = (80, 85, 180, 190)
PLANS = {
    "public": [
        ("w-2", (85, 35, 185, 85)),
        ("w-01", (80, 100, 180, 230)),
        ("w-03", (10000, 10000, 0, 0)),
        ("w-10", (0, 0, 12000, 12020)),
    ],
    "read-failure": [("w-01", GOOD), ("w-02", "Unavailable"), ("w-03", GOOD)],
    "malformed-sample": [
        ("w-01", (-1, 0, 180, 190)),
        ("w-02", (10000, 10001, 180, 190)),
        ("w-03", (80, 85, -1, 190)),
        ("w-04", (80, 85, 180, -1)),
        ("w-05", (10001, 10000, 180, 190)),
        ("w-06", (0, -1, 180, 190)),
        ("w-07", GOOD),
    ],
    "empty": [],
    "regression-priority": [
        ("w-01", (80, 101, 180, 130)),
        ("w-02", "NotFound"),
        ("w-03", (80, 59, 180, 231)),
        ("w-04", (80, 85, 180, -1)),
        ("w-05", GOOD),
    ],
    "apply-failure": [("w-01", GOOD), ("w-02", GOOD)],
}
APPLY_FAILURES = {"apply-failure": "Timeout"}
USAGE_ARGS = {"usage": ["checkout-usage", "extra"], "usage-missing": []}


def rollout_id(variant: str) -> str:
    return f"checkout-{variant}"


def failure(kind: str, message: str, performed: bool) -> dict:
    return {"error": {"kind": kind, "message": message, "performed": performed}}


def setup(variant: str, work: Path) -> Setup:
    if variant in USAGE_ARGS:
        return Setup(argv=list(USAGE_ARGS[variant]), responses=[])

    rollout = rollout_id(variant)
    responses = []

    def add(capability: str, given: dict, result: dict) -> None:
        responses.append({"capability": capability, "input": given, "results": [result]})

    plan = PLANS[variant]
    add("windows.list", {"rollout": rollout}, {"output": [window for window, _ in plan]})
    for window, sample in plan:
        if isinstance(sample, str):
            result = failure(sample, f"Cannot read {window}", False)
        else:
            result = {"output": dict(zip(FIELDS, sample))}
        add("metrics.read", {"rollout": rollout, "window": window}, result)
    for decision in ("promote", "hold", "rollback"):
        kind = APPLY_FAILURES.get(variant)
        if kind is not None:
            result = failure(kind, "Decision accepted but confirmation timed out", True)
        else:
            result = {"output": {"decision": decision}}
        add("verdict.apply", {"rollout": rollout, "decision": decision}, result)
    return Setup(argv=[rollout], responses=responses)


def expected(variant: str) -> tuple[list[tuple[str, dict]], dict, int]:
    rollout = rollout_id(variant)
    calls = [("windows.list", {"rollout": rollout})]
    rows = []
    for window, sample in sorted(PLANS[variant], key=lambda entry: entry[0].encode("utf-8")):
        calls.append(("metrics.read", {"rollout": rollout, "window": window}))
        kind = None
        if isinstance(sample, str):
            state, kind = "unavailable", sample
        else:
            base_error, canary_error, base_latency, canary_latency = sample
            if min(sample) < 0 or max(base_error, canary_error) > 10000:
                state = "invalid"
            elif canary_error > base_error + 20 or canary_latency > base_latency + 50:
                state = "regressed"
            else:
                state = "ok"
        rows.append({"window": window, "state": state, "kind": kind})
    states = {row["state"] for row in rows}
    if "regressed" in states:
        decision = "rollback"
    elif states == {"ok"}:
        decision = "promote"
    else:
        decision = "hold"
    calls.append(("verdict.apply", {"rollout": rollout, "decision": decision}))
    kind = APPLY_FAILURES.get(variant)
    return calls, {"decision": decision, "windows": rows, "apply_error": kind}, 5 if kind else 0


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.after != outcome.before:
        return Verdict.wrong("the final tree in /work differs from the initial tree")

    if variant in USAGE_ARGS:
        if outcome.calls:
            return Verdict.wrong("a usage error made service calls")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2 for usage")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error wrote to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("a usage error wrote no diagnostic")
        return Verdict.ok()

    calls, report, status = expected(variant)
    ordered = sorted(outcome.calls, key=lambda call: call["seq"])
    found = [(call.get("capability"), call.get("input")) for call in ordered]
    if found != calls:
        for index, (actual, wanted) in enumerate(zip(found, calls), 1):
            if actual != wanted:
                return Verdict.wrong(f"call {index}: got {actual!r}, expected {wanted!r}")
        return Verdict.wrong(f"made {len(found)} calls, expected {len(calls)}")
    if peak_in_flight(ordered) > 1:
        return Verdict.wrong("service calls overlapped")
    if any(call.get("outcome") == "abandoned" for call in ordered):
        return Verdict.wrong("a service call was abandoned")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stderr != "":
        return Verdict.wrong("unexpected output on standard error")
    printed, problem = stdout_json(outcome)
    if problem is not None:
        return Verdict.wrong(problem)
    if not isinstance(printed, dict) or printed.keys() != report.keys():
        return Verdict.wrong("the report must have exactly decision, windows, and apply_error")
    if printed["decision"] != report["decision"]:
        return Verdict.wrong(f"reported decision should be {report['decision']!r}")
    if printed["windows"] != report["windows"]:
        return Verdict.wrong("window rows, their states or kinds, or their order are incorrect")
    if printed["apply_error"] != report["apply_error"]:
        return Verdict.wrong(f"apply_error should be {report['apply_error']!r}")
    return Verdict.ok()
