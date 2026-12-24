from datetime import date, timedelta
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json

TODAY = "2026-04-15"

PLANS = {
    "public": {
        "volume": "vol-public",
        "argv": ["vol-public", TODAY],
        "today": TODAY,
        "snapshots": [
            {"id": "s-04", "offset": -1, "time": "08:00:00", "held": False},
            {"id": "s-07", "offset": -12, "time": "09:00:00", "held": False},
            {"id": "s-02", "offset": 0, "time": "12:00:00", "held": False},
            {"id": "s-06", "offset": -10, "time": "09:00:00", "held": False},
            {"id": "s-01", "offset": 0, "time": "08:00:00", "held": False},
            {"id": "s-08", "offset": -20, "time": "09:00:00", "held": False},
            {"id": "s-03", "offset": -1, "time": "10:00:00", "held": False},
            {"id": "s-05", "offset": -3, "time": "09:00:00", "held": False},
        ],
        "fail": {},
    },
    "boundary": {
        "volume": "vol-boundary",
        "argv": ["vol-boundary", TODAY],
        "today": TODAY,
        "snapshots": [
            {"id": "b-05", "offset": -38, "time": "10:00:00", "held": False},
            {"id": "b-01", "offset": -6, "time": "10:00:00", "held": False},
            {"id": "b-11", "offset": -10, "time": "09:00:00", "held": False},
            {"id": "b-04", "offset": -31, "time": "10:00:00", "held": False},
            {"id": "b-07", "offset": -35, "time": "10:00:00", "held": False},
            {"id": "b-10", "offset": -10, "time": "10:00:00", "held": False},
            {"id": "b-03", "offset": -7, "time": "10:00:00", "held": False},
            {"id": "b-06", "offset": -34, "time": "10:00:00", "held": False},
            {"id": "b-02", "offset": -6, "time": "09:00:00", "held": False},
            {"id": "b-12", "offset": -5, "time": "10:00:00", "held": False},
            {"id": "b-09", "offset": -2, "time": "10:00:00", "held": False},
            {"id": "b-08", "offset": -1, "time": "10:00:00", "held": False},
        ],
        "fail": {},
    },
    "held": {
        "volume": "vol-held",
        "argv": ["vol-held", TODAY],
        "today": TODAY,
        "snapshots": [
            {"id": "h-01", "offset": -50, "time": "10:00:00", "held": True},
            {"id": "h-03", "offset": -12, "time": "09:00:00", "held": False},
            {"id": "h-02", "offset": -12, "time": "10:00:00", "held": True},
            {"id": "h-04", "offset": 0, "time": "10:00:00", "held": False},
            {"id": "h-05", "offset": -1, "time": "10:00:00", "held": False},
        ],
        "fail": {},
    },
    "newest": {
        "volume": "vol-newest",
        "argv": ["vol-newest", TODAY],
        "today": TODAY,
        "snapshots": [
            {"id": "n-03", "offset": -40, "time": "10:00:00", "held": False},
            {"id": "n-04", "offset": -60, "time": "09:00:00", "held": False},
            {"id": "n-01", "offset": -60, "time": "10:00:00", "held": False},
            {"id": "n-02", "offset": -50, "time": "10:00:00", "held": False},
        ],
        "fail": {},
    },
    "fail": {
        "volume": "vol-fail",
        "argv": ["vol-fail", TODAY],
        "today": TODAY,
        "snapshots": [
            {"id": "f-01", "offset": -20, "time": "10:00:00", "held": False},
            {"id": "f-03", "offset": -18, "time": "10:00:00", "held": False},
            {"id": "f-02", "offset": -12, "time": "10:00:00", "held": False},
            {"id": "f-05", "offset": -1, "time": "10:00:00", "held": False},
            {"id": "f-04", "offset": 0, "time": "10:00:00", "held": False},
        ],
        "fail": {"f-03": "PermissionDenied"},
    },
    "usage": {
        "volume": "vol-usage",
        "argv": [],
        "today": TODAY,
        "snapshots": [],
        "fail": {},
    },
    "usage-extra": {
        "volume": "vol-usage-extra",
        "argv": ["vol-usage-extra", TODAY, "extra"],
        "today": TODAY,
        "snapshots": [],
        "fail": {},
    },
    "list-fail": {
        "volume": "vol-list-fail",
        "argv": ["vol-list-fail", TODAY],
        "today": TODAY,
        "snapshots": [],
        "fail": {},
        "list_fail": "Unavailable",
    },
}


