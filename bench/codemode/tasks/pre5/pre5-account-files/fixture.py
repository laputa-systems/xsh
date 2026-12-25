import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

PASSWD = (
    "# local users\n"
    "root:x:0:0:root:/root:/bin/sh\n"
    "build:x:04101:4102:Opérateur  :/var/lib/build:/bin/sh"
)
GROUP = "# local groups\nroot:x:0:\nmetrics:x:04100:\nbuilders:x:4103:\n\n"
NAME = re.compile(r"[a-z][a-z0-9_-]*")

PLANS = {
    "public": {"wanted": "zeta_2\n\nroot\napi-cache\nbuild\nzeta_2"},
    "line-endings": {
        "passwd": PASSWD + "\n",
        "group": GROUP.rstrip("\n"),
        "wanted": "audit\n",
    },
    "group-conflict": {
        "group": GROUP + "mail:x:8:\n",
        "wanted": "audit\nmail\nworker\n",
    },
    "exhausted": {
        "group": GROUP + "backup:x:4104:\n",
        "wanted": "audit\nworker\n",
    },
    "malformed": {
        "group": GROUP + "mail:x:8:\n",
        "wanted": "audit\nmail\n worker\n",
    },
    "all-existing": {"wanted": "build\nroot\n"},
    "fresh": {"passwd": "", "group": "", "wanted": "telemetry"},
    "usage": {"wanted": "audit\n", "argv": ["--help"]},
}


def inputs(variant: str) -> tuple[str, str, str, list[str]]:
    plan = PLANS[variant]
    return (
        plan.get("passwd", PASSWD),
        plan.get("group", GROUP),
        plan["wanted"],
        plan.get("argv", []),
    )


def setup(variant: str, work: Path) -> Setup:
    passwd, group, wanted, argv = inputs(variant)
    write(work, "passwd", passwd, mode=0o640)
    write(work, "group", group, mode=0o644)
    write(work, "wanted.txt", wanted)
    write(work, "README", "Local service accounts.\n")
    return Setup(argv=list(argv))


def records(text: str) -> list[list[str]]:
    return [line.split(":") for line in text.split("\n") if line and not line.startswith("#")]


def extend(original: str, lines: list[str]) -> bytes:
    separator = "\n" if original and not original.endswith("\n") else ""
    return (original + separator + "\n".join(lines) + "\n").encode("utf-8")


def expected(variant: str) -> tuple[int, list[dict], dict[str, bytes]]:
    passwd, group, wanted, argv = inputs(variant)
    names = {line for line in wanted.split("\n") if line}
    if argv or any(NAME.fullmatch(name) is None for name in names):
        return 2, [], {}

    users, groups = records(passwd), records(group)
    new_names = names - {row[0] for row in users}
    group_names = {row[0] for row in groups}
    used = {int(row[2]) for row in users + groups}
    free = [number for number in range(4100, 4105) if number not in used]
    if new_names & group_names or len(new_names) > len(free):
        return 4, [], {}
    if not new_names:
        return 0, [], {}

    assigned = list(zip(sorted(new_names, key=str.encode), free))
    rows = [{"name": name, "uid": number, "gid": number} for name, number in assigned]
    return 0, rows, {
        "passwd": extend(passwd, [
            f"{name}:x:{number}:{number}::/nonexistent:/usr/sbin/nologin"
            for name, number in assigned
        ]),
        "group": extend(group, [f"{name}:x:{number}:" for name, number in assigned]),
    }


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, rows, changed = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("program timed out")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if status:
        if outcome.stdout != "":
            return Verdict.wrong("expected empty stdout on failure")
        if outcome.stderr == "":
            return Verdict.wrong("expected a diagnostic on stderr")
    else:
        if outcome.stderr != "":
            return Verdict.wrong("expected empty stderr on success")
        try:
            actual = json.loads(outcome.stdout)
        except (ValueError, RecursionError):
            return Verdict.wrong("stdout is not one JSON document")
        if actual != rows:
            return Verdict.wrong("stdout has the wrong additions, IDs, or order")

    if outcome.after.keys() != outcome.before.keys():
        return Verdict.wrong("a path was created or removed")
    for path, before in outcome.before.items():
        after = outcome.after[path]
        if path not in changed:
            if after != before:
                return Verdict.wrong(f"{path} should be unchanged")
            continue
        if after["kind"] != "file":
            return Verdict.wrong(f"{path} is no longer a regular file")
        if before["mode"] != after["mode"]:
            return Verdict.wrong(f"{path} permissions changed")
        if (work / path).read_bytes() != changed[path]:
            return Verdict.wrong(f"{path} has incorrect bytes")
    return Verdict.ok()
