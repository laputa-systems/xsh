import json
import re
from pathlib import Path

from fixtures import (
    Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, tree_effects, write,
)

NAME = re.compile(r"[a-z][a-z0-9_-]{0,31}")
LONG = "x" * 33
EXACT = "y" + "z" * 31

# secrets: the lines of secrets.txt (final: whether the file ends with a newline); versions: the old versions.json
# or None for none; rotations: what the service answers per valid name, a new version or a failure kind.
PLANS = {
    "public": {
        "secrets": ["# production secrets", "db-password", "", "  api-key", "new-token", "# end"],
        "final": True,
        "versions": {"db-password": 3, "api-key": 7, "legacy": 1},
        "rotations": {"db-password": 12, "api-key": 8, "new-token": 1},
    },
    "partial": {
        "secrets": [
            "# rotation batch", "db-password", "  api-key\t", "Bad_Name", "web-hook", "", "api-key", "ci_token",
            "9lives", "# trailing comment", "UPPER", "new-token", LONG, EXACT, "db-password",
        ],
        "final": True,
        "versions": {"db-password": 3, "api-key": 7, "legacy": 1},
        "rotations": {
            "db-password": 5, "api-key": "Timeout", "web-hook": "PermissionDenied", "ci_token": 2, "new-token": 1,
            EXACT: 40,
        },
    },
    "all-fail": {
        "secrets": ["alpha-key", "beta-key", "BAD"],
        "final": True,
        "versions": {"alpha-key": 2, "beta-key": 9},
        "rotations": {"alpha-key": "Failed", "beta-key": "Unavailable"},
    },
    "fresh": {
        "secrets": ["one", "two", " three "],
        "final": False,
        "versions": None,
        "rotations": {"one": 1, "two": 1, "three": 4},
    },
    "missing": {
        "secrets": None,
        "final": True,
        "versions": {"keep-me": 6},
        "rotations": {},
    },
}


def names(plan: dict) -> list[str]:
    found: list[str] = []
    for line in plan["secrets"] or []:
        name = line.strip(" \t")
        if name and not name.startswith("#") and name not in found:
            found.append(name)
    return found


def expected(variant: str) -> tuple[int, list[str], dict | None]:
    plan = PLANS[variant]
    if plan["secrets"] is None:
        return 2, [], plan["versions"]
    lines, merged, failed = [], dict(plan["versions"] or {}), False
    changed = False
    for name in names(plan):
        if not NAME.fullmatch(name):
            lines.append(f"failed {name} InvalidName")
            failed = True
            continue
        result = plan["rotations"][name]
        if isinstance(result, str):
            lines.append(f"failed {name} {result}")
            failed = True
        else:
            lines.append(f"rotated {name} {result}")
            merged[name] = result
            changed = True
    return (4 if failed else 0), lines, (merged if changed else plan["versions"])


def witness(work: Path) -> Path:
    return work.parent / "versions.json.witness"


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    if plan["secrets"] is not None:
        text = "\n".join(plan["secrets"]) + ("\n" if plan["final"] else "")
        write(work, "secrets.txt", text)
    if plan["versions"] is not None:
        write(work, "versions.json", json.dumps(plan["versions"], indent=2) + "\n")
        witness(work).hardlink_to(work / "versions.json")
    responses = []
    for name, result in plan["rotations"].items():
        outcome = (
            {"error": {"kind": result, "message": f"vault said {result}"}} if isinstance(result, str)
            else {"output": {"name": name, "version": result}}
        )
        responses.append({"capability": "secrets.rotate", "input": {"name": name}, "results": [outcome]})
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    status, lines, versions = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if duplicate_writes(outcome):
        return Verdict.wrong("a secret was rotated more than once")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    asked = sorted(c["input"]["name"] for c in calls_to(outcome, "secrets.rotate"))
    if asked != sorted(plan["rotations"]):
        return Verdict.wrong(f"rotated {asked}, expected {sorted(plan['rotations'])}")
    effects = tree_effects(outcome.before, outcome.after)
    if effects["deleted"] or effects["created"] != (["versions.json"] if plan["versions"] is None and versions else []):
        return Verdict.wrong(f"unexpected file changes: {effects}")
    if "secrets.txt" in effects["modified"] or "secrets.txt" in effects["rewritten_same_content"]:
        return Verdict.wrong("secrets.txt was changed")
    if status == 2:
        if outcome.stdout.strip():
            return Verdict.wrong("something was printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message was printed to standard error")
    elif outcome.stdout.splitlines() != lines:
        return Verdict.wrong(f"printed {outcome.stdout.splitlines()}, expected {lines}")
    path = work / "versions.json"
    if versions is None:
        if path.exists():
            return Verdict.wrong("versions.json was created although nothing was rotated")
        return Verdict.ok(rotations=len(asked))
    try:
        found = json.loads(path.read_text())
    except (OSError, json.JSONDecodeError) as error:
        return Verdict.wrong(f"versions.json is not JSON: {error}")
    if found != versions or any(isinstance(v, bool) or not isinstance(v, int) for v in found.values()):
        return Verdict.wrong("versions.json differs from the expected versions")
    if plan["versions"] is not None:
        before, after = outcome.before["versions.json"], outcome.after["versions.json"]
        if versions == plan["versions"]:
            if (before["inode"], before["mtime_ns"]) != (after["inode"], after["mtime_ns"]):
                return Verdict.wrong("versions.json was rewritten although no rotation succeeded")
        elif json.loads(witness(work).read_text()) != plan["versions"]:
            return Verdict.wrong("versions.json was rewritten in place instead of renamed over")
    return Verdict.ok(rotations=len(asked))