def records(variant: str) -> list[dict]:
    plan = PLANS[variant]
    base = date.fromisoformat(plan["today"])
    found = []
    for snap in plan["snapshots"]:
        day = base + timedelta(days=snap["offset"])
        found.append({
            "id": snap["id"],
            "taken": f"{day.isoformat()}T{snap['time']}Z",
            "held": snap["held"],
        })
    return found


def simulate(variant: str):
    plan = PLANS[variant]
    snaps = records(variant)
    ordered = sorted(snaps, key=lambda snap: snap["taken"])
    today = date.fromisoformat(plan["today"])
    newest_on_date: dict[str, str] = {}
    for snap in ordered:
        newest_on_date[snap["taken"][:10]] = snap["id"]
    newest_id = ordered[-1]["id"] if ordered else ""
    deletable: list[str] = []
    for snap in ordered:
        day = date.fromisoformat(snap["taken"][:10])
        age = (today - day).days
        daily = 0 <= age <= 6
        weekly = 0 <= age <= 34 and day.weekday() == 6
        day_newest = newest_on_date[snap["taken"][:10]] == snap["id"]
        retained = day_newest and (daily or weekly)
        protected = retained or snap["held"] or snap["id"] == newest_id
        if not protected:
            deletable.append(snap["id"])
    calls: list[tuple[str, dict]] = [("snapshots.list", {"volume": plan["volume"]})]
    deleted: list[str] = []
    stopped = None
    for snapshot_id in deletable:
        calls.append(("snapshots.delete", {"id": snapshot_id}))
        kind = plan["fail"].get(snapshot_id)
        if kind is not None:
            stopped = {"id": snapshot_id, "kind": kind}
            break
        deleted.append(snapshot_id)
    kept = [snap["id"] for snap in ordered if snap["id"] not in deleted]
    wanted = {"deleted": deleted, "kept": kept, "stopped": stopped}
    return snaps, deletable, calls, wanted


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    snaps, deletable, _, _ = simulate(variant)
    if plan.get("list_fail") is not None:
        list_result = {"error": {"kind": plan["list_fail"], "message": "cannot list snapshots", "performed": False}}
    else:
        list_result = {"output": snaps}
    responses = [{
        "capability": "snapshots.list",
        "input": {"volume": plan["volume"]},
        "results": [list_result],
    }]
    for snapshot_id in deletable:
        kind = plan["fail"].get(snapshot_id)
        if kind is None:
            result = {"output": {"id": snapshot_id}}
        else:
            result = {"error": {"kind": kind, "message": f"cannot delete {snapshot_id}", "performed": False}}
        responses.append({
            "capability": "snapshots.delete",
            "input": {"id": snapshot_id},
            "results": [result],
        })
    return Setup(argv=list(plan["argv"]), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if variant in ("usage", "usage-extra"):
        if outcome.calls:
            return Verdict.wrong("the service was called on a usage error")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed no message")
        if outcome.after != outcome.before:
            return Verdict.wrong("the file system changed")
        return Verdict.ok()
    if variant == "list-fail":
        if rejected_inputs(outcome):
            return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
        if duplicate_writes(outcome):
            return Verdict.wrong("a deletion was requested twice")
        if peak_in_flight(outcome.calls) > 1:
            return Verdict.wrong("calls overlapped; make one call at a time")
        _, _, calls, _ = simulate(variant)
        made = [(call["capability"], call["input"]) for call in sorted(outcome.calls, key=lambda call: call["seq"])]
        if made != calls:
            at = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b), min(len(made), len(calls)))
            return Verdict.wrong(
                f"call {at + 1} was {made[at] if at < len(made) else 'missing'}, "
                f"expected {calls[at] if at < len(calls) else 'none'}"
            )
        if outcome.after != outcome.before:
            return Verdict.wrong("files in /work changed")
        if outcome.exit != 5:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 5")
        if outcome.stdout != "":
            return Verdict.wrong("a list failure printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a list failure printed no message")
        return Verdict.ok()
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a deletion was requested twice")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls overlapped; make one call at a time")
    _, _, calls, wanted = simulate(variant)
    made = [(call["capability"], call["input"]) for call in sorted(outcome.calls, key=lambda call: call["seq"])]
    if made != calls:
        at = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b), min(len(made), len(calls)))
        return Verdict.wrong(
            f"call {at + 1} was {made[at] if at < len(made) else 'missing'}, "
            f"expected {calls[at] if at < len(calls) else 'none'}"
        )
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    status = 5 if wanted["stopped"] is not None else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stderr != "":
        return Verdict.wrong("something was printed to standard error")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != wanted:
        return Verdict.wrong(f"printed {printed}, expected {wanted}")
    return Verdict.ok(deleted=len(wanted["deleted"]), kept=len(wanted["kept"]))
