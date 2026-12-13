import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs, tree_effects, write

GIVE_UP = 5


def line(id_: str, endpoint: str, attempts: int, **payload: object) -> str:
    return json.dumps({"id": id_, "endpoint": endpoint, "attempts": attempts, "payload": payload or {"n": 1}})


# Each entry is (raw line, replay result). A replay result is ("ok", STATUS) or ("err", KIND), and None
# for a line that must not be replayed.
PLANS = {
    "public": {
        "initial": "d-001\nd-002\n",
        "endpoints": {"orders": False, "billing": False, "users": False, "legacy": True},
        "lines": [
            (line("d-101", "orders", 1, order=17), ("ok", 200)),
            (line("d-102", "billing", 0, invoice="A-9"), ("ok", 500)),
            (line("d-103", "orders", 4, order=18), ("err", "Unavailable")),
            (line("d-104", "users", 2, user="ana"), ("err", "Conflict")),
            (line("d-105", "users", 0, user="bo"), ("err", "NotFound")),
            ('{"id":  "d-106",  "endpoint": "orders", "attempts": 5, "payload": {"order": 19}}', None),
            (line("d-107", "legacy", 1, thing="old"), None),
            (line("d-108", "billing", 3, invoice="B-2"), ("ok", 204)),
            (line("d-109", "billing", 1, invoice="C-3"), ("err", "PermissionDenied")),
            (line("d-110", "orders", 0, order=20), ("ok", 299)),
            (line("d-111", "orders", 0, order=21), ("ok", 301)),
        ],
    },
    "clean": {
        "initial": None,
        "endpoints": {"alpha": False, "beta": False},
        "lines": [
            (line("c-1", "alpha", 0), ("ok", 200)),
            (line("c-2", "beta", 3), ("ok", 201)),
            (line("c-3", "alpha", 2), ("err", "Conflict")),
            (line("c-4", "beta", 0), ("ok", 204)),
            (line("c-5", "alpha", 1), ("err", "NotFound")),
        ],
    },
    "malformed": {
        "initial": "m-0\n",
        "endpoints": {"a": False, "flaky": "error"},
        "lines": [
            ("", None),
            ('{"id": "m-1", "endpoint": "a"', None),
            ("[1, 2]", None),
            ('{"id": "m-2", "endpoint": "a", "payload": {}}', None),
            ('{"id": "m-3", "endpoint": "a", "attempts": "2"}', None),
            ("   ", None),
            (line("m-4", "a", 0, k="v"), ("ok", 200)),
            (line("m-5", "flaky", 1), None),
            (line("m-6", "a", 2, k="w"), ("err", "Timeout")),
            ('{"id": 7, "endpoint": "a", "attempts": 0}', None),
            (line("m-8", "flaky", 0), None),
            (line("m-9", "a", 1, k="x"), ("err", "Failed")),
        ],
    },
    "idle": {
        "initial": None,
        "endpoints": {},
        "lines": [
            ('{"id": "i-1", "endpoint": "a", "attempts": 7}', None),
            ("", None),
            ("not json", None),
            (line("i-2", "b", 5), None),
        ],
    },
}


