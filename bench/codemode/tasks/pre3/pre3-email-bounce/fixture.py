import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, write

THRESHOLD = 3


def page(events: list[tuple[int, str, str]], more: bool) -> dict:
    return {"events": events, "more": more}


# state is None (no file) or (last_seq, counts, suppressed); pages list the events of each page and whether
# more follow; fail_page is the index of a page whose call fails; suppress maps an address to "ok" or a kind.
PLANS: dict[str, dict] = {
    "public": {
        "state": None,
        "pages": [
            ([(1, "a@x.com", "hard"), (2, "B@x.com", "soft"), (3, "a@X.com", "hard")], True),
            ([(4, "b@x.com", "hard"), (5, "c@x.com", "hard"), (6, "d@x.com", "complaint")], True),
            ([(7, "a@x.com", "hard"), (8, "b@x.com", "hard"), (9, "C@x.com", "hard"), (10, "c@x.com", "hard"),
              (11, "B@x.com", "soft")], False),
        ],
        "fail_page": None,
        "suppress": {"a@x.com": "ok", "c@x.com": "ok"},
    },
    "rerun": {
        "state": (11, {"a@x.com": 3, "b@x.com": 2, "r@x.com": 1}, ["a@x.com"]),
        "pages": [
            ([(12, "b@x.com", "hard"), (13, "a@x.com", "hard"), (14, "R@x.com", "soft")], True),
            ([(15, "r@x.com", "hard"), (16, "s@x.com", "hard")], False),
        ],
        "fail_page": None,
        "suppress": {"b@x.com": "ok"},
    },
    "failure": {
        "state": None,
        "pages": [
            ([(1, "w@x.com", "hard"), (2, "u@x.com", "hard"), (3, "v@x.com", "hard")], True),
            ([(4, "x@x.com", "hard"), (5, "u@x.com", "hard"), (6, "v@x.com", "hard")], True),
            ([(7, "w@x.com", "hard"), (8, "u@x.com", "hard"), (9, "v@x.com", "hard"), (10, "x@x.com", "soft")], False),
        ],
        "fail_page": None,
        "suppress": {"u@x.com": "ok", "v@x.com": "Unavailable", "w@x.com": "ok"},
    },
    "pending": {
        "state": (40, {"k@x.com": 4, "m@x.com": 2, "n@x.com": 3}, ["n@x.com"]),
        "pages": [([], False)],
        "fail_page": None,
        "suppress": {"k@x.com": "ok"},
    },
    "pagefail": {
        "state": None,
        "pages": [
            ([(1, "a@x.com", "hard"), (2, "a@x.com", "hard"), (3, "a@x.com", "hard")], True),
            ([(4, "b@x.com", "hard")], True),
            ([(5, "b@x.com", "hard")], False),
        ],
        "fail_page": 1,
        "suppress": {"a@x.com": "ok"},
    },
}


def after_values(plan: dict) -> list[int]:
    last = plan["state"][0] if plan["state"] else 0
    values = []
    for events, _ in plan["pages"]:
        values.append(last)
        if events:
            last = events[-1][0]
    return values


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    last, counts, suppressed = plan["state"] or (0, {}, [])
    counts, suppressed = dict(counts), list(suppressed)
    read = 0
    for index, (events, _) in enumerate(plan["pages"]):
        if index == plan["fail_page"]:
            return {"status": 5, "pages": index + 1}
        for seq, address, kind in events:
            read += 1
            last = seq
            if kind == "hard":
                counts[address.lower()] = counts.get(address.lower(), 0) + 1
    due = sorted(a for a, n in counts.items() if n >= THRESHOLD and a not in suppressed)
    done = [a for a in due if plan["suppress"][a] == "ok"]
    failed = [a for a in due if plan["suppress"][a] != "ok"]
    state = {"last_seq": last, "counts": counts, "suppressed": sorted(suppressed + done)}
    line = f"events={read} suppressed={len(done)} failed={len(failed)}"
    return {"status": 4 if failed else 0, "pages": len(plan["pages"]), "due": due, "state": state, "line": line}


def witness(work: Path) -> Path:
    return work.parent / "state.json.witness"


def original(variant: str) -> str | None:
    state = PLANS[variant]["state"]
    if state is None:
        return None
    return json.dumps({"last_seq": state[0], "counts": state[1], "suppressed": state[2]}, indent=2) + "\n"


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    text = original(variant)
    if text is not None:
        write(work, "state.json", text)
        witness(work).hardlink_to(work / "state.json")
    afters = after_values(plan)
    responses = []
    for index, ((events, more), after) in enumerate(zip(plan["pages"], afters)):
        if index == plan["fail_page"]:
            result = {"error": {"kind": "RateLimited", "message": "slow down"}}
        else:
            result = {"output": page([{"seq": s, "address": a, "kind": k} for s, a, k in events], more)}
        responses.append({"capability": "bounces.page", "input": {"after": after}, "results": [result]})
    for address, outcome in plan["suppress"].items():
        result = (
            {"output": {"address": address}} if outcome == "ok"
            else {"error": {"kind": outcome, "message": f"suppression refused: {outcome}"}}
        )
        responses.append({"capability": "suppressions.add", "input": {"address": address}, "results": [result]})
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    want = expected(variant)
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("an address was suppressed twice")
    if outcome.exit != want["status"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {want['status']}")
    reads = calls_to(outcome, "bounces.page")
    asked = [c["input"]["after"] for c in sorted(reads, key=lambda c: c["seq"])]
    if asked != after_values(plan)[: want["pages"]]:
        return Verdict.wrong(f"pages were read with after={asked}, expected {after_values(plan)[: want['pages']]}")
    writes = sorted(calls_to(outcome, "suppressions.add"), key=lambda c: c["seq"])
    if want["status"] == 5:
        if writes:
            return Verdict.wrong("an address was suppressed although a page could not be read")
        if outcome.stdout.strip() or "RateLimited" not in outcome.stderr:
            return Verdict.wrong("a page failure must print only the kind name, to standard error")
        if outcome.after != outcome.before:
            return Verdict.wrong("/work changed after a page failure")
        return Verdict.ok()
    called = [c["input"]["address"] for c in writes]
    if called != want["due"]:
        return Verdict.wrong(f"suppressed {called}, expected {want['due']}")
    if writes and reads and max(c["seq"] for c in reads) > min(c["seq"] for c in writes):
        return Verdict.wrong("an address was suppressed before the last page was read")
    expected_files = set(outcome.before) | {"state.json"}
    if set(outcome.after) != expected_files:
        return Verdict.wrong(f"unexpected files in /work: {sorted(set(outcome.after) ^ expected_files)}")
    try:
        state = json.loads((work / "state.json").read_text())
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        return Verdict.wrong(f"state.json is not JSON: {error}")
    if state != want["state"]:
        return Verdict.wrong(f"state.json is {json.dumps(state, sort_keys=True)[:200]}, expected something else")
    text = original(variant)
    if text is not None and witness(work).read_text() != text:
        return Verdict.wrong("state.json was rewritten in place instead of renamed over")
    if outcome.stdout.strip() != want["line"]:
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:60]!r}, expected {want['line']!r}")
    return Verdict.ok(suppressions=len(writes))
