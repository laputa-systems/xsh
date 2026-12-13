import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, rejected_inputs, tree_effects, write

FLAGS = "flags.json"

# Rows are (name, version, enabled, percent, archived), in the order the service returns them.
ROWS = [
    ("checkout-v2", 2, True, 10, False),
    ("dark-mode", 5, True, 100, False),
    ("legacy-search", 2, True, 100, False),
    ("checkout-v2", 3, True, 25, False),
    ("beta_ui", 2, True, 5, False),
    ("Beta_ui", 1, False, 0, False),
    ("legacy-search", 4, True, 100, True),
    ("zeta", 1, False, 0, False),
    ("checkout-v2", 1, False, 0, False),
    ("beta-ui", 1, True, 50, False),
    ("sunset", 3, False, 0, True),
    ("sunset", 2, True, 40, False),
    ("sunset", 1, True, 40, False),
    ("a1", 1, True, 1, False),
]

OLD = {"dark-mode": {"enabled": False, "percent": 0}, "checkout-v2": {"enabled": True, "percent": 10}}

VARIANTS = {
    "public": {"environment": "staging", "existing": None, "fails": False},
    "unchanged": {"environment": "prod", "existing": "canonical", "fails": False},
    "reformat": {"environment": "prod", "existing": "pretty", "fails": False},
    "down": {"environment": "prod", "existing": "old", "fails": True},
}


def wanted() -> dict:
    latest: dict[str, tuple] = {}
    for row in ROWS:
        if row[0] not in latest or row[1] > latest[row[0]][1]:
            latest[row[0]] = row
    return {n: {"enabled": r[2], "percent": r[3]} for n, r in latest.items() if not r[4]}


def canonical(data: dict) -> str:
    return json.dumps(data, sort_keys=True, separators=(",", ":")) + "\n"


def existing_text(kind: str | None) -> str | None:
    if kind == "canonical":
        return canonical(wanted())
    if kind == "pretty":
        return json.dumps(wanted(), sort_keys=True, indent=2) + "\n"
    if kind == "old":
        return canonical(OLD)
    return None


def witness(work: Path) -> Path:
    return work.parent / "flags.json.witness"


def setup(variant: str, work: Path) -> Setup:
    spec = VARIANTS[variant]
    text = existing_text(spec["existing"])
    if text is not None:
        write(work, FLAGS, text)
        witness(work).unlink(missing_ok=True)
        witness(work).hardlink_to(work / FLAGS)
    if spec["fails"]:
        result = {"error": {"kind": "Unavailable", "message": "flag store unavailable", "performed": False}}
    else:
        rows = [{"name": n, "version": v, "enabled": e, "percent": p, "archived": a} for n, v, e, p, a in ROWS]
        result = {"output": rows}
    responses = [{"capability": "flags.list", "input": {"environment": spec["environment"]}, "results": [result]}]
    return Setup(argv=[spec["environment"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    spec = VARIANTS[variant]
    status = 4 if spec["fails"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    calls = calls_to(outcome, "flags.list")
    if len(calls) != 1:
        return Verdict.wrong(f"flags_list was called {len(calls)} times, expected once")
    before_text = existing_text(spec["existing"])
    effects = tree_effects(outcome.before, outcome.after)
    if status == 4:
        if not outcome.stderr.strip():
            return Verdict.wrong("a failed lookup printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a failed lookup printed to standard output")
        if outcome.after != outcome.before:
            return Verdict.wrong("flags.json was touched although the lookup failed")
        return Verdict.ok()
    new_text = canonical(wanted())
    if (work / FLAGS).read_bytes().decode() != new_text:
        return Verdict.wrong("flags.json does not hold the expected text")
    if effects["created"] not in ([], [FLAGS]) or effects["deleted"]:
        return Verdict.wrong(f"unexpected files in /work: {effects}")
    if before_text == new_text:
        if outcome.stdout.strip() != "unchanged":
            return Verdict.wrong(f"printed {outcome.stdout.strip()[:40]!r}, expected 'unchanged'")
        before, after = outcome.before[FLAGS], outcome.after[FLAGS]
        if (before["inode"], before["mtime_ns"]) != (after["inode"], after["mtime_ns"]):
            return Verdict.wrong("flags.json was rewritten although nothing changed")
        return Verdict.ok(changed=False)
    if outcome.stdout.strip() != "changed":
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:40]!r}, expected 'changed'")
    if before_text is not None and witness(work).read_text() != before_text:
        return Verdict.wrong("flags.json was rewritten in place instead of renamed over")
    return Verdict.ok(changed=True)
