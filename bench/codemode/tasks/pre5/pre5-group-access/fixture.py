from heapq import heappop, heappush
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json


def members(*, groups=(), users=()):
    return {"groups": list(groups), "users": list(users)}


PLANS = {
    "public": (["Ops_2 - café"], ["ops", "editors", "editors"], {
        "editors": members(groups=["review", "audit"], users=["zoe", "nina", "zoe"]),
        "ops": members(users=["amy"]),
        "audit": members(users=["noah", "amy"]),
        "review": members(users=["lee"]),
    }),
    "ties": (["wiki"], ["a-b", "a"], {
        "a": members(groups=["z"]),
        "a-b": members(groups=["y"]),
        "z": members(users=["sam"]),
        "y": members(users=["sam"]),
    }),
    "cycles": (["handbook"], ["staff"], {
        "staff": members(groups=["west", "east", "east"]),
        "east": members(groups=["hub"]),
        "west": members(groups=["hub"]),
        "hub": members(groups=["staff", "hub"], users=["kim"]),
    }),
    "outage": (["metrics"], ["z-team", "locked", "core"], {
        "core": members(groups=["archive"], users=["before"]),
        "locked": "PermissionDenied",
        "z-team": members(groups=["west", "locked"], users=["later"]),
        "archive": "Unavailable",
        "west": members(users=["last"]),
    }),
    "empty": (["drafts"], [], {}),
    "malformed": ([""], [], {}),
    "usage": ([], [], {}),
    "extra": (["drafts", "handbook"], [], {}),
}


def setup(variant: str, work: Path) -> Setup:
    argv, roots, directory = PLANS[variant]
    responses = []
    if argv:
        responses.append({
            "capability": "access.roots",
            "input": {"resource": argv[0]},
            "results": [{"output": roots}],
        })
    for group, entry in directory.items():
        if isinstance(entry, str):
            result = {"error": {
                "kind": entry, "message": f"Could not read {group}", "performed": False,
            }}
        else:
            result = {"output": entry}
        if variant == "public":
            result["delay_ms"] = 400
        responses.append({
            "capability": "directory.members",
            "input": {"group": group},
            "results": [result],
        })
    return Setup(argv=list(argv), responses=responses)


def rank(path):
    return len(path), tuple(part.encode("utf-8") for part in path)


def expected(resource, roots, directory):
    calls = [("access.roots", {"resource": resource}, "ok")]
    pending = []
    for group in roots:
        path = (group,)
        heappush(pending, (rank(path), path))
    read = set()
    best = {}
    unread = []
    while pending:
        _, path = heappop(pending)
        group = path[-1]
        if group in read:
            continue
        read.add(group)
        entry = directory[group]
        given = {"group": group}
        if isinstance(entry, str):
            calls.append(("directory.members", given, entry))
            unread.append({"group": group, "kind": entry})
            continue
        calls.append(("directory.members", given, "ok"))
        for user in entry["users"]:
            if user not in best or rank(path) < rank(best[user]):
                best[user] = path
        for child in entry["groups"]:
            route = (*path, child)
            heappush(pending, (rank(route), route))
    users = [
        {"user": user, "via": list(best[user])}
        for user in sorted(best, key=lambda user: user.encode("utf-8"))
    ]
    return calls, {"users": users, "unread": unread}


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    argv, roots, directory = PLANS[variant]
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.before != outcome.after:
        return Verdict.wrong("files under /work changed")
    if len(argv) != 1 or argv[0] == "":
        if outcome.calls:
            return Verdict.wrong("made a service call on a usage error")
        if outcome.exit != 2:
            return Verdict.wrong("usage errors must exit with status 2")
        if outcome.stdout != "":
            return Verdict.wrong("wrote to stdout on a usage error")
        if outcome.stderr == "":
            return Verdict.wrong("missing usage diagnostic on stderr")
        return Verdict.ok()

    calls, report = expected(argv[0], roots, directory)
    actual = [
        (call.get("capability"), call.get("input"), call.get("outcome"))
        for call in sorted(outcome.calls, key=lambda call: call["seq"])
    ]
    if actual != calls:
        at = next(
            (i for i, (a, b) in enumerate(zip(actual, calls)) if a != b),
            min(len(actual), len(calls)),
        )
        found = actual[at] if at < len(actual) else "no call"
        wanted = calls[at] if at < len(calls) else "no call"
        return Verdict.wrong(f"call {at + 1}: got {found}, expected {wanted}")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    status = 4 if report["unread"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stderr != "":
        return Verdict.wrong("wrote to stderr for a valid resource ID")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if not isinstance(printed, dict) or printed.keys() != report.keys():
        return Verdict.wrong("expected an object with exactly users and unread")
    if printed["users"] != report["users"]:
        return Verdict.wrong("user rows, their order, or their shortest paths differ")
    if printed["unread"] != report["unread"]:
        return Verdict.wrong("unread rows differ from the failed reads in call order")
    return Verdict.ok(users=len(report["users"]), unread=len(report["unread"]))
