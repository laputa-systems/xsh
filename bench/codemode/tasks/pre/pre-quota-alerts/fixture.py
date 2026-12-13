from fractions import Fraction
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, stdout_json, write

# A region's quotas are (volume, owner, used_mb, limit_mb). "attempts" lists the outcomes of its successive
# calls: "ok" or a failure kind.
PLANS = {
    "public": {
        "regions": "eu-west\nus-east\n\n  ap-south  \n",
        "regions_read": ["eu-west", "us-east", "ap-south"],
        "quotas": {
            "eu-west": [("vol-a1", "ops", 950, 1000), ("vol-a2", "ops", 900, 1000), ("vol-a3", "dev", 901, 1000)],
            "us-east": [("vol-b1", "web", 99, 100), ("vol-b2", "web", 50, 0), ("vol-b3", "web", 120, 100)],
            "ap-south": [("vol-c1", "data", 190, 200), ("vol-c2", "data", 10, 100)],
        },
        "attempts": {},
        "alerts": {},
    },
    "edge": {
        "regions": "  zone-1\nzone-2  \n\nzone-1\n",
        "regions_read": ["zone-1", "zone-2"],
        "quotas": {
            "zone-1": [
                ("vol-a", "ann", 991, 1000), ("vol-z", "zed", 995, 1000), ("vol-m", "max", 999, 1000),
                ("data-1", "dee", 899999, 1000000), ("data-2", "dee", 900001, 1000000),
            ],
            "zone-2": [
                ("vol-e", "eve", 0, 0), ("vol-f", "fay", 5, 0), ("vol-g", "gus", 999999, 999999),
                ("vol-h", "hal", 90, 100),
            ],
        },
        "attempts": {},
        "alerts": {},
    },
    "flaky": {
        "regions": "r1\nr2\nr3\nr4\nr1\n",
        "regions_read": ["r1", "r2", "r3", "r4"],
        "quotas": {
            "r1": [("f1-a", "ann", 96, 100), ("f1-b", "ann", 10, 100)],
            "r2": [("f2-a", "bo", 93, 100), ("f2-b", "bo", 99, 100)],
            "r3": [("f3-a", "cy", 99, 100)],
            "r4": [("f4-a", "di", 99, 100)],
        },
        "attempts": {
            "r1": ["RateLimited", "ok"], "r2": ["Timeout", "Unavailable", "ok"],
            "r3": ["Unavailable", "Unavailable", "Unavailable"], "r4": ["NotFound"],
        },
        "alerts": {"f1-a": "Conflict", "f2-a": "RateLimited"},
    },
    "quiet": {
        "regions": "q1\n",
        "regions_read": ["q1"],
        "quotas": {"q1": [("v1", "ann", 10, 100), ("v2", "ann", 90, 100), ("v3", "ann", 1, 0)]},
        "attempts": {},
        "alerts": {},
    },
}


def attempts(variant: str, region: str) -> list[str]:
    return PLANS[variant]["attempts"].get(region, ["ok"])


def readable(variant: str, region: str) -> bool:
    return attempts(variant, region)[-1] == "ok" and set(attempts(variant, region)[:-1]) <= {
        "Timeout", "Unavailable", "RateLimited",
    }


def selected(variant: str) -> list[tuple[str, str, int, int]]:
    plan = PLANS[variant]
    found = []
    for region in plan["regions_read"]:
        if not readable(variant, region):
            continue
        for volume, owner, used, limit in plan["quotas"][region]:
            if limit > 0 and used * 100 > limit * 90:
                found.append((volume, owner, used, limit))
    return found


def ordered(variant: str) -> list[tuple[str, str, int, int]]:
    """Highest exact usage first, equal usage by name in byte order."""
    return sorted(selected(variant), key=lambda q: (-Fraction(q[2], q[3]), q[0].encode()))


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    alerts = []
    for volume, owner, used, limit in ordered(variant):
        kind = plan["alerts"].get(volume)
        alerts.append({
            "volume": volume, "percent": used * 100 // limit,
            "alert": None if kind else f"AL-{volume}", "failed": kind,
        })
    unreadable = sorted((r for r in plan["regions_read"] if not readable(variant, r)), key=lambda r: r.encode())
    return {"alerts": alerts, "unreadable": unreadable}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "regions.txt", plan["regions"])
    responses = []
    for region in plan["regions_read"]:
        results = []
        for outcome in attempts(variant, region):
            if outcome == "ok":
                rows = [
                    {"volume": v, "owner": o, "used_mb": u, "limit_mb": limit}
                    for v, o, u, limit in plan["quotas"][region]
                ]
                results.append({"output": rows})
            else:
                results.append({"error": {"kind": outcome, "message": f"{region}: {outcome.lower()}"}})
        responses.append({"capability": "quotas.list", "input": {"region": region}, "results": results})
    for volume, owner, used, limit in ordered(variant):
        kind = plan["alerts"].get(volume)
        result = (
            {"output": {"id": f"AL-{volume}"}} if kind is None
            else {"error": {"kind": kind, "message": f"alert for {volume}: {kind.lower()}"}}
        )
        payload = {"volume": volume, "owner": owner, "percent": used * 100 // limit}
        responses.append({"capability": "alerts.send", "input": payload, "results": [result]})
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    wanted = expected(variant)
    status = 4 if wanted["unreadable"] or any(a["failed"] for a in wanted["alerts"]) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if duplicate_writes(outcome):
        return Verdict.wrong(f"{len(duplicate_writes(outcome))} alerts repeated an alert that was already sent")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    for region in plan["regions_read"]:
        calls = [c for c in calls_to(outcome, "quotas.list") if c["input"]["region"] == region]
        wanted_calls = len(attempts(variant, region))
        if len(calls) != wanted_calls:
            return Verdict.wrong(f"region {region} was asked {len(calls)} times, expected {wanted_calls}")
    sent = [c["input"]["volume"] for c in sorted(calls_to(outcome, "alerts.send"), key=lambda c: c["seq"])]
    required = [a["volume"] for a in wanted["alerts"]]
    if sent != required:
        return Verdict.wrong(f"alerts were sent for {sent}, expected {required} in that order")
    report, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if report != wanted:
        return Verdict.wrong("the printed report differs from the expected one")
    return Verdict.ok(alerts=len(sent))
