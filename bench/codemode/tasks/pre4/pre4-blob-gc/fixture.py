from pathlib import Path

from fixtures import (
    Outcome,
    Setup,
    Verdict,
    calls_to,
    duplicate_writes,
    peak_in_flight,
    rejected_inputs,
    stdout_json,
)

DELAY_MS = 200

PLANS = {
    "public": {
        "grace": 100,
        "manifests": [("m1", "b2"), ("m2", "b1"), ("m3", "b2")],
        "blobs": [("b2", 50), ("b10", 200), ("b1", 500), ("b3", 300)],
        "failures": {},
    },
    "grace": {
        "grace": 100,
        "manifests": [("m1", "b1")],
        "blobs": [("b1", 0), ("b2", 99), ("b3", 100), ("b4", 101)],
        "failures": {},
    },
    "failures": {
        "grace": 50,
        "manifests": [("m1", "b1")],
        "blobs": [("b1", 500), ("b2", 100), ("b3", 100), ("b10", 100)],
        "failures": {"b2": "Conflict", "b10": "Unavailable"},
    },
    "pages": {
        "grace": 10,
        "manifests": [("m1", "b1"), ("m2", "b2"), ("m3", "b6"), ("m4", "b7"), ("m5", "b10")],
        "blobs": [
            ("b1", 100), ("b2", 100), ("b3", 100), ("b4", 100), ("b5", 0),
            ("b6", 0), ("b7", 9), ("b8", 20), ("b9", 50), ("b10", 100),
        ],
        "failures": {},
    },
    "parallel": {
        "grace": 10,
        "manifests": [],
        "blobs": [("b1", 100), ("b2", 100), ("b3", 100), ("b4", 100)],
        "failures": {},
    },
}


def summary(variant: str) -> tuple[list[str], dict, int]:
    plan = PLANS[variant]
    referenced = {blob for _, blob in plan["manifests"]}
    protected: list[dict] = []
    eligible: list[str] = []
    for blob_id, age in plan["blobs"]:
        if blob_id in referenced:
            protected.append({"id": blob_id, "reason": "referenced"})
        elif age < plan["grace"]:
            protected.append({"id": blob_id, "reason": "young"})
        else:
            eligible.append(blob_id)

    deleted = sorted((bid for bid in eligible if bid not in plan["failures"]), key=lambda s: s.encode())
    failed = [
        {"id": bid, "kind": plan["failures"][bid]}
        for bid in sorted((bid for bid in eligible if bid in plan["failures"]), key=lambda s: s.encode())
    ]
    protected.sort(key=lambda row: row["id"].encode())
    reported = {"deleted": deleted, "failed": failed, "protected": protected}
    return eligible, reported, 4 if failed else 0


def page_offsets(total: int, limit: int) -> list[int]:
    offsets = []
    offset = 0
    while True:
        offsets.append(offset)
        count = max(0, min(total - offset, limit))
        if count < limit:
            break
        offset += limit
    return offsets


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    responses = []
    offset = 0
    while True:
        page = [{"id": mid, "blob": bid} for mid, bid in plan["manifests"][offset:offset + 4]]
        responses.append({"capability": "manifests.list", "input": {"offset": offset, "limit": 4}, "results": [{"output": page}]})
        if len(page) < 4:
            break
        offset += 4
    offset = 0
    while True:
        page = [{"id": bid, "age_s": age} for bid, age in plan["blobs"][offset:offset + 5]]
        responses.append({"capability": "blobs.list", "input": {"offset": offset, "limit": 5}, "results": [{"output": page}]})
        if len(page) < 5:
            break
        offset += 5

    eligible, _, _ = summary(variant)
    for blob_id in eligible:
        if blob_id in plan["failures"]:
            kind = plan["failures"][blob_id]
            result = {"error": {"kind": kind, "message": f"{blob_id}: {kind}", "performed": False}, "delay_ms": DELAY_MS}
        else:
            result = {"output": {"id": blob_id}, "delay_ms": DELAY_MS}
        responses.append({"capability": "blobs.delete", "input": {"id": blob_id}, "results": [result]})
    return Setup(argv=[str(plan["grace"])], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    eligible, wanted, status = summary(variant)
    if duplicate_writes(outcome):
        return Verdict.wrong("a blob delete was repeated")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")

    manifests = sorted(calls_to(outcome, "manifests.list"), key=lambda c: c["seq"])
    blobs = sorted(calls_to(outcome, "blobs.list"), key=lambda c: c["seq"])
    deletes = calls_to(outcome, "blobs.delete")
    want_manifests = page_offsets(len(plan["manifests"]), 4)
    want_blobs = page_offsets(len(plan["blobs"]), 5)
    if [c["input"].get("offset") for c in manifests] != want_manifests or any(
        c["input"].get("limit") != 4 for c in manifests
    ):
        return Verdict.wrong("the manifest pages read differ from the expected pages")
    if [c["input"].get("offset") for c in blobs] != want_blobs or any(
        c["input"].get("limit") != 5 for c in blobs
    ):
        return Verdict.wrong("the blob pages read differ from the expected pages")

    reads = manifests + blobs
    if deletes and reads and min(c["start_ms"] for c in deletes) < max(c["start_ms"] for c in reads):
        return Verdict.wrong("a blob was deleted before every page was read")

    made = sorted(str(c["input"].get("id")) for c in deletes)
    if made != sorted(eligible):
        return Verdict.wrong(f"the deleted ids are {made}, expected {sorted(eligible)}")

    peak = peak_in_flight(deletes)
    if peak > 3:
        return Verdict.wrong(f"{peak} deletes were in flight at once, more than 3", peak=peak)
    if len(eligible) > 3 and peak < 3:
        return Verdict.wrong(f"only {peak} deletes were in flight at once while more were waiting", peak=peak)

    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}", peak=peak)
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem, peak=peak)
    if printed != wanted:
        return Verdict.wrong("the printed report differs from the expected report", peak=peak)
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed", peak=peak)
    return Verdict.ok(peak=peak, deletes=len(deletes))
