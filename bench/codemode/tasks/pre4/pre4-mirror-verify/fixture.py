import hashlib
import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json

LIMIT = 3


def pkg(name: str, version: str, tag: str) -> dict:
    return {"name": name, "version": version, "sha256": hashlib.sha256(tag.encode()).hexdigest()}


PLANS = {
    "public": {
        "mirror": "acme",
        "argv": ["acme", "2"],
        "batch": 2,
        "mirror_packages": [pkg("pkg-alpha", "1.0", "a2"), pkg("pkg-bravo", "2.0", "b1")],
        "upstream": [
            pkg("pkg-charlie", "3.0", "c1"),
            pkg("pkg-alpha", "1.0", "a1"),
            pkg("pkg-bravo", "2.0", "b1"),
            pkg("pkg-delta", "1.0", "d1"),
        ],
        "fail_batch": None,
        "fail_kind": "",
    },
    "pages": {
        "mirror": "globe",
        "argv": ["globe", "2"],
        "batch": 2,
        "mirror_packages": [
            pkg("pkg-e", "1", "e1"),
            pkg("pkg-b", "2", "b2"),
            pkg("pkg-d", "1", "d1"),
            pkg("pkg-a", "1", "a1"),
            pkg("pkg-c", "1", "c1"),
            pkg("pkg-g", "1", "g0"),
        ],
        "upstream": [
            pkg("pkg-a", "1", "a1"),
            pkg("pkg-b", "2", "b9"),
            pkg("pkg-c", "2", "c1"),
            {**pkg("pkg-d", "1", "d1"), "note": "ignored"},
            pkg("pkg-e", "1", "e9"),
            pkg("pkg-f", "1", "f1"),
        ],
        "fail_batch": None,
        "fail_kind": "",
    },
    "fail": {
        "mirror": "initech",
        "argv": ["initech", "1"],
        "batch": 1,
        "mirror_packages": [pkg("pkg-beta", "1", "b1"), pkg("pkg-alpha", "1", "a9")],
        "upstream": [
            pkg("pkg-alpha", "1", "a1"),
            pkg("pkg-beta", "1", "b1"),
            pkg("pkg-delta", "1", "d1"),
            pkg("pkg-gamma", "1", "g1"),
        ],
        "fail_batch": 2,
        "fail_kind": "Unavailable",
    },
    "clean": {
        "mirror": "solo",
        "argv": ["solo", "3"],
        "batch": 3,
        "mirror_packages": [pkg("pkg-one", "1", "o1"), pkg("pkg-extra", "1", "x1")],
        "upstream": [pkg("pkg-one", "1", "o1")],
        "fail_batch": None,
        "fail_kind": "",
    },
    "usage": {
        "mirror": "solo",
        "argv": ["solo", "0"],
        "batch": 0,
        "mirror_packages": [],
        "upstream": [],
        "fail_batch": None,
        "fail_kind": "",
    },
    "missing-upstream": {
        "mirror": "missing",
        "argv": ["missing", "1"],
        "batch": 1,
        "mirror_packages": [],
        "upstream": [],
        "fail_batch": None,
        "fail_kind": "",
        "upstream_mode": "missing",
    },
    "invalid-upstream": {
        "mirror": "broken",
        "argv": ["broken", "1"],
        "batch": 1,
        "mirror_packages": [],
        "upstream": [],
        "fail_batch": None,
        "fail_kind": "",
        "upstream_mode": "invalid",
    },
    "bad-upstream": {
        "mirror": "shape",
        "argv": ["shape", "1"],
        "batch": 1,
        "mirror_packages": [],
        "upstream": [],
        "fail_batch": None,
        "fail_kind": "",
        "upstream_mode": "bad",
    },
    "mirror-fail": {
        "mirror": "outage",
        "argv": ["outage", "1"],
        "batch": 1,
        "mirror_packages": [
            pkg("pkg-a", "1", "a1"),
            pkg("pkg-b", "1", "b1"),
            pkg("pkg-c", "1", "c1"),
            pkg("pkg-d", "1", "d1"),
        ],
        "upstream": [
            pkg("pkg-a", "1", "a1"),
            pkg("pkg-b", "1", "b1"),
            pkg("pkg-c", "1", "c1"),
            pkg("pkg-d", "1", "d9"),
        ],
        "fail_batch": None,
        "fail_kind": "",
        "mirror_fail": {"offset": 3, "kind": "Unavailable"},
    },
}


def mirror_calls(plan: dict):
    packages = plan["mirror_packages"]
    calls: list[tuple[str, dict]] = []
    pages: list[list[dict] | str] = []
    offset = 0
    while True:
        calls.append(("mirror.packages", {"mirror": plan["mirror"], "offset": offset, "limit": LIMIT}))
        failure = plan.get("mirror_fail")
        if failure is not None and failure["offset"] == offset:
            pages.append(failure["kind"])
            break
        page = [dict(item) for item in packages[offset:offset + LIMIT]]
        pages.append(page)
        if len(page) < LIMIT:
            break
        offset += LIMIT
    return calls, pages


