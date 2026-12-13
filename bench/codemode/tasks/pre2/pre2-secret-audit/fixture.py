import json
from datetime import date, timedelta
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, tree_effects

REPORT = "report.json"

# A secret is (name, owner, expires or None). "pages" lists the rows of each page in order.
PLANS = {
    "public": {
        "argv": ["--today", "2026-03-10"],
        "today": "2026-03-10",
        "days": 14,
        "pages": [
            [("db-password", "dba", "2026-03-09"), ("api-key", "platform", "2026-03-24"), ("tls-key", "sec", None)],
            [("api-key", "platform", "2026-03-24"), ("cdn-token", "web", "2026-03-10"),
             ("smtp-pass", "ops", "2026-03-25"), ("backup-key", "dba", "2025-12-31")],
            [],
            [("deploy-key", "platform", "2026-03-24"), ("ci-token", "ci", "2026-04-01")],
        ],
        "notify": {},
    },
    "failures": {
        "argv": ["--days", "20", "--today", "2028-02-15"],
        "today": "2028-02-15",
        "days": 20,
        "pages": [
            [("Zeta", "o1", "2028-03-06"), ("alpha", "o2", "2028-02-29"), ("mid", "o3", "2028-03-07")],
            [("beta", "o1", "2028-02-14"), ("gamma", "o4", "2028-02-29"), ("Zeta", "o1", "2028-03-06"),
             ("none-set", "o5", None), ("Alpha", "o6", "2028-02-29")],
        ],
        "notify": {"alpha": "Unavailable", "Zeta": "Timeout"},
    },
    "wrap": {
        "argv": ["--days", "366", "--today", "2027-01-01"],
        "today": "2027-01-01",
        "days": 366,
        "pages": [
            [("a", "x", "2028-01-02"), ("b", "x", "2028-01-03"), ("c", "y", "2026-12-31"),
             ("d", "y", "2027-12-31"), ("e", "z", None)],
        ],
        "notify": {},
    },
    "outage": {
        "argv": ["--today", "2026-03-10"],
        "today": "2026-03-10",
        "days": 14,
        "pages": [
            [("db-password", "dba", "2026-03-09")],
            [("api-key", "platform", "2026-03-24")],
        ],
        "notify": {},
        "page_error": (1, "Unavailable"),
    },
    "usage": {
        "argv": ["--today", "2026-02-30"],
        "today": None,
        "days": 14,
        "pages": [],
        "notify": {},
    },
}


def cursor(index: int) -> str | None:
    return None if index == 0 else f"cur-{index * 7919 % 1000:03d}-{index}"


def flagged(variant: str) -> list[dict]:
    plan = PLANS[variant]
    today = date.fromisoformat(plan["today"])
    limit = today + timedelta(days=plan["days"])
    seen: dict[str, tuple[str, str, str | None]] = {}
    for page in plan["pages"]:
        for name, owner, expires in page:
            seen.setdefault(name, (name, owner, expires))
    rows = []
    for name, owner, expires in seen.values():
        if expires is None or date.fromisoformat(expires) > limit:
            continue
        status = "expired" if date.fromisoformat(expires) < today else "expiring"
        rows.append({"name": name, "owner": owner, "expires": expires, "status": status,
                     "notified": plan["notify"].get(name) is None})
    return sorted(rows, key=lambda r: (r["expires"], r["name"].encode()))


def text(row: dict) -> str:
    return f"{row['name']}: {row['status']} {row['expires']}"


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    responses = []
    failing = plan.get("page_error")
    for index, rows in enumerate(plan["pages"]):
        if failing is not None and index == failing[0]:
            result = {"error": {"kind": failing[1], "message": "the vault is unavailable"}}
        else:
            following = cursor(index + 1) if index + 1 < len(plan["pages"]) else None
            output = {"secrets": [{"name": n, "owner": o, "expires": e} for n, o, e in rows], "next": following}
            result = {"output": output}
        responses.append({"capability": "secrets.page", "input": {"cursor": cursor(index)}, "results": [result]})
        if failing is not None and index == failing[0]:
            break
    if "page_error" not in plan and plan["today"] is not None:
        for row in flagged(variant):
            kind = plan["notify"].get(row["name"])
            result = (
                {"output": {"id": f"n-{row['name']}"}, "delay_ms": 20} if kind is None
                else {"error": {"kind": kind, "message": f"notifier said {kind}"}, "delay_ms": 20}
            )
            responses.append({
                "capability": "notify.send", "input": {"channel": row["owner"], "text": text(row)}, "results": [result],
            })
    return Setup(argv=list(plan["argv"]), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    effects = tree_effects(outcome.before, outcome.after)
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a notification was sent again")
    sends = sorted(calls_to(outcome, "notify.send"), key=lambda c: c["seq"])
    if variant == "usage":
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.calls:
            return Verdict.wrong("a usage error called the service")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message on standard error")
        if outcome.after != outcome.before:
            return Verdict.wrong(f"a usage error changed files: {effects}")
        return Verdict.ok()
    if variant == "outage":
        if outcome.exit != 5:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 5")
        if sends:
            return Verdict.wrong("a notification was sent although the listing failed")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if plan["page_error"][1] not in outcome.stderr:
            return Verdict.wrong("the failure kind is not on standard error")
        if outcome.after != outcome.before:
            return Verdict.wrong(f"files changed although the listing failed: {effects}")
        return Verdict.ok()
    asked = {str(c["input"]["cursor"]) for c in calls_to(outcome, "secrets.page")}
    wanted_cursors = {str(cursor(i)) for i in range(len(plan["pages"]))}
    if asked != wanted_cursors:
        return Verdict.wrong(f"pages read: {sorted(asked)}, expected {sorted(wanted_cursors)}")
    rows = flagged(variant)
    status = 0 if all(r["notified"] for r in rows) else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    sent = [(c["input"]["channel"], c["input"]["text"]) for c in sends]
    if sent != [(r["owner"], text(r)) for r in rows]:
        return Verdict.wrong(f"notifications were {sent}, expected one per flagged secret in report order")
    if peak_in_flight(sends) > 1:
        return Verdict.wrong("notifications were not sent one at a time")
    if effects["created"] != [REPORT] or effects["deleted"] or effects["modified"]:
        return Verdict.wrong(f"unexpected file changes: {effects}")
    try:
        report = json.loads((work / REPORT).read_text())
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        return Verdict.wrong(f"the report is not JSON: {error}")
    if report != {"today": plan["today"], "days": plan["days"], "flagged": rows}:
        return Verdict.wrong("the report differs from the expected one")
    return Verdict.ok(flagged=len(rows))
