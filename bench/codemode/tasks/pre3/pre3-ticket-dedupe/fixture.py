import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs

# A ticket is (id, title, created, duplicate_of). "links" maps a duplicate's id to a failure kind.
PLANS = {
    "public": {
        "project": "web",
        "tickets": [
            ("t-101", "Login fails: 500 error!", "2026-02-03", None),
            ("t-102", "Dark mode?", "2026-02-04", None),
            ("t-103", "login  fails 500 ERROR", "2026-02-01", None),
            ("t-104", "Export to CSV", "2026-02-10", None),
            ("t-105", "Login fails 500 error", "2026-02-07", None),
            ("t-106", "dark mode", "2026-02-02", None),
            ("t-107", "Billing page", "2026-02-11", None),
        ],
        "links": {},
    },
    "punct": {
        "project": "api",
        "tickets": [
            ("a-1", "E-mail bounces", "2026-03-05", None),
            ("a-2", "email   bounces.", "2026-03-05", None),
            ("a-3", "Email\tbounces", "2026-03-06", None),
            ("a-4", "e mail bounces", "2026-03-01", None),
            ("a-5", "!!!", "2026-03-02", None),
            ("a-6", "???", "2026-03-03", None),
            ("a-7", "Can't save (draft)", "2026-04-01", None),
            ("a-8", "cant save draft", "2026-03-30", None),
            ("a-9", "  Cant   Save Draft  ", "2026-04-02", None),
            ("a-10", "EMAIL BOUNCES!!", "2026-03-09", None),
            ("a-11", "Rate_limit: 429", "2026-03-10", None),
            ("a-12", "rate limit 429", "2026-03-11", None),
            ("a-13", "ratelimit 429", "2026-03-12", None),
        ],
        "links": {},
    },
    "linked": {
        "project": "docs",
        "tickets": [
            ("d-0", "TYPO IN README", "2025-12-01", "d-9"),
            ("d-1", "Typo in README", "2026-01-02", None),
            ("d-2", "typo in readme", "2026-01-03", "d-1"),
            ("d-3", "Typo in README.", "2026-01-05", None),
            ("d-4", "typo in readme!", "2026-01-04", None),
            ("d-5", "Install guide", "2026-01-10", None),
            ("d-6", "install guide", "2026-01-11", "d-5"),
        ],
        "links": {},
    },
    "failing": {
        "project": "ops",
        "tickets": [
            ("o-3", "Disk full!", "2026-05-03", None),
            ("o-1", "Disk full", "2026-05-01", None),
            ("o-2", "disk full", "2026-05-02", None),
            ("o-4", "DISK FULL", "2026-05-04", None),
            ("o-5", "disk, full", "2026-05-05", None),
            ("o-6", "Memory leak", "2026-05-06", None),
        ],
        "links": {"o-3": "Conflict", "o-4": "Unavailable"},
    },
    "none": {
        "project": "empty",
        "tickets": [
            ("n-1", "One", "2026-06-01", None),
            ("n-2", "Two", "2026-06-02", None),
            ("n-3", "...", "2026-06-03", None),
            ("n-4", "---", "2026-06-04", None),
            ("n-5", "one two", "2026-06-05", None),
        ],
        "links": {},
    },
}

PUNCTUATION = re.compile(r"[!-/:-@\[-`{-~]")


def normalize(title: str) -> str:
    text = PUNCTUATION.sub("", title.lower())
    return " ".join(part for part in re.split(r"[ \t]+", text) if part)


def pairs(variant: str) -> list[tuple[str, str]]:
    """The links the contract makes: (duplicate, oldest), in ascending byte order of the duplicate."""
    groups: dict[str, list[tuple[str, str]]] = {}
    for ticket, title, created, linked in PLANS[variant]["tickets"]:
        key = normalize(title)
        if linked is None and key:
            groups.setdefault(key, []).append((created, ticket))
    found = []
    for members in groups.values():
        oldest = min(members, key=lambda m: (m[0], m[1].encode()))
        found += [(ticket, oldest[1]) for _, ticket in members if ticket != oldest[1]]
    return sorted(found, key=lambda pair: pair[0].encode())


def expected(variant: str) -> dict:
    failures = PLANS[variant]["links"]
    report: dict = {"linked": [], "skipped": [], "failed": []}
    for ticket, oldest in pairs(variant):
        kind = failures.get(ticket)
        if kind is None:
            report["linked"].append({"ticket": ticket, "of": oldest})
        elif kind == "Conflict":
            report["skipped"].append(ticket)
        else:
            report["failed"].append({"ticket": ticket, "kind": kind})
    return report


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    rows = [{"id": i, "title": t, "created": c, "duplicate_of": d} for i, t, c, d in plan["tickets"]]
    responses = [{"capability": "tickets.list", "input": {"project": plan["project"]}, "results": [{"output": rows}]}]
    for ticket, oldest in pairs(variant):
        kind = plan["links"].get(ticket)
        if kind is None:
            result = {"output": {"ticket": ticket, "duplicate_of": oldest}, "delay_ms": 20}
        else:
            result = {"error": {"kind": kind, "message": f"the tracker said {kind}"}, "delay_ms": 20}
        responses.append({
            "capability": "tickets.link", "input": {"ticket": ticket, "duplicate_of": oldest}, "results": [result],
        })
    return Setup(argv=[plan["project"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a link was made again after it had been served")
    if len(calls_to(outcome, "tickets.list")) != 1:
        return Verdict.wrong(f"tickets_list was called {len(calls_to(outcome, 'tickets.list'))} times, expected 1")
    links = sorted(calls_to(outcome, "tickets.link"), key=lambda c: c["seq"])
    made = [(c["input"]["ticket"], c["input"]["duplicate_of"]) for c in links]
    if made != pairs(variant):
        return Verdict.wrong(f"links were made for {made}, expected {pairs(variant)}")
    if peak_in_flight(links) > 1:
        return Verdict.wrong("links were not made one at a time")
    report = expected(variant)
    status = 4 if report["failed"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    try:
        printed = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"standard output is not one JSON document: {error.msg}")
    if printed != report:
        return Verdict.wrong("the printed report differs from the expected one")
    return Verdict.ok(links=len(links))
