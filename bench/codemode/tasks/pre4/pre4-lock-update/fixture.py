import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

NAME = re.compile(r"^[A-Za-z0-9_.-]+$")

PLANS = {
    "public": {
        "lock": "# pins for the build\n\nweb=1.4.0\nworker=2.0.1\ndb=5.2.0\nnotes: keep this line\n",
        "updates": "web=1.5.0\ndb=5.2.1\n",
    },
    "edges": {
        "lock": "tool=old\npkg=1\nsame=value\n# keep me\nlast=old",
        "updates": "tool=  spaced  \npkg=1=2=3\nsame=value\nlast=",
    },
    "unknown": {
        "lock": "web=1.4.0\ndb=5.2.0\n",
        "updates": "web=2.0\ndb=5.2.1\nnope=3",
    },
    "repeated": {
        "lock": "web=1.4.0\ndb=5.2.0\n",
        "updates": "web=2.0\ndb=5.2.1\nweb=3.0\n",
    },
    "malformed": {
        "lock": "web=1.4.0\ndb=5.2.0\n",
        "updates": "web=2.0\n=4\njust text\n",
    },
}


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    lines = plan["lock"].split("\n")
    pins: dict[str, tuple[int, str]] = {}
    for index, line in enumerate(lines):
        if "=" in line:
            name, value = line.split("=", 1)
            if NAME.match(name):
                pins[name] = (index, value)

    accepted: list[tuple[str, str, str, int]] = []
    accepted_names: set[str] = set()
    refusals: list[tuple[str, str]] = []
    for line in plan["updates"].split("\n"):
        if line == "":
            continue
        if "=" not in line:
            refusals.append((line, "malformed"))
            continue
        name, new = line.split("=", 1)
        if not NAME.match(name):
            refusals.append((line, "malformed"))
        elif name not in pins:
            refusals.append((line, "unknown"))
        elif name in accepted_names:
            refusals.append((line, "repeated"))
        else:
            accepted_names.add(name)
            accepted.append((name, pins[name][1], new, pins[name][0]))

    if refusals:
        return {
            "exit": 2,
            "stdout": "",
            "stderr": "".join(f"refused {line} {reason}\n" for line, reason in refusals),
            "lock": None,
        }

    updated = list(lines)
    for name, _, new, index in accepted:
        updated[index] = f"{name}={new}"
    return {
        "exit": 0,
        "stdout": "".join(f"{name} {old} -> {new}\n" for name, old, new, _ in accepted),
        "stderr": "",
        "lock": "\n".join(updated),
    }


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "lock.txt", plan["lock"])
    write(work, "updates.txt", plan["updates"])
    return Setup(argv=[])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    wanted = expected(variant)
    if outcome.exit != wanted["exit"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {wanted['exit']}")
    if outcome.stdout != wanted["stdout"]:
        return Verdict.wrong("standard output differs from the expected lines")
    if outcome.stderr != wanted["stderr"]:
        return Verdict.wrong("standard error differs from the expected lines")
    if wanted["lock"] is None:
        if outcome.after != outcome.before:
            return Verdict.wrong("a refused update changed /work")
        return Verdict.ok()
    if set(outcome.after) != set(outcome.before):
        return Verdict.wrong("files other than the lock file were created or removed")
    for path, info in outcome.before.items():
        if path != "lock.txt" and outcome.after.get(path) != info:
            return Verdict.wrong(f"{path} changed")
    actual = (work / "lock.txt").read_text()
    if actual != wanted["lock"]:
        return Verdict.wrong("the lock file does not hold the expected bytes")
    return Verdict.ok(updates=wanted["stdout"].count("\n"))