def valid(raw: str) -> dict | None:
    try:
        value = json.loads(raw)
    except json.JSONDecodeError:
        return None
    if not isinstance(value, dict):
        return None
    ok = (
        isinstance(value.get("id"), str) and isinstance(value.get("endpoint"), str)
        and isinstance(value.get("attempts"), int) and not isinstance(value.get("attempts"), bool)
    )
    return value if ok else None


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    kept: list[tuple[str, object]] = []
    replayed: list[str] = []
    calls: list[tuple[str, str]] = []
    asked: list[str] = []
    dropped = 0
    for raw, result in plan["lines"]:
        if not raw.strip():
            continue
        value = valid(raw)
        if value is None or value["attempts"] >= GIVE_UP:
            kept.append(("raw", raw))
            continue
        endpoint = value["endpoint"]
        if endpoint not in asked:
            asked.append(endpoint)
        if plan["endpoints"][endpoint] is not False:
            kept.append(("raw", raw))
            continue
        calls.append((value["id"], endpoint))
        kind, detail = result
        if (kind == "ok" and 200 <= detail <= 299) or (kind == "err" and detail == "Conflict"):
            replayed.append(value["id"])
        elif kind == "err" and detail == "NotFound":
            dropped += 1
        else:
            kept.append(("obj", {**value, "attempts": value["attempts"] + 1}))
    return {"kept": kept, "replayed": replayed, "calls": calls, "asked": asked, "dropped": dropped}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    text = "".join(raw + "\n" for raw, _ in plan["lines"])
    write(work, "failed.jsonl", text)
    (work.parent / "failed.witness").hardlink_to(work / "failed.jsonl")
    if plan["initial"] is not None:
        write(work, "replayed.txt", plan["initial"])
    responses = []
    for endpoint, state in plan["endpoints"].items():
        result = (
            {"error": {"kind": "Unavailable", "message": "state lookup failed"}} if state == "error"
            else {"output": {"paused": state}}
        )
        responses.append({"capability": "endpoints.state", "input": {"endpoint": endpoint}, "results": [result]})
    for raw, result in plan["lines"]:
        value = valid(raw)
        if result is None or value is None:
            continue
        kind, detail = result
        outcome = (
            {"output": {"id": value["id"], "status": detail}} if kind == "ok"
            else {"error": {"kind": detail, "message": f"replay of {value['id']}: {detail.lower()}"}}
        )
        responses.append({
            "capability": "webhooks.replay", "input": {"id": value["id"], "endpoint": value["endpoint"]},
            "results": [outcome],
        })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    wanted = expected(variant)
    status = 0 if not wanted["kept"] else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a delivery was replayed more than once")
    replays = sorted(calls_to(outcome, "webhooks.replay"), key=lambda c: c["seq"])
    made = [(c["input"]["id"], c["input"]["endpoint"]) for c in replays]
    if made != wanted["calls"]:
        return Verdict.wrong(f"replayed {[i for i, _ in made]}, expected {[i for i, _ in wanted['calls']]} in file order")
    states = calls_to(outcome, "endpoints.state")
    asked = [c["input"]["endpoint"] for c in states]
    if sorted(asked) != sorted(wanted["asked"]):
        return Verdict.wrong(f"endpoint states asked for {sorted(asked)}, expected each of {sorted(wanted['asked'])} once")
    first_state = {c["input"]["endpoint"]: c["seq"] for c in states}
    for call in replays:
        if first_state.get(call["input"]["endpoint"], 10**9) > call["seq"]:
            return Verdict.wrong("a delivery was replayed before its endpoint's state was known")
    effects = tree_effects(outcome.before, outcome.after)
    original = (work.parent / "failed.witness").read_text()
    if original != "".join(raw + "\n" for raw, _ in plan["lines"]):
        return Verdict.wrong("failed.jsonl was rewritten in place instead of replaced")
    text = (work / "failed.jsonl").read_text()
    rows = text.split("\n")
    if rows[-1] != "":
        return Verdict.wrong("failed.jsonl does not end with a newline")
    rows = rows[:-1]
    if len(rows) != len(wanted["kept"]):
        return Verdict.wrong(f"failed.jsonl holds {len(rows)} lines, expected {len(wanted['kept'])}")
    for index, ((kind, value), row) in enumerate(zip(wanted["kept"], rows), start=1):
        if kind == "raw" and row != value:
            return Verdict.wrong(f"failed.jsonl line {index} was changed although it was not replayed")
        if kind == "obj":
            try:
                if json.loads(row) != value:
                    return Verdict.wrong(f"failed.jsonl line {index} is not the delivery with its attempts raised")
            except json.JSONDecodeError:
                return Verdict.wrong(f"failed.jsonl line {index} is not JSON")
    initial = plan["initial"]
    done = "".join(f"{i}\n" for i in wanted["replayed"])
    if wanted["replayed"] or initial is not None:
        found = (work / "replayed.txt").read_text() if (work / "replayed.txt").is_file() else None
        if found != (initial or "") + done:
            return Verdict.wrong("replayed.txt does not hold the earlier ids followed by the replayed ids")
    elif "replayed.txt" in outcome.after:
        return Verdict.wrong("replayed.txt was created although nothing was replayed")
    allowed = {"failed.jsonl", "replayed.txt"}
    stray = [p for p in effects["created"] + effects["deleted"] + effects["modified"] if p not in allowed]
    if stray or "failed.jsonl" in effects["deleted"]:
        return Verdict.wrong(f"unexpected file changes: {stray}")
    summary = f"replayed={len(wanted['replayed'])} dropped={wanted['dropped']} kept={len(wanted['kept'])}"
    if outcome.stdout.strip() != summary:
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:60]!r}, expected {summary!r}")
    return Verdict.ok(replays=len(replays))
