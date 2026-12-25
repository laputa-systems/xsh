import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, write

REPORT = "restore-report.json"
MAX_CREATED = 2**53 - 1

# A job plan is either a start error kind or a list of poll states/error kinds.
PLANS = {
    "public": (
        [
            ("warehouse", "nightly-9", 9, True),
            ("ledger", "full-a", MAX_CREATED, True),
            ("Billing", "baseline", 0, True),
            ("scratch", "uploading", 20, False),
            ("warehouse", "uploading", 19, False),
            ("ledger", "full-Z", MAX_CREATED, True),
            ("warehouse", "nightly-18", 18, True),
        ],
        {
            ("Billing", "baseline"): ["passed"],
            ("ledger", "full-Z"): ["passed"],
            ("ledger", "full-a"): ["passed"],
            ("warehouse", "nightly-18"): ["running", "passed"],
            ("warehouse", "nightly-9"): ["passed"],
            ("warehouse", "uploading"): ["passed"],
        },
    ),
    "start-failure": (
        [
            ("search", "nightly", 10, True),
            ("audit", "nightly", 10, True),
            ("billing", "nightly", 10, True),
            ("billing", "previous", 9, True),
        ],
        {
            ("audit", "nightly"): ["passed"],
            ("billing", "nightly"): "Unavailable",
            ("billing", "previous"): ["passed"],
            ("search", "nightly"): ["passed"],
        },
    ),
    "poll-failure": (
        [(db, "nightly", 10, True) for db in ("search", "audit", "catalog")],
        {
            ("audit", "nightly"): ["passed"],
            ("catalog", "nightly"): ["running", "Failed"],
            ("search", "nightly"): ["passed"],
        },
    ),
    "budget": (
        [("assets", "nightly", 10, True), ("orders", "nightly", 10, True)],
        {
            ("assets", "nightly"): ["running", "running", "running", "passed"],
            ("orders", "nightly"): ["running", "running", "passed"],
        },
    ),
    "malformed-json": ([], {}),
    "malformed-record": (
        [("audit", "nightly", 10, True), ("audit", "previous", 9, "false")],
        {("audit", "nightly"): ["passed"]},
    ),
    "empty": ([], {}),
    "usage": ([], {}),
}


def job_id(database: str, backup: str) -> str:
    return f"job:{database}:{backup}"


def error_result(kind: str, performed: bool = False) -> dict:
    return {"error": {"kind": kind, "message": f"Restore service: {kind}", "performed": performed}}


def setup(variant: str, work: Path) -> Setup:
    records, jobs = PLANS[variant]
    catalog = [dict(database=db, backup=b, created=t, complete=c) for db, b, t, c in records]
    if variant == "public":
        catalog[-1]["storage"] = "offsite"
    text = json.dumps(catalog)
    if variant == "malformed-json":
        text = '[{"database":"audit","backup":"nightly","created":10,"complete":true}'
    write(work, "catalog.json", text + "\n")
    write(work, REPORT, '{"results":[]}\n')
    write(work, "operator-notes.txt", "Restore tests use isolated instances.\n")

    responses = []
    for (database, backup), events in jobs.items():
        job = job_id(database, backup)
        start = (
            error_result(events, performed=True)
            if isinstance(events, str) else {"output": {"job": job}}
        )
        responses.append({
            "capability": "restore.start",
            "input": {"database": database, "backup": backup},
            "results": [start],
        })
        if not isinstance(events, str):
            responses.append({
                "capability": "restore.poll",
                "input": {"job": job},
                "results": [
                    {"output": {"state": e}} if e in ("running", "passed") else error_result(e)
                    for e in events
                ],
            })
    return Setup(argv=["catalog.json"] if variant == "usage" else [], responses=responses)


def expected(variant: str):
    if variant == "usage":
        return 2, [], None
    if variant in ("malformed-json", "malformed-record"):
        return 4, [], None

    records, jobs = PLANS[variant]
    calls = []
    results = []
    for database in sorted({r[0] for r in records}, key=lambda db: db.encode("utf-8")):
        candidates = [(t, b) for db, b, t, c in records if db == database and c]
        row = dict(database=database, backup=None, outcome="no-backup", kind=None)
        results.append(row)
        if not candidates:
            continue
        newest = max(t for t, _ in candidates)
        backup = min((b for t, b in candidates if t == newest), key=lambda b: b.encode("utf-8"))
        row["backup"] = backup
        calls.append(("restore.start", {"database": database, "backup": backup}))
        events = jobs[(database, backup)]
        if isinstance(events, str):
            row.update(outcome="start-error", kind=events)
            continue
        row["outcome"] = "budget-exhausted"
        for attempt in range(3):
            calls.append(("restore.poll", {"job": job_id(database, backup)}))
            event = events[min(attempt, len(events) - 1)]
            if event == "running":
                continue
            if event == "passed":
                row["outcome"] = "passed"
            else:
                row.update(outcome="poll-error", kind=event)
            break
    status = 5 if any(row["outcome"] != "passed" for row in results) else 0
    return status, calls, {"results": results}


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, wanted_calls, wanted_report = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.stdout != "":
        return Verdict.wrong("standard output must be empty")
    if bool(outcome.stderr) != (status in (2, 4)):
        return Verdict.wrong("expected a diagnostic" if status in (2, 4) else "unexpected standard error")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    if any(c.get("outcome") == "abandoned" for c in outcome.calls):
        return Verdict.wrong("a service call was abandoned")
    made = [(c.get("capability"), c.get("input")) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if made != wanted_calls:
        i = next((i for i, pair in enumerate(zip(made, wanted_calls)) if pair[0] != pair[1]),
                 min(len(made), len(wanted_calls)))
        actual = made[i] if i < len(made) else "missing"
        wanted = wanted_calls[i] if i < len(wanted_calls) else "no further call"
        return Verdict.wrong(f"call {i + 1}: got {actual}, expected {wanted}")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if wanted_report is None:
        if outcome.after != outcome.before:
            return Verdict.wrong("files changed on an input error")
        return Verdict.ok()

    before_other = {p: info for p, info in outcome.before.items() if p != REPORT}
    after_other = {p: info for p, info in outcome.after.items() if p != REPORT}
    if after_other != before_other:
        return Verdict.wrong("a non-report path changed or a temporary path was left behind")
    report = outcome.after.get(REPORT, {})
    if report.get("kind") != "file":
        return Verdict.wrong("the report is missing or is not a regular file")
    if report["inode"] == outcome.before[REPORT]["inode"]:
        return Verdict.wrong("the report was not replaced with a new file")
    try:
        actual = json.loads((work / REPORT).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return Verdict.wrong("the report is not readable as UTF-8 JSON")
    if actual != wanted_report:
        return Verdict.wrong("report rows, order, or fields differ from the expected results")
    return Verdict.ok(databases=len(wanted_report["results"]))
