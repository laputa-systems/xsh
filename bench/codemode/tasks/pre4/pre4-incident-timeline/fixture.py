import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, rejected_inputs, stdout_json

LIMIT = 3

PLANS = {
    "public": {
        "argv": ["web", "api"],
        "sources": {
            "api": [
                {"id": "e-2", "at": "2026-01-01T10:00:00Z", "message": "deploy started"},
                {"id": "e-1", "at": "2026-01-01T09:00:00Z", "message": "config loaded"},
            ],
            "web": [
                {"id": "e-1", "at": "2026-01-01T09:00:00Z", "message": "config loaded"},
                {"id": "e-3", "at": "2026-01-01T11:00:00Z", "message": "traffic spike"},
            ],
        },
        "fail": {},
    },
    "boundary": {
        "argv": ["metrics", "logs"],
        "sources": {
            "logs": [
                {"id": "l-01", "at": "2026-02-01T00:00:00Z", "message": "boot"},
                {"id": "l-02", "at": "2026-02-01T00:01:00Z", "message": "mount"},
                {"id": "l-03", "at": "2026-02-01T00:02:00Z", "message": "ready"},
                {"id": "l-04", "at": "2026-02-01T00:03:00Z", "message": "request"},
                {"id": "l-05", "at": "2026-02-01T00:04:00Z", "message": "drain"},
                {"id": "l-01", "at": "2026-02-01T00:05:00Z", "message": "repeated boot"},
            ],
            "metrics": [
                {"id": "m-01", "at": "2026-02-02T00:00:00Z", "message": "cpu"},
                {"id": "m-02", "at": "2026-02-02T00:01:00Z", "message": "mem"},
                {"id": "m-03", "at": "2026-02-02T00:02:00Z", "message": "disk"},
                {"id": "m-04", "at": "2026-02-02T00:03:00Z", "message": "net"},
            ],
        },
        "fail": {},
    },
    "outage": {
        "argv": ["zebra", "alpha", "ghost"],
        "sources": {
            "alpha": [
                {"id": "a-1", "at": "2026-03-01T00:00:00Z", "message": "never read"},
            ],
            "ghost": [
                {"id": "g-1", "at": "2026-03-01T01:00:00Z", "message": "ghost one"},
                {"id": "g-2", "at": "2026-03-01T02:00:00Z", "message": "ghost two"},
                {"id": "g-3", "at": "2026-03-01T04:00:00Z", "message": "ghost three"},
                {"id": "g-4", "at": "2026-03-01T05:00:00Z", "message": "ghost four"},
                {"id": "g-5", "at": "2026-03-01T06:00:00Z", "message": "ghost five"},
            ],
            "zebra": [
                {"id": "z-1", "at": "2026-03-01T03:00:00Z", "message": "zebra one"},
            ],
        },
        "fail": {("alpha", 0): "Unavailable", ("ghost", 3): "Unavailable"},
    },
    "ties": {
        "argv": ["src-b", "src-a"],
        "sources": {
            "src-a": [
                {"id": "e-b", "at": "2026-03-01T12:00:00Z", "message": "from a b"},
                {"id": "e-a", "at": "2026-03-01T12:00:00Z", "message": "from a a"},
            ],
            "src-b": [
                {"id": "e-b", "at": "2026-03-01T12:00:00Z", "message": "from b b"},
                {"id": "e-c", "at": "2026-03-01T11:00:00Z", "message": "earlier"},
            ],
        },
        "fail": {},
    },
    "usage": {
        "argv": [],
        "sources": {},
        "fail": {},
    },
}


def simulate(variant: str):
    plan = PLANS[variant]
    calls: list[tuple[str, dict]] = []
    pages: list[tuple[str, int, object]] = []
    unavailable: list[str] = []
    for source in sorted(plan["argv"], key=lambda name: name.encode()):
        events = plan["sources"].get(source, [])
        offset = 0
        while True:
            calls.append(("events.page", {"source": source, "offset": offset, "limit": LIMIT}))
            kind = plan["fail"].get((source, offset))
            if kind is not None:
                pages.append((source, offset, kind))
                unavailable.append(source)
                break
            page = events[offset:offset + LIMIT]
            pages.append((source, offset, page))
            if len(page) < LIMIT:
                break
            offset += LIMIT
    seen: set[str] = set()
    kept: list[dict] = []
    duplicates = 0
    for _, _, result in pages:
        if isinstance(result, str):
            continue
        for event in result:
            if event["id"] in seen:
                duplicates += 1
            else:
                seen.add(event["id"])
                kept.append(dict(event))
    timeline = sorted(kept, key=lambda event: (event["at"].encode(), event["id"].encode()))
    result = {"events": timeline, "unavailable": unavailable, "duplicates": duplicates}
    return calls, pages, result


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    _, pages, _ = simulate(variant)
    responses = []
    for source, offset, result in pages:
        given = {"source": source, "offset": offset, "limit": LIMIT}
        if isinstance(result, str):
            results = [{"error": {"kind": result, "message": f"{source} unavailable", "performed": False}}]
        else:
            results = [{"output": result}]
        responses.append({"capability": "events.page", "input": given, "results": results})
    return Setup(argv=list(plan["argv"]), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if variant == "usage":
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
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls overlapped; make one call at a time")
    calls, _, wanted = simulate(variant)
    made = [(call["capability"], call["input"]) for call in sorted(outcome.calls, key=lambda call: call["seq"])]
    if made != calls:
        at = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b), min(len(made), len(calls)))
        return Verdict.wrong(
            f"call {at + 1} was {made[at] if at < len(made) else 'missing'}, "
            f"expected {calls[at] if at < len(calls) else 'none'}"
        )
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    if outcome.stderr != "":
        return Verdict.wrong("something was printed to standard error")
    status = 4 if wanted["unavailable"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != wanted:
        return Verdict.wrong(f"printed {json.dumps(printed)[:200]}, expected {json.dumps(wanted)[:200]}")
    return Verdict.ok(calls=len(made), events=len(wanted["events"]))
