from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json, write

PLANS = {
    "public": {
        "zone": "example.test",
        "owner": "team-a",
        "desired": [
            ("alpha", "A", "10.0.0.1"),
            ("bravo", "A", "10.0.0.2"),
            ("charlie", "A", "10.0.0.3"),
        ],
        "records": [
            ("r-alpha", "alpha", "A", "10.0.0.9", "team-a"),
            ("r-zulu", "zulu", "A", "10.0.0.5", "team-a"),
        ],
    },
    "unchanged": {
        "zone": "example.test",
        "owner": "team-a",
        "desired": [
            ("one", "A", "192.0.2.1"),
            ("two", "AAAA", "2001:db8::2"),
        ],
        "header": ["  \t# indented comment", "\t ", "# desired records"],
        "record_lines": {
            ("one", "A"): "  \tone\tA   192.0.2.1 \t",
            ("two", "AAAA"): "two \t AAAA\t2001:db8::2\t ",
        },
        "records": [
            ("r-one", "one", "A", "192.0.2.1", "team-a"),
            ("r-two", "two", "AAAA", "2001:db8::2", "team-a"),
        ],
    },
    "foreign": {
        "zone": "example.test",
        "owner": "team-a",
        "desired": [
            ("ghost", "A", "198.51.100.3"),
            ("mail", "A", "198.51.100.2"),
            ("www", "A", "198.51.100.1"),
        ],
        "records": [
            ("f-ghost", "ghost", "A", "198.51.100.98", "other-team"),
            ("f-stale", "stale", "A", "198.51.100.97", "other-team"),
            ("f-www", "www", "A", "198.51.100.99", "other-team"),
            ("r-old", "old", "A", "198.51.100.50", "team-a"),
            ("r-www", "www", "A", "198.51.100.90", "team-a"),
        ],
    },
    "order": {
        "zone": "example.test",
        "owner": "team-a",
        "desired": [
            ("zulu", "A", "10.1.0.1"),
            ("echo", "A", "10.1.0.2"),
            ("bravo", "A", "10.1.0.31"),
            ("alpha", "A", "10.1.0.4"),
        ],
        "records": [
            ("r-foxtrot", "foxtrot", "A", "10.9.9.9", "team-a"),
            ("r-bravo", "bravo", "A", "10.9.9.8", "team-a"),
            ("r-delta", "delta", "A", "10.9.9.7", "team-a"),
            ("r-alpha", "alpha", "A", "10.9.9.6", "team-a"),
        ],
    },
    "same-name": {
        "zone": "example.test",
        "owner": "team-a",
        "desired": [
            ("srv", "A", "192.0.2.10"),
            ("srv", "AAAA", "2001:db8::10"),
            ("web", "A", "192.0.2.20"),
        ],
        "records": [
            ("r-srv-a", "srv", "A", "192.0.2.90", "team-a"),
            ("r-srv-aaaa", "srv", "AAAA", "2001:db8::90", "team-a"),
            ("r-zz", "zz", "A", "192.0.2.99", "team-a"),
        ],
    },
    "empty": {
        "zone": "example.test",
        "owner": "team-a",
        "desired": [],
        "records_text": "",
        "records": [
            ("r-alpha", "alpha", "A", "10.0.0.1", "team-a"),
            ("r-ghost", "ghost", "A", "10.0.0.2", "other-team"),
            ("r-zulu", "zulu", "A", "10.0.0.3", "team-a"),
        ],
    },
}


def new_id(name: str, rtype: str) -> str:
    return f"new-{name}-{rtype}"


def order_key(item: tuple[str, str]) -> tuple[bytes, bytes]:
    return (item[0].encode(), item[1].encode())


def walk(variant: str) -> tuple[list[tuple[str, dict]], dict]:
    plan = PLANS[variant]
    zone, owner = plan["zone"], plan["owner"]
    wanted = {(name, rtype): value for name, rtype, value in plan["desired"]}
    managed: dict[tuple[str, str], tuple[str, str]] = {}
    for rid, name, rtype, value, record_owner in plan["records"]:
        if record_owner == owner:
            managed[(name, rtype)] = (rid, value)
    calls: list[tuple[str, dict]] = [("dns.list", {"zone": zone})]
    created: list[str] = []
    updated: list[str] = []
    deleted: list[str] = []
    for (name, rtype), value in sorted(wanted.items(), key=lambda item: order_key(item[0])):
        if (name, rtype) not in managed:
            calls.append(("dns.create", {
                "zone": zone, "name": name, "rtype": rtype, "value": value, "owner": owner,
            }))
            created.append(new_id(name, rtype))
    for (name, rtype), value in sorted(wanted.items(), key=lambda item: order_key(item[0])):
        if (name, rtype) in managed and managed[(name, rtype)][1] != value:
            rid = managed[(name, rtype)][0]
            calls.append(("dns.update", {"id": rid, "value": value}))
            updated.append(rid)
    for (name, rtype), (rid, _) in sorted(managed.items(), key=lambda item: order_key(item[0])):
        if (name, rtype) not in wanted:
            calls.append(("dns.delete", {"id": rid}))
            deleted.append(rid)
    return calls, {"created": created, "updated": updated, "deleted": deleted}


def records_text(plan: dict) -> str:
    if "records_text" in plan:
        return plan["records_text"]
    lines = list(plan.get("header", ["# desired records"]))
    formats = plan.get("record_lines", {})
    for name, rtype, value in plan["desired"]:
        lines.append(formats.get((name, rtype), f"{name} {rtype} {value}"))
    return "".join(line + "\n" for line in lines)


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    calls, _ = walk(variant)
    write(work, "records", records_text(plan))
    records = [
        {"id": rid, "name": name, "rtype": rtype, "value": value, "owner": owner}
        for rid, name, rtype, value, owner in plan["records"]
    ]
    by_id = {record["id"]: record for record in records}
    responses = [{"capability": "dns.list", "input": {"zone": plan["zone"]}, "results": [{"output": records}]}]
    for capability, given in calls[1:]:
        if capability == "dns.create":
            output = {
                "id": new_id(given["name"], given["rtype"]), "name": given["name"],
                "rtype": given["rtype"], "value": given["value"], "owner": given["owner"],
            }
        elif capability == "dns.update":
            original = by_id[given["id"]]
            output = {**original, "value": given["value"]}
        else:
            output = {"id": given["id"]}
        responses.append({"capability": capability, "input": given, "results": [{"output": output}]})
    return Setup(argv=[plan["zone"], plan["owner"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed")
    if outcome.stderr != "":
        return Verdict.wrong("standard error was not empty")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a write was made twice")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls overlapped; they are made one at a time")
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    calls, report = walk(variant)
    found = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if found != calls:
        at = next((i for i, (a, b) in enumerate(zip(found, calls)) if a != b), min(len(found), len(calls)))
        return Verdict.wrong(
            f"call {at + 1} was {found[at] if at < len(found) else 'missing'}, "
            f"expected {calls[at] if at < len(calls) else 'none'}"
        )
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("the printed object differs from the expected result")
    return Verdict.ok(calls=len(found), creates=len(calls_to(outcome, "dns.create")))
