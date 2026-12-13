import json
from datetime import datetime, timezone
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs

STAMP = "%Y-%m-%dT%H:%M:%SZ"

# A ticket is (id, state, opened_at, escalated); a page is a list of tickets. FAILS maps a ticket id to the
# failure kind its escalation answers with.
PLANS = {
    "public": {
        "args": ["2026-12-12T12:00:00Z", "24"],
        "pages": [
            [("t-101", "open", "2026-12-10T08:00:00Z", False), ("t-102", "open", "2026-12-12T09:30:00Z", False),
             ("t-103", "closed", "2026-12-01T00:00:00Z", False)],
            [("t-104", "open", "2026-12-11T11:59:59Z", False), ("t-101", "open", "2026-12-10T08:00:00Z", False),
             ("t-105", "open", "2026-12-09T10:00:00Z", True)],
            [("t-106", "pending", "2026-12-01T00:00:00Z", False), ("t-107", "open", "2026-12-11T12:00:00Z", False),
             ("t-104", "open", "2026-12-11T11:59:59Z", False), ("t-109", "Open", "2026-11-01T00:00:00Z", False),
             ("t-110", "open", "2026-11-30T23:00:00Z", False)],
        ],
        "fails": {},
    },
    "boundary": {
        "args": ["2028-03-01T00:30:00Z", "48"],
        "pages": [
            [("b-1", "open", "2028-02-28T00:30:00Z", False), ("b-2", "open", "2028-02-28T00:29:59Z", False),
             ("b-3", "open", "2028-02-29T23:59:59Z", False), ("b-4", "open", "2027-12-31T23:59:59Z", False)],
            [("b-5", "open", "2028-03-01T00:30:01Z", False), ("b-6", "open", "2028-03-02T10:00:00Z", False),
             ("b-7", "open", "2028-02-27T23:00:00Z", False), ("b-8", "open", "2028-01-31T00:30:00Z", False)],
        ],
        "fails": {},
    },
    "failures": {
        "args": ["2026-06-30T23:59:59Z", "6"],
        "pages": [
            [("f-1", "open", "2026-06-30T10:00:00Z", False), ("f-2", "open", "2026-06-29T10:00:00Z", False),
             ("f-3", "open", "2026-06-30T17:59:59Z", False)],
            [("f-4", "open", "2026-05-01T00:00:00Z", False), ("f-2", "open", "2026-06-29T10:00:00Z", False),
             ("f-5", "open", "2026-06-20T00:00:00Z", False)],
            [("f-6", "open", "2026-06-30T18:00:00Z", False), ("f-7", "open", "2026-06-01T06:30:00Z", False)],
        ],
        "fails": {"f-2": "PermissionDenied", "f-4": "Conflict", "f-5": "Unavailable"},
    },
    "idle": {
        "args": ["2026-01-01T00:00:00Z", "100"],
        "pages": [
            [("i-1", "open", "2025-12-31T00:00:00Z", False), ("i-2", "closed", "2025-01-01T00:00:00Z", False)],
            [],
            [("i-3", "open", "2025-06-01T00:00:00Z", True), ("i-1", "open", "2025-12-31T00:00:00Z", False)],
        ],
        "fails": {},
    },
    "usage": {
        "args": ["2026-12-12T12:00:00Z", "0"],
        "pages": [[("u-1", "open", "2020-01-01T00:00:00Z", False)]],
        "fails": {},
        "usage": True,
    },
}


def cursor(variant: str, index: int) -> str:
    return f"{variant[:2]}-{index * 6151 % 997:03d}-{index}"


def parse(text: str) -> datetime:
    return datetime.strptime(text, STAMP).replace(tzinfo=timezone.utc)


def distinct(variant: str) -> list[tuple]:
    seen: dict[str, tuple] = {}
    for page in PLANS[variant]["pages"]:
        for ticket in page:
            seen.setdefault(ticket[0], ticket)
    return list(seen.values())


def targets(variant: str) -> list[str]:
    now, hours = parse(PLANS[variant]["args"][0]), int(PLANS[variant]["args"][1])
    return [
        ticket_id for ticket_id, state, opened, escalated in distinct(variant)
        if state == "open" and not escalated and (now - parse(opened)).total_seconds() > hours * 3600
    ]


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    wanted = targets(variant)
    return {
        "seen": len(distinct(variant)),
        "escalated": [i for i in wanted if i not in plan["fails"]],
        "failed": [{"id": i, "kind": plan["fails"][i]} for i in wanted if i in plan["fails"]],
    }


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    pages = plan["pages"]
    responses = []
    for index, tickets in enumerate(pages):
        following = cursor(variant, index + 1) if index + 1 < len(pages) else None
        responses.append({
            "capability": "tickets.page", "input": {"cursor": None if index == 0 else cursor(variant, index)},
            "results": [{"output": {
                "tickets": [{"id": i, "state": s, "opened_at": o, "escalated": e} for i, s, o, e in tickets],
                "next": following,
            }}],
        })
    for ticket_id in targets(variant):
        kind = plan["fails"].get(ticket_id)
        result = (
            {"error": {"kind": kind, "message": f"{ticket_id}: {kind}", "performed": False}} if kind
            else {"output": {"id": ticket_id, "level": 2}}
        )
        responses.append({"capability": "tickets.escalate", "input": {"id": ticket_id}, "results": [result]})
    return Setup(argv=list(plan["args"]), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if plan.get("usage"):
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.calls:
            return Verdict.wrong("a usage error still called the service")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        return Verdict.ok()
    want = expected(variant)
    status = 4 if want["failed"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a ticket was escalated twice")
    asked = sorted(c["input"]["id"] for c in calls_to(outcome, "tickets.escalate"))
    if asked != sorted(targets(variant)):
        return Verdict.wrong(f"escalated {asked}, expected {sorted(targets(variant))}")
    wanted_cursors = {str(None if i == 0 else cursor(variant, i)) for i in range(len(plan["pages"]))}
    read = {str(c["input"]["cursor"]) for c in calls_to(outcome, "tickets.page")}
    if wanted_cursors - read:
        return Verdict.wrong(f"{len(wanted_cursors - read)} pages were never read")
    try:
        printed = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"stdout is not one JSON document: {error.msg}")
    if printed != want:
        return Verdict.wrong("the printed summary differs from the expected result")
    return Verdict.ok(escalations=len(asked))