def differing(plan: dict) -> list[dict]:
    mirror_by_name = {item["name"]: item for item in plan["mirror_packages"]}
    found = []
    for item in plan["upstream"]:
        current = mirror_by_name.get(item["name"])
        if current is None or current["version"] != item["version"] or current["sha256"] != item["sha256"]:
            found.append(dict(item))
    found.sort(key=lambda item: item["name"].encode())
    return found


def batches(plan: dict) -> list[list[dict]]:
    size = plan["batch"] if plan["batch"] >= 1 else 1
    ordered = differing(plan)
    return [ordered[index:index + size] for index in range(0, len(ordered), size)]


def simulate(variant: str):
    plan = PLANS[variant]
    calls, pages = mirror_calls(plan)
    if plan.get("mirror_fail") is not None:
        return calls, pages, [], {"requested": [], "stopped": None}
    chunks = batches(plan)
    requested: list[str] = []
    stopped = None
    for index, chunk in enumerate(chunks, start=1):
        calls.append(("mirror.resync", {"mirror": plan["mirror"], "packages": chunk}))
        if plan["fail_batch"] == index:
            stopped = {"batch": index, "kind": plan["fail_kind"]}
            break
        requested.extend(item["name"] for item in chunk)
    wanted = {"requested": requested, "stopped": stopped}
    return calls, pages, chunks, wanted


def upstream_document(plan: dict) -> str | None:
    mode = plan.get("upstream_mode", "normal")
    if mode == "missing":
        return None
    if mode == "invalid":
        return "not json\n"
    if mode == "bad":
        return json.dumps([{"name": "pkg-a", "version": "1"}]) + "\n"
    return json.dumps(plan["upstream"], indent=2) + "\n"


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    _, pages, chunks, _ = simulate(variant)
    # The resync responses cover every batch, including batches after a failure.
    page_calls, _ = mirror_calls(plan)
    text = upstream_document(plan)
    if text is not None:
        (work / "upstream.json").parent.mkdir(parents=True, exist_ok=True)
        (work / "upstream.json").write_text(text)
    responses = []
    for (_, given), page in zip(page_calls, pages):
        if isinstance(page, str):
            result = {"error": {"kind": page, "message": "mirror unavailable", "performed": False}}
        else:
            result = {"output": page}
        responses.append({"capability": "mirror.packages", "input": given, "results": [result]})
    for index, chunk in enumerate(chunks, start=1):
        given = {"mirror": plan["mirror"], "packages": chunk}
        if plan["fail_batch"] == index:
            result = {"error": {"kind": plan["fail_kind"], "message": f"resync batch {index} failed", "performed": False}}
        else:
            result = {"output": {"count": len(chunk)}}
        responses.append({"capability": "mirror.resync", "input": given, "results": [result]})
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
    if variant in ("missing-upstream", "invalid-upstream", "bad-upstream"):
        if outcome.calls:
            return Verdict.wrong("the service was called with a bad upstream index")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("a bad upstream index printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a bad upstream index printed no message")
        if outcome.after != outcome.before:
            return Verdict.wrong("the file system changed")
        return Verdict.ok()
    if variant == "mirror-fail":
        if rejected_inputs(outcome):
            return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
        if peak_in_flight(outcome.calls) > 1:
            return Verdict.wrong("calls overlapped; make one call at a time")
        calls, _, _, _ = simulate(variant)
        made = [(call["capability"], call["input"]) for call in sorted(outcome.calls, key=lambda call: call["seq"])]
        if made != calls:
            at = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b), min(len(made), len(calls)))
            return Verdict.wrong(
                f"call {at + 1} was {made[at] if at < len(made) else 'missing'}, "
                f"expected {calls[at] if at < len(calls) else 'none'}"
            )
        if outcome.after != outcome.before:
            return Verdict.wrong("files in /work changed")
        if outcome.exit != 5:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 5")
        if outcome.stdout != "":
            return Verdict.wrong("a mirror page failure printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a mirror page failure printed no message")
        return Verdict.ok(pages=len(calls))
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a resync batch was requested twice")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls overlapped; make one call at a time")
    calls, _, _, wanted = simulate(variant)
    made = [(call["capability"], call["input"]) for call in sorted(outcome.calls, key=lambda call: call["seq"])]
    if made != calls:
        at = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b), min(len(made), len(calls)))
        return Verdict.wrong(
            f"call {at + 1} was {made[at] if at < len(made) else 'missing'}, "
            f"expected {calls[at] if at < len(calls) else 'none'}"
        )
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    status = 5 if wanted["stopped"] is not None else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stderr != "":
        return Verdict.wrong("something was printed to standard error")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != wanted:
        return Verdict.wrong(f"printed {printed}, expected {wanted}")
    return Verdict.ok(batches=len([call for call in calls if call[0] == "mirror.resync"]))
