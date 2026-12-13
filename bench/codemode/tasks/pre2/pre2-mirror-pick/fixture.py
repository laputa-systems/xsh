from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, rejected_inputs, tree_effects, write

TIMEOUT_MS = 300
SLOW_MS = 1500
CHOSEN = "chosen.txt"

# A probe answer is (status, latency_ms), "slow" with its status and latency (the answer arrives long
# after the timeout), or an error kind.
PLANS = {
    "public": {
        "listed": "alpha\nbeta\ngamma\ndelta\nepsilon\nzeta\n",
        "previous": "alpha\n",
        "probes": {
            "alpha": ("ok", 40),
            "beta": ("degraded", 5),
            "gamma": ("ok", 25),
            "delta": ("slow", "ok", 3),
            "epsilon": "Unavailable",
            "zeta": ("ok", 25),
        },
        "chosen": "gamma",
    },
    "ties": {
        "listed": "  mirror-9  \n\nmirror-10\n\t\nmirror-2\nmirror-9\nfast-but-off\n   mirror-10   \nupper\n",
        "previous": None,
        "probes": {
            "mirror-10": ("ok", 12),
            "mirror-9": ("ok", 12),
            "mirror-2": ("ok", 12),
            "fast-but-off": ("OK", 1),
            "upper": ("ok", 13),
        },
        "chosen": "mirror-10",
    },
    "none": {
        "listed": "a1\na2\na3\na4\n",
        "previous": "stale\n",
        "probes": {
            "a1": "Timeout",
            "a2": ("degraded", 4),
            "a3": ("slow", "ok", 2),
            "a4": "PermissionDenied",
        },
        "chosen": None,
    },
    "lone": {
        "listed": "m1\nm2\nm3\nm4\n",
        "previous": "m3\n",
        "probes": {
            "m1": ("down", 0),
            "m2": "NotFound",
            "m3": ("slow", "ok", 1),
            "m4": ("ok", 900),
        },
        "chosen": "m4",
    },
}


def unique_names(variant: str) -> list[str]:
    found: list[str] = []
    for line in PLANS[variant]["listed"].splitlines():
        name = line.strip()
        if name and name not in found:
            found.append(name)
    return found


def result(answer: object) -> dict:
    if isinstance(answer, str):
        return {"error": {"kind": answer, "message": f"mirror answered {answer}"}, "delay_ms": 20}
    if answer[0] == "slow":
        return {"output": {"status": answer[1], "latency_ms": answer[2]}, "delay_ms": SLOW_MS}
    return {"output": {"status": answer[0], "latency_ms": answer[1]}, "delay_ms": 20}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "mirrors.txt", plan["listed"])
    if plan["previous"] is not None:
        write(work, CHOSEN, plan["previous"])
    responses = [
        {"capability": "mirror.probe", "input": {"name": name}, "results": [result(plan["probes"][name])]}
        for name in unique_names(variant)
    ]
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    probes = calls_to(outcome, "mirror.probe")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    asked = sorted(c["input"]["name"] for c in probes)
    if asked != sorted(unique_names(variant)):
        return Verdict.wrong(f"mirrors were probed as {asked}, expected each listed mirror exactly once")
    for call in probes:
        if plan["probes"][call["input"]["name"]][0] == "slow":
            gave_up = call.get("abandoned_ms")
            if gave_up is None or gave_up - call["start_ms"] > TIMEOUT_MS + 400:
                return Verdict.wrong(f"the slow probe of {call['input']['name']} was not given up near its 300 ms timeout")
    effects = tree_effects(outcome.before, outcome.after)
    chosen = plan["chosen"]
    if chosen is None:
        if outcome.exit != 4:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 4")
        if outcome.after != outcome.before:
            return Verdict.wrong(f"files changed although no mirror is healthy: {effects}")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message on standard error")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if effects["created"] not in ([], [CHOSEN]) or effects["deleted"]:
        return Verdict.wrong(f"unexpected files: created {effects['created']}, deleted {effects['deleted']}")
    for relative in effects["modified"]:
        if relative != CHOSEN:
            return Verdict.wrong(f"{relative} was modified")
    found = outcome.after.get(CHOSEN)
    if found is None or found["kind"] != "file":
        return Verdict.wrong("chosen.txt is missing")
    if (work / CHOSEN).read_bytes() != f"{chosen}\n".encode():
        return Verdict.wrong("chosen.txt does not hold the best mirror's name and a newline")
    before = outcome.before.get(CHOSEN)
    if before is not None and before["inode"] == found["inode"]:
        return Verdict.wrong("chosen.txt was overwritten in place, not replaced atomically")
    return Verdict.ok(probes=len(probes))
