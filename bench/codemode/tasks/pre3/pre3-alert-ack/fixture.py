import datetime
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json

WRITE_MS = 200
LIMIT = 4

# Each alert is (id, severity, raised, outcome); the outcome is "ok" or the failure kind of the call that acts on it.
PLANS = {
    "public": {
        "argv": ["2026-03-10", "7"],
        "alerts": [
            ("a-101", "critical", "2026-02-20", "ok"),
            ("a-102", "minor", "2026-03-03", "ok"),
            ("a-103", "major", "2026-03-02", "ok"),
            ("a-104", "minor", "2026-03-10", "ok"),
            ("a-105", "critical", "2026-03-01", "ok"),
            ("a-106", "Critical", "2026-02-01", "ok"),
            ("a-107", "minor", "2026-01-15", "ok"),
            ("a-108", "major", "2026-03-12", "ok"),
            ("a-109", "major", "2026-02-28", "ok"),
            ("a-110", "critical", "2026-03-02", "ok"),
        ],
    },
    "leap": {
        "argv": ["2028-03-01", "2"],
        "alerts": [
            ("l-1", "major", "2028-02-27", "ok"),
            ("l-2", "critical", "2028-02-28", "ok"),
            ("l-3", "critical", "2028-02-26", "ok"),
            ("l-4", "minor", "2028-02-29", "ok"),
            ("l-5", "major", "2027-12-30", "ok"),
            ("l-6", "minor", "2028-01-01", "ok"),
            ("l-7", "critical", "2027-02-28", "ok"),
            ("l-8", "info", "2028-03-01", "ok"),
        ],
    },
    "failures": {
        "argv": ["2026-11-30", "30"],
        "alerts": [
            ("f-1", "major", "2026-10-01", "Conflict"),
            ("f-2", "critical", "2026-10-31", "ok"),
            ("f-3", "critical", "2026-10-30", "Unavailable"),
            ("f-4", "minor", "2026-09-30", "ok"),
            ("f-5", "critical", "2026-01-01", "ok"),
            ("f-6", "major", "2026-11-01", "ok"),
        ],
    },
    "quiet": {
        "argv": ["2026-05-05", "10"],
        "alerts": [
            ("q-1", "critical", "2026-05-01", "ok"),
            ("q-2", "major", "2026-04-25", "ok"),
            ("q-3", "minor", "2026-06-01", "ok"),
            ("q-4", "info", "2026-05-05", "ok"),
        ],
    },
}


def age(variant: str, raised: str) -> int:
    today = datetime.date.fromisoformat(PLANS[variant]["argv"][0])
    return (today - datetime.date.fromisoformat(raised)).days


def stale(variant: str) -> list[tuple[str, str, str, str]]:
    days = int(PLANS[variant]["argv"][1])
    return [a for a in PLANS[variant]["alerts"] if age(variant, a[2]) > days]


def ticket(alert_id: str) -> str:
    return f"T-{alert_id}"


def expected(variant: str) -> dict:
    acked, escalated, failed = [], [], []
    for alert_id, severity, _, outcome in stale(variant):
        action = "escalate" if severity == "critical" else "ack"
        if outcome != "ok":
            failed.append({"id": alert_id, "action": action, "kind": outcome})
        elif action == "ack":
            acked.append(alert_id)
        else:
            escalated.append({"id": alert_id, "ticket": ticket(alert_id)})
    return {"acked": acked, "escalated": escalated, "failed": failed}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    alerts = plan["alerts"]
    responses = []
    offset = 0
    while True:
        page = [{"id": i, "severity": s, "raised": r} for i, s, r, _ in alerts[offset:offset + LIMIT]]
        responses.append({"capability": "alerts.list", "input": {"offset": offset, "limit": LIMIT}, "results": [{"output": page}]})
        if len(page) < LIMIT:
            break
        offset += LIMIT
    for alert_id, severity, _, outcome in stale(variant):
        escalate = severity == "critical"
        if outcome == "ok":
            output = {"alert": alert_id, "ticket": ticket(alert_id)} if escalate else {"id": alert_id, "state": "acknowledged"}
            result = {"output": output, "delay_ms": WRITE_MS}
        else:
            result = {"error": {"kind": outcome, "message": f"{alert_id}: {outcome}", "performed": False}, "delay_ms": WRITE_MS}
        responses.append({
            "capability": "alerts.escalate" if escalate else "alerts.ack", "input": {"id": alert_id}, "results": [result],
        })
    return Setup(argv=list(plan["argv"]), responses=responses)


def peak_overlap(calls: list[dict]) -> int:
    peak = 0
    for call in calls:
        peak = max(peak, sum(1 for other in calls if other["start_ms"] <= call["start_ms"] < other["end_ms"]))
    return peak


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("an alert was acted on twice")
    reads = calls_to(outcome, "alerts.list")
    writes = calls_to(outcome, "alerts.ack") + calls_to(outcome, "alerts.escalate")
    alerts = PLANS[variant]["alerts"]
    pages = len(alerts) // LIMIT + 1
    if sorted(c["input"]["offset"] for c in reads) != [i * LIMIT for i in range(pages)]:
        return Verdict.wrong("the pages were not each read once")
    wanted = stale(variant)
    done = sorted((c["capability"], c["input"]["id"]) for c in writes)
    due = sorted(("alerts.escalate" if s == "critical" else "alerts.ack", i) for i, s, _, _ in wanted)
    if done != due:
        return Verdict.wrong(f"acted on {done}, expected {due}")
    if writes and reads and min(c["start_ms"] for c in writes) < max(c["start_ms"] for c in reads):
        return Verdict.wrong("an alert was acted on before every page was read")
    peak = peak_overlap(writes)
    if peak > 3:
        return Verdict.wrong(f"{peak} calls were in flight at once, more than 3", peak=peak)
    if len(writes) > 3 and peak < 3:
        return Verdict.wrong(f"only {peak} calls were in flight at once while more were waiting", peak=peak)
    result = expected(variant)
    status = 4 if result["failed"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}", peak=peak)
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem, peak=peak)
    if printed != result:
        return Verdict.wrong("the printed object differs from the expected result", peak=peak)
    return Verdict.ok(peak=peak, writes=len(writes))
