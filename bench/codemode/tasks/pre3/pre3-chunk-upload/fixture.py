import hashlib
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, rejected_inputs, tree_effects, write

UPLOAD = "up-7"
TRANSIENT = ("Timeout", "Unavailable", "RateLimited")

TEXT = "".join(f"line {n:02d}: the quick brown fox\n" for n in range(1, 6))[:79] + "\n"
SHORT = "Hello, chunked world! 0123456789 abcdefghij\n"[:40]

# sends lists what each append does, in order, "ok" after the list ends: "ok", or (KIND, STORED), where STORED
# is the number of bytes of that append the service committed before failing, or "all".
PLANS: dict[str, dict] = {
    "public": {"text": TEXT, "chunk": 16, "sends": ["ok", ("Unavailable", 0)], "tamper": False},
    "partial": {
        "text": SHORT, "chunk": 8,
        "sends": ["ok", ("Timeout", "all"), ("RateLimited", 5), "ok", ("Unavailable", 0), "ok", ("Timeout", "all")],
        "tamper": False,
    },
    "exhausted": {"text": SHORT, "chunk": 8, "sends": ["ok", ("Timeout", 0), ("Unavailable", 0), ("RateLimited", 0)],
                  "tamper": False},
    "fatal": {"text": SHORT, "chunk": 8, "sends": ["ok", ("PermissionDenied", 0)], "tamper": False},
    "mismatch": {"text": SHORT, "chunk": 12, "sends": [], "tamper": True},
}


def digest(text: str, tamper: bool = False) -> str:
    data = text.encode("latin1")
    if tamper:
        data = data[:-2] + b"?" + data[-1:]
    return hashlib.sha256(data).hexdigest()


def simulate(variant: str) -> dict:
    plan = PLANS[variant]
    text, chunk = plan["text"], plan["chunk"]
    calls: list[tuple[str, dict]] = [("uploads.open", {"name": "payload.txt", "size": len(text)})]
    appends: dict[tuple[int, str], list[dict]] = {}
    statuses: list[int] = []
    sends = iter(plan["sends"])
    committed, failures = 0, 0
    result = {"status": 0, "kind": None}
    while committed < len(text):
        data = text[committed: committed + chunk]
        calls.append(("uploads.append", {"id": UPLOAD, "offset": committed, "data": data}))
        step = next(sends, "ok")
        slot = appends.setdefault((committed, data), [])
        if step == "ok":
            committed += len(data)
            slot.append({"output": {"committed": committed}})
            failures = 0
            continue
        kind, stored = step
        slot.append({"error": {"kind": kind, "message": f"append failed: {kind}", "performed": stored != 0}})
        failures += 1
        if kind not in TRANSIENT or failures == 3:
            result = {"status": 5, "kind": kind}
            break
        committed += len(data) if stored == "all" else stored
        calls.append(("uploads.status", {"id": UPLOAD}))
        statuses.append(committed)
    else:
        calls.append(("uploads.finish", {"id": UPLOAD}))
    return {"calls": calls, "appends": appends, "statuses": statuses, "result": result}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    text = plan["text"]
    write(work, "payload.txt", text)
    run = simulate(variant)
    responses = [
        {"capability": "uploads.open", "input": {"name": "payload.txt", "size": len(text)},
         "results": [{"output": {"id": UPLOAD}}]},
    ]
    for (offset, data), results in run["appends"].items():
        responses.append({"capability": "uploads.append", "input": {"id": UPLOAD, "offset": offset, "data": data},
                          "results": results})
    if run["statuses"]:
        responses.append({"capability": "uploads.status", "input": {"id": UPLOAD},
                          "results": [{"output": {"committed": c}} for c in run["statuses"]]})
    held = digest(text, plan["tamper"])
    responses.append({"capability": "uploads.finish", "input": {"id": UPLOAD},
                      "results": [{"output": {"size": len(text), "sha256": held}}]})
    return Setup(argv=[str(plan["chunk"])], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    run = simulate(variant)
    result = run["result"]
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("data was sent again after the service had committed it")
    made = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if made != run["calls"]:
        for index, (got, wanted) in enumerate(zip(made, run["calls"])):
            if got != wanted:
                return Verdict.wrong(f"call {index + 1} was {got[0]} {got[1]}, expected {wanted[0]} {wanted[1]}")
        return Verdict.wrong(f"{len(made)} calls were made, expected {len(run['calls'])}")
    if tree_effects(outcome.before, outcome.after) != {"created": [], "deleted": [], "modified": [], "rewritten_same_content": []}:
        return Verdict.wrong("the program changed /work")
    text = plan["text"]
    if result["status"] == 5:
        if outcome.exit != 5:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 5")
        if outcome.stdout.strip() or result["kind"] not in outcome.stderr:
            return Verdict.wrong("a failed run must print only the kind name, to standard error")
        return Verdict.ok()
    if plan["tamper"]:
        if outcome.exit != 4:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 4")
        if outcome.stdout.strip() or "checksum mismatch" not in outcome.stderr:
            return Verdict.wrong("a mismatch must print 'checksum mismatch' to standard error and nothing to standard output")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if outcome.stdout != f"uploaded {len(text)} {digest(text)}\n":
        return Verdict.wrong(f"printed {outcome.stdout[:100]!r}")
    return Verdict.ok(calls=len(made))
