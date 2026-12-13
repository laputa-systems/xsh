import json
import re
from datetime import date
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, rejected_inputs, tree_effects, write

TRANSIENT = ("Timeout", "Unavailable", "RateLimited")
DATE = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$")

# Each host maps to its scripted answers: ("ok", NOT_AFTER) or ("err", KIND).
PLANS = {
    "public": {
        "argv": ["--days", "30", "2026-12-12"],
        "hosts": "# production certificates\na.example.com\nb.example.com\n\n  c.example.com  \na.example.com\n"
                 "d.example.com\n  # staging\ne.example.com\nf.example.com\ng.example.com\nh.example.com\n"
                 "i.example.com\nj.example.com\n",
        "answers": {
            "a.example.com": [("ok", "2026-12-20T09:00:00Z")],
            "b.example.com": [("ok", "2026-12-12T23:59:59Z")],
            "c.example.com": [("ok", "2026-12-09T12:00:00Z")],
            "d.example.com": [("ok", "2027-01-11T00:00:00Z")],
            "e.example.com": [("ok", "2027-01-12T00:00:00Z")],
            "f.example.com": [("err", "NotFound")],
            "g.example.com": [("err", "Unavailable"), ("ok", "2026-12-20T08:00:00Z")],
            "h.example.com": [("err", "Failed")],
            "i.example.com": [("ok", "2026-12-20T09:00:00Z")],
            "j.example.com": [("err", "RateLimited"), ("err", "Timeout"), ("ok", "2026-12-25T10:00:00Z")],
        },
    },
    "leap": {
        "argv": ["2028-02-27", "--days", "5"],
        "hosts": "l1.test\nl2.test\nl3.test\nl4.test\nl5.test\nl6.test\n",
        "answers": {
            "l1.test": [("ok", "2028-03-01T00:00:00Z")],
            "l2.test": [("ok", "2028-03-03T23:59:59Z")],
            "l3.test": [("ok", "2028-03-04T00:00:00Z")],
            "l4.test": [("ok", "2028-02-27T00:00:01Z")],
            "l5.test": [("ok", "2027-12-31T10:30:00Z")],
            "l6.test": [("ok", "2028-12-31T23:00:00Z")],
        },
    },
    "failures": {
        "argv": ["--days", "60", "2026-06-15"],
        "hosts": "r1.test\nr2.test\nr3.test\nr4.test\nr5.test\nr6.test\nr7.test",
        "answers": {
            "r1.test": [("err", "Unavailable"), ("err", "Unavailable"), ("err", "Timeout"), ("ok", "2026-06-20T00:00:00Z")],
            "r2.test": [("err", "PermissionDenied")],
            "r3.test": [("err", "NotFound")],
            "r4.test": [("err", "Timeout"), ("ok", "2026-07-01T12:00:00Z")],
            "r5.test": [("err", "RateLimited"), ("ok", "2026-09-01T00:00:00Z")],
            "r6.test": [("err", "Invalid")],
            "r7.test": [("err", "NotFound")],
        },
    },
    "zero": {
        "argv": ["2026-12-12", "--days", "0"],
        "hosts": "  # nothing else listed\nz1.test\nz2.test\nz3.test",
        "answers": {
            "z1.test": [("ok", "2026-12-12T00:00:00Z")],
            "z2.test": [("ok", "2026-12-13T00:00:00Z")],
            "z3.test": [("ok", "2026-12-11T23:59:59Z")],
        },
    },
    "usage": {
        "argv": ["--days", "7", "2026-02-30"],
        "hosts": "u1.test\n",
        "answers": {"u1.test": [("ok", "2026-03-01T00:00:00Z")]},
        "usage": True,
    },
}


def day(text: str) -> int:
    year, month, number = (int(part) for part in text[:10].split("-"))
    return date(year, month, number).toordinal()


def hosts_of(variant: str) -> list[str]:
    seen: list[str] = []
    for raw in PLANS[variant]["hosts"].split("\n"):
        host = raw.strip()
        if host and not host.startswith("#") and host not in seen:
            seen.append(host)
    return seen


def settle(answers: list[tuple[str, str]]) -> tuple[tuple[str, str], int]:
    """The final answer of a host under the retry rule and how many calls that takes."""
    for index, (kind, detail) in enumerate(answers[:3], start=1):
        if kind == "ok" or detail not in TRANSIENT or index == 3:
            return (kind, detail), index
    raise AssertionError("no answers")


def expected(variant: str) -> tuple[dict, dict[str, int]]:
    plan = PLANS[variant]
    argv = plan["argv"]
    days = int(argv[argv.index("--days") + 1])
    today = day(next(a for a in argv if DATE.match(a)))
    expiring, unknown, errors, counts = [], [], [], {}
    for host in hosts_of(variant):
        (kind, detail), calls = settle(plan["answers"][host])
        counts[host] = calls
        if kind == "ok":
            left = day(detail) - today
            if left <= days:
                expiring.append({"host": host, "expires": detail, "days_left": left})
        elif detail == "NotFound":
            unknown.append(host)
        else:
            errors.append({"host": host, "kind": detail})
    expiring.sort(key=lambda e: (e["expires"], e["host"].encode()))
    unknown.sort(key=lambda h: h.encode())
    errors.sort(key=lambda e: e["host"].encode())
    return {"expiring": expiring, "unknown": unknown, "errors": errors}, counts


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "hosts.txt", plan["hosts"])
    responses = []
    for host, answers in plan["answers"].items():
        results = [
            {"output": {"host": host, "not_after": detail}} if kind == "ok"
            else {"error": {"kind": detail, "message": f"{host}: {detail.lower()}"}}
            for kind, detail in answers
        ]
        responses.append({"capability": "certs.info", "input": {"host": host}, "results": results})
    return Setup(argv=list(plan["argv"]), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    effects = tree_effects(outcome.before, outcome.after)
    if any(effects[k] for k in ("created", "deleted", "modified")):
        return Verdict.wrong(f"files changed: {effects}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    calls = calls_to(outcome, "certs.info")
    if plan.get("usage"):
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if calls:
            return Verdict.wrong("the service was called although the arguments were wrong")
        if not outcome.stderr.strip() or outcome.stdout.strip():
            return Verdict.wrong("a usage error must print a message to standard error and nothing to standard output")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    report, counts = expected(variant)
    made: dict[str, int] = {}
    for call in calls:
        made[call["input"]["host"]] = made.get(call["input"]["host"], 0) + 1
    if made != counts:
        wrong = sorted(h for h in set(made) | set(counts) if made.get(h, 0) != counts.get(h, 0))
        return Verdict.wrong(f"wrong number of lookups for {wrong[:4]}")
    if len(outcome.stdout.strip().splitlines()) != 1:
        return Verdict.wrong("standard output is not one line")
    try:
        found = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"standard output is not JSON: {error.msg}")
    if found != report:
        diff = sorted(k for k in report if not isinstance(found, dict) or found.get(k) != report[k])
        return Verdict.wrong(f"the report differs in {', '.join(diff) or 'shape'}")
    return Verdict.ok(lookups=len(calls))
