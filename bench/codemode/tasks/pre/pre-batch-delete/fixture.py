from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs

DELETE_MS = 150
LIMIT = 3

# Records are (id, created, hold). A delete answers "ok" or a failure kind.
PLANS = {
    "public": {
        "collection": "tickets", "cutoff": "2026-03-01",
        "records": [
            ("t-17", "2025-11-30", False), ("t-02", "2026-02-28", False), ("t-31", "2026-03-01", False),
            ("t-08", "2024-06-15", True), ("t-44", "2026-03-02", False), ("t-02", "2026-02-28", False),
            ("t-05", "2026-01-09", False), ("t-90", "2025-12-31", False), ("t-61", "2023-01-01", False),
            ("t-12", "2026-02-01", False), ("t-70", "2026-12-24", False), ("t-33", "2025-07-04", False),
        ],
        "answers": {},
    },
    "failures": {
        "collection": "notes", "cutoff": "2026-06-15",
        "records": [
            ("n-b", "2026-06-14", False), ("n-a", "2026-01-01", False), ("n-e", "2026-06-01", False),
            ("n-c", "2026-05-31", False), ("n-d", "2026-02-02", False), ("n-f", "2026-04-04", False),
            ("n-g", "2026-06-15", False), ("n-h", "2025-12-12", False), ("n-i", "2026-03-03", True),
        ],
        "answers": {"n-a": "PermissionDenied", "n-d": "NotFound", "n-f": "Unavailable"},
    },
    "small": {
        "collection": "Drafts", "cutoff": "2027-01-01",
        "records": [
            ("d-b", "2026-12-31", False), ("D-a", "2026-12-30", False), ("d-c", "2027-01-01", False),
            ("d-d", "2027-01-02", False),
        ],
        "answers": {},
    },
    "none": {
        "collection": "tickets", "cutoff": "2020-01-01",
        "records": [("x-1", "2020-01-01", False), ("x-2", "2021-05-05", False), ("x-3", "2019-12-31", True)],
        "answers": {},
    },
    "usage": {
        "collection": "tickets", "cutoff": "2026-13-01",
        "records": [("u-1", "2020-01-01", False)],
        "answers": {},
        "status": 2,
    },
}


def targets(variant: str) -> list[str]:
    plan = PLANS[variant]
    seen: list[str] = []
    for record_id, created, hold in plan["records"]:
        if created < plan["cutoff"] and not hold and record_id not in seen:
            seen.append(record_id)
    return seen


def outcome_for(variant: str, record_id: str) -> str:
    return PLANS[variant]["answers"].get(record_id, "ok")


def expected(variant: str) -> tuple[int, list[str], list[str]]:
    """Exit status, the ids printed to standard output, and the ids whose deletion failed."""
    wanted = targets(variant)
    deleted = sorted((i for i in wanted if outcome_for(variant, i) == "ok"), key=lambda i: i.encode())
    failed = [i for i in wanted if outcome_for(variant, i) != "ok"]
    return (4 if failed else 0), deleted, failed


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    rows = [{"id": i, "created": c, "hold": h} for i, c, h in plan["records"]]
    responses = [{"capability": "records.list", "input": {"collection": plan["collection"]}, "results": [{"output": rows}]}]
    for record_id in {i for i, _, _ in plan["records"]}:
        step = outcome_for(variant, record_id)
        if step == "ok":
            result = {"output": {"id": record_id}, "delay_ms": DELETE_MS}
        else:
            result = {"error": {"kind": step, "message": f"{record_id}: {step}", "performed": False}, "delay_ms": DELETE_MS}
        responses.append({
            "capability": "records.delete", "input": {"collection": plan["collection"], "id": record_id}, "results": [result],
        })
    return Setup(argv=[plan["collection"], plan["cutoff"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    status, deleted, failed = expected(variant)
    status = plan.get("status", status)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    deletes = calls_to(outcome, "records.delete")
    if status == 2:
        if outcome.calls:
            return Verdict.wrong("a usage error still called the service")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        return Verdict.ok()
    if duplicate_writes(outcome):
        return Verdict.wrong("a record was deleted twice")
    asked = sorted(c["input"]["id"] for c in deletes)
    if asked != sorted(targets(variant)):
        return Verdict.wrong(f"deleted {asked}, expected {sorted(targets(variant))}")
    peak = peak_in_flight(deletes)
    if peak > LIMIT:
        return Verdict.wrong(f"{peak} deletes were in flight at once, the limit is {LIMIT}")
    if peak < min(LIMIT, len(deletes)):
        return Verdict.wrong(f"only {peak} deletes were in flight at once; up to {LIMIT} should run together")
    if outcome.stdout.splitlines() != deleted:
        return Verdict.wrong("the printed ids differ from the successfully deleted ids")
    if failed:
        missing = [i for i in failed if i not in outcome.stderr]
        if missing:
            return Verdict.wrong(f"standard error does not name the failed ids {missing}")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    return Verdict.ok(deletes=len(deletes))
