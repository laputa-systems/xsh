import re
from collections import defaultdict
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write

MONTH = "2026-05"
OTHER = "2026-04"


def charge(team, service, cents, month=MONTH):
    return {"team": team, "service": service, "cents": cents, "month": month}


def page(next_cursor, *records):
    return {"records": list(records), "next": next_cursor}


PLANS = {
    "public": (["ops", "apps", "Apps", "support"], {
        "": page("apr-may:17",
                 charge("ops", "storage", "1190"),
                 charge("Apps", "worker", "3400"),
                 charge("old-ops", "storage", "500"),
                 charge("Apps", "api", "900"),
                 charge("ops", "storage", "235", OTHER)),
        "apr-may:17": page("apr-may:31",
                           charge("ops", "network", "-150"),
                           charge("legacy", "api", "-30"),
                           charge("Apps", "worker", "-3400"),
                           charge("Apps", "Worker", "610"),
                           charge("apps", "worker", "70")),
        "apr-may:31": page("",
                           charge("old-ops", "worker", "10"),
                           charge("Old-ops", "worker", "20"),
                           charge("OPS", "storage", "55"),
                           charge("ops", "storage", "1190"),
                           charge("Apps", "api", "2400000000")),
    }),
    "page-failure": (["ops"], {
        "": page("may:83",
                 charge("ops", "storage", "1200"),
                 charge("retired", "storage", "50")),
        "may:83": "Unavailable",
    }),
    "malformed": (["ops"], {
        "": page("",
                 charge("ops", "worker", "3.5"),
                 charge("ops", "worker", " 8"),
                 charge("ops", "worker", "40\n"),
                 charge("ops", "worker", ""),
                 charge("ops", "worker", "+9"),
                 charge("ops", "worker", "1e2"),
                 charge("ops", "worker", "\u0661\u0662"),
                 charge("typo", "worker", "-"),
                 charge("old-ops", "worker", "n/a", OTHER),
                 charge("ops", "storage", "0008"),
                 charge("ops", "storage", "-0002")),
    }),
    "empty": ([], {
        "": page("may:42"),
        "may:42": page(""),
    }),
}

USAGE = {
    "usage-month": ["2026-13"],
    "usage-year": ["0000-05"],
    "usage-extra": [MONTH, "extra"],
    "usage-missing": [],
}


def setup(variant: str, work: Path) -> Setup:
    write(work, "notes.txt", "Billing feed is read-only.\n")
    if variant in USAGE:
        return Setup(argv=USAGE[variant], responses=[])

    roster, pages = PLANS[variant]
    responses = [{
        "capability": "teams.list",
        "input": {"month": MONTH},
        "results": [{"output": roster}],
    }]
    for cursor, result in pages.items():
        if isinstance(result, str):
            reply = {"error": {
                "kind": result, "message": "Billing feed unavailable", "performed": False,
            }}
        else:
            reply = {"output": result}
        responses.append({
            "capability": "billing.page",
            "input": {"cursor": cursor},
            "results": [reply],
        })
    return Setup(argv=[MONTH], responses=responses)


def expected(variant):
    if variant in USAGE:
        return [], 2, None

    roster, pages = PLANS[variant]
    calls = [("teams.list", {"month": MONTH})]
    cursor = ""
    records = []
    while True:
        calls.append(("billing.page", {"cursor": cursor}))
        result = pages[cursor]
        if isinstance(result, str):
            return calls, 4, None
        records.extend(result["records"])
        cursor = result["next"]
        if not cursor:
            break

    monthly = [row for row in records if row["month"] == MONTH]
    valid = [row for row in monthly if re.fullmatch(r"-?[0-9]+", row["cents"])]
    groups = defaultdict(list)
    for row in valid:
        if row["team"] in roster:
            groups[row["team"], row["service"]].append(int(row["cents"]))
    report = {
        "month": MONTH,
        "totals": [
            {"team": team, "service": service, "cents": sum(groups[team, service])}
            for team, service in sorted(groups, key=lambda pair: (pair[0].encode(), pair[1].encode()))
        ],
        "unknownTeams": sorted({row["team"] for row in valid if row["team"] not in roster},
                               key=str.encode),
        "malformed": len(monthly) - len(valid),
    }
    return calls, 0, report


def same_json(found, wanted):
    if isinstance(wanted, dict):
        return (isinstance(found, dict) and found.keys() == wanted.keys()
                and all(same_json(found[key], value) for key, value in wanted.items()))
    if isinstance(wanted, list):
        return (isinstance(found, list) and len(found) == len(wanted)
                and all(same_json(a, b) for a, b in zip(found, wanted)))
    if type(wanted) is int:
        return type(found) in (int, float) and found == wanted
    return found == wanted


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, status, report = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    made = [(c.get("capability"), c.get("input"))
            for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if made != calls:
        index = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b),
                     min(len(made), len(calls)))
        actual = made[index] if index < len(made) else "nothing"
        wanted = calls[index] if index < len(calls) else "nothing"
        return Verdict.wrong(f"call {index + 1}: got {actual!r}, expected {wanted!r}")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if status != 0:
        if outcome.stdout != "":
            return Verdict.wrong("standard output was not empty on error")
        if outcome.stderr == "":
            return Verdict.wrong("missing error diagnostic on standard error")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("standard error was not empty on success")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if not same_json(printed, report):
        return Verdict.wrong("report differs from expected contents or array order")
    return Verdict.ok()
