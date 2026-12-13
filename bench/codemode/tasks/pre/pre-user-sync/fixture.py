import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, write

WRITES = ("users.create", "users.enable", "users.disable")
ACTION = {"users.create": "create", "users.enable": "enable", "users.disable": "disable"}

# Service pages are (cursor, next cursor, users); a user is (name, email, enabled).
# Outcomes name the failure kind for a change that fails, by (action, name).
PLANS = {
    "public": {
        "desired": [
            ("ann", "ann@x.io"), ("bob", "bob@new.io"), ("cy", "cy@x.io"), ("fay", "fay@x.io"), ("dee", "dee@x.io"),
        ],
        "pages": [
            (None, "c1", [("ann", "ann@x.io", True), ("bob", "bob@x.io", True), ("cy", "cy@x.io", False)]),
            ("c1", None, [("dee", "dee@x.io", True), ("eli", "eli@x.io", True)]),
        ],
        "failures": {},
    },
    "shifting": {
        "desired": [
            ("Alice", "alice@x.io"), ("alice", "alice2@x.io"), ("carol", "carol@x.io"), ("dave", "dave@x.io"),
            ("ivy", "ivy@x.io"), ("jon", "jon@x.io"),
        ],
        "pages": [
            (None, "s-117", [("Alice", "alice@x.io", True), ("Bob", "bob@x.io", True)]),
            ("s-117", "s-230", []),
            ("s-230", "s-344", [
                ("Bob", "bob@x.io", True), ("carol", "carol@x.io", True), ("dave", "dave@x.io", False),
                ("erin", "erin@x.io", True),
            ]),
            ("s-344", None, [
                ("carol", "carol@x.io", True), ("frank", "frank@x.io", True), ("gina", "gina@x.io", False),
                ("hank", "hank@x.io", True),
            ]),
        ],
        "failures": {
            ("create", "alice"): "Conflict", ("disable", "erin"): "Unavailable", ("create", "jon"): "PermissionDenied",
        },
    },
    "clean": {
        "desired": [("ann", "ann@x.io"), ("bob", "other@x.io")],
        "pages": [(None, None, [("ann", "ann@x.io", True), ("bob", "bob@x.io", True), ("old", "old@x.io", False)])],
        "failures": {},
    },
    "purge": {
        "desired": [],
        "pages": [
            (None, "p-9", [("u1", "u1@x.io", True), ("u2", "u2@x.io", True), ("u3", "u3@x.io", True)]),
            ("p-9", None, [("u4", "u4@x.io", False), ("u5", "u5@x.io", True)]),
        ],
        "failures": {},
    },
}


def listed(variant: str) -> dict[str, tuple[str, bool]]:
    found: dict[str, tuple[str, bool]] = {}
    for _, _, users in PLANS[variant]["pages"]:
        for name, email, enabled in users:
            found.setdefault(name, (email, enabled))
    return found


def changes(variant: str) -> list[tuple[str, str, dict]]:
    """The writes the task requires: (action, name, input)."""
    plan = PLANS[variant]
    have = listed(variant)
    wanted = {name for name, _ in plan["desired"]}
    found = []
    for name, email in plan["desired"]:
        if name not in have:
            found.append(("create", name, {"name": name, "email": email}))
        elif not have[name][1]:
            found.append(("enable", name, {"name": name}))
    for name, (_, enabled) in have.items():
        if enabled and name not in wanted:
            found.append(("disable", name, {"name": name}))
    return found


def expected(variant: str) -> dict:
    failures = PLANS[variant]["failures"]
    report = {"created": [], "enabled": [], "disabled": [], "failed": [], "unchanged": 0}
    names = {"create": "created", "enable": "enabled", "disable": "disabled"}
    touched = 0
    for action, name, _ in changes(variant):
        if action != "create":
            touched += 1
        kind = failures.get((action, name))
        if kind is None:
            report[names[action]].append(name)
        else:
            report["failed"].append({"name": name, "action": action, "kind": kind})
    for key in ("created", "enabled", "disabled"):
        report[key].sort(key=lambda n: n.encode())
    report["failed"].sort(key=lambda f: f["name"].encode())
    report["unchanged"] = len(listed(variant)) - touched
    return report


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "users.json", json.dumps([{"name": n, "email": e} for n, e in plan["desired"]], indent=2) + "\n")
    responses = []
    for cursor, following, users in plan["pages"]:
        page = {"users": [{"name": n, "email": e, "enabled": on} for n, e, on in users], "next": following}
        responses.append({"capability": "users.page", "input": {"cursor": cursor}, "results": [{"output": page}]})
    have = listed(variant)
    for action, name, payload in changes(variant):
        kind = plan["failures"].get((action, name))
        if kind is None:
            email = payload.get("email", have.get(name, ("", True))[0])
            result = {"output": {"name": name, "email": email, "enabled": action != "disable"}}
        else:
            result = {"error": {"kind": kind, "message": f"{action} {name}: {kind.lower()}"}}
        responses.append({"capability": f"users.{action}", "input": payload, "results": [result]})
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    wanted = expected(variant)
    status = 4 if wanted["failed"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if duplicate_writes(outcome):
        return Verdict.wrong(f"{len(duplicate_writes(outcome))} writes repeated a change that was already made")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    cursors = {str(cursor) for cursor, _, _ in plan["pages"]}
    asked = {str(c["input"]["cursor"]) for c in calls_to(outcome, "users.page")}
    if cursors - asked:
        return Verdict.wrong(f"{len(cursors - asked)} pages were never read")
    made = sorted(
        (ACTION[c["capability"]], json.dumps(c["input"], sort_keys=True)) for c in outcome.calls if c["capability"] in WRITES
    )
    required = sorted((action, json.dumps(payload, sort_keys=True)) for action, _, payload in changes(variant))
    if made != required:
        extra = [m for m in made if m not in required]
        missing = [r for r in required if r not in made]
        return Verdict.wrong(f"changes differ from the required ones; unexpected {extra[:4]}, missing {missing[:4]}")
    report, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if report != wanted:
        return Verdict.wrong("the printed summary differs from the expected one")
    return Verdict.ok(changes=len(made))
