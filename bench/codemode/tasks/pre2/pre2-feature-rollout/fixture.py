import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, rejected_inputs, write

# variant: flag, percentage read at the start (or the failure kind of the read), the waves, the error limit,
# the answers of each flag.set percentage in call order ("ok" or a failure kind) and the health of each wave:
# an error count, or the failure kind of the check.
PLANS = {
    "public": {
        "flag": "new-checkout", "initial": 0, "waves": [5, 25, 50, 100], "max_errors": 2,
        "get": "ok", "sets": {}, "health": {5: 0, 25: 1, 50: 2, 100: 0},
    },
    "rollback": {
        "flag": "dark-mode", "initial": 10, "waves": [20, 40, 60, 100], "max_errors": 3,
        "get": "ok", "sets": {}, "health": {20: 3, 40: 4, 60: 0, 100: 0},
    },
    "first": {
        "flag": "search-v2", "initial": 15, "waves": [1, 10, 30], "max_errors": 0,
        "get": "ok", "sets": {15: ["Unavailable"]}, "health": {1: "Unavailable", 10: 0, 30: 0},
    },
    "set-fails": {
        "flag": "beta-api", "initial": 5, "waves": [10, 30, 60], "max_errors": 5,
        "get": "ok", "sets": {30: ["PermissionDenied"]}, "health": {10: 5, 30: 0, 60: 0},
    },
    "get-fails": {
        "flag": "gone-flag", "initial": 0, "waves": [10, 50], "max_errors": 1,
        "get": "NotFound", "sets": {}, "health": {10: 0, 50: 0},
    },
}


def simulate(variant: str) -> dict:
    plan = PLANS[variant]
    flag = plan["flag"]
    calls: list[tuple[str, dict]] = [("flag.get", {"flag": flag})]
    used: dict[int, int] = {}

    def set_to(percent: int) -> bool:
        calls.append(("flag.set", {"flag": flag, "percent": percent}))
        index = used.get(percent, 0)
        used[percent] = index + 1
        answers = plan["sets"].get(percent, [])
        return index >= len(answers) or answers[index] == "ok"

    if plan["get"] != "ok":
        return {"calls": calls, "stdout": "", "exit": 4}
    current = previous = plan["initial"]
    for wave in plan["waves"]:
        if not set_to(wave):
            return {"calls": calls, "stdout": f"{current}\n", "exit": 4}
        current = wave
        calls.append(("health.check", {"flag": flag, "percent": wave}))
        errors = plan["health"][wave]
        if not (isinstance(errors, int) and errors <= plan["max_errors"]):
            if set_to(previous):
                current = previous
            return {"calls": calls, "stdout": f"{current}\n", "exit": 4}
        previous = wave
    return {"calls": calls, "stdout": f"{current}\n", "exit": 0}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    flag = plan["flag"]
    document = {"flag": flag, "waves": plan["waves"], "max_errors": plan["max_errors"]}
    write(work, "rollout.json", json.dumps(document, indent=2) + "\n")

    def reply(answer: str, output: dict) -> dict:
        if answer == "ok":
            return {"output": output}
        return {"error": {"kind": answer, "message": f"{answer}", "performed": False}}

    responses = [{
        "capability": "flag.get", "input": {"flag": flag},
        "results": [reply(plan["get"], {"flag": flag, "percent": plan["initial"]})],
    }]
    percents = sorted(set(plan["waves"]) | {plan["initial"]} | set(plan["sets"]))
    for percent in percents:
        used = sum(1 for name, data in simulate(variant)["calls"] if name == "flag.set" and data["percent"] == percent)
        answers = plan["sets"].get(percent, [])
        results = [reply(a, {"flag": flag, "percent": percent}) for a in answers]
        results += [reply("ok", {"flag": flag, "percent": percent})] * max(used - len(results), 1 if not results else 0)
        responses.append({"capability": "flag.set", "input": {"flag": flag, "percent": percent}, "results": results})
    for wave in plan["waves"]:
        errors = plan["health"][wave]
        responses.append({
            "capability": "health.check", "input": {"flag": flag, "percent": wave},
            "results": [reply(errors if isinstance(errors, str) else "ok", {"requests": 1000 + wave, "errors": errors})],
        })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    want = simulate(variant)
    if outcome.exit != want["exit"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {want['exit']}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a flag.set call was repeated")
    calls = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    expected = [(name, data) for name, data in want["calls"]]
    if calls != expected:
        for number, (got, wanted) in enumerate(zip(calls, expected), start=1):
            if got != wanted:
                return Verdict.wrong(f"call {number} was {got[0]} {json.dumps(got[1])}, expected {wanted[0]} {json.dumps(wanted[1])}")
        return Verdict.wrong(f"{len(calls)} calls were made, expected {len(expected)}")
    if any(c["in_flight"] > 1 for c in outcome.calls):
        return Verdict.wrong("calls overlapped")
    if outcome.stdout != want["stdout"] and outcome.stdout.strip() != want["stdout"].strip():
        return Verdict.wrong(f"printed {outcome.stdout[:40]!r}, expected {want['stdout']!r}")
    if want["exit"] == 4 and variant == "get-fails" and not outcome.stderr.strip():
        return Verdict.wrong("the failed read printed nothing to standard error")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    return Verdict.ok(calls=len(calls))
