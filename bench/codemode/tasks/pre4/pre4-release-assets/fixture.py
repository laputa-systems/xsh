import hashlib
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json, symlink, write

PLANS = {
    "public": {
        "release": "rel-1",
        "existing": [("a.bin", "alpha\n"), ("c.bin", "x")],
        "local": [("a.bin", "alpha\n"), ("b.bin", "beta"), ("c.bin", "gamma!!!")],
        "dirs": [],
        "links": {},
        "failures": {},
    },
    "same-size": {
        "release": "rel-2",
        "existing": [("dup.bin", "old-content\n")],
        "local": [("dup.bin", "new-content\n")],
        "dirs": [],
        "links": {},
        "failures": {},
    },
    "order": {
        "release": "rel-3",
        "existing": [],
        "local": [("a.bin", "x" * 30), ("b.bin", "y" * 20), ("c.bin", "z" * 10)],
        "dirs": [],
        "links": {},
        "failures": {},
    },
    "failure": {
        "release": "rel-4",
        "existing": [],
        "local": [("a.bin", "a"), ("b.bin", "bb"), ("c.bin", "ccc")],
        "dirs": [],
        "links": {},
        "failures": {"b.bin": "Unavailable"},
    },
    "empty": {
        "release": "rel-5",
        "existing": [("old.bin", "old")],
        "local": [],
        "dirs": ["nested"],
        "nested": {"nested/hidden.bin": "hidden\n"},
        "links": {"link.bin": "nowhere"},
        "failures": {},
    },
}


def asset_of(name: str, content: str) -> dict:
    data = content.encode()
    return {"name": name, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}


def walk(variant: str) -> tuple[list[tuple[str, dict]], dict, int]:
    plan = PLANS[variant]
    release = plan["release"]
    existing = {name: asset_of(name, content) for name, content in plan["existing"]}
    local = [asset_of(name, content) for name, content in plan["local"]]
    calls: list[tuple[str, dict]] = [("assets.list", {"release": release})]
    uploaded: list[str] = []
    skipped: list[str] = []
    failed: list[dict] = []
    for asset in sorted(local, key=lambda item: item["name"].encode()):
        old = existing.get(asset["name"])
        if old is not None and old["size"] == asset["size"] and old["sha256"] == asset["sha256"]:
            skipped.append(asset["name"])
            continue
        calls.append(("assets.upload", {
            "release": release, "name": asset["name"], "size": asset["size"], "sha256": asset["sha256"],
        }))
        kind = plan["failures"].get(asset["name"])
        if kind is not None:
            failed.append({"name": asset["name"], "kind": kind})
            break
        uploaded.append(asset["name"])
    published = False
    if not failed:
        calls.append(("releases.publish", {"release": release}))
        published = True
    report = {"uploaded": uploaded, "skipped": skipped, "failed": failed, "published": published}
    return calls, report, 4 if failed else 0


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    calls, _, _ = walk(variant)
    assets_dir = work / "assets"
    assets_dir.mkdir(parents=True, exist_ok=True)
    for name in plan["dirs"]:
        (assets_dir / name).mkdir(parents=True, exist_ok=True)
    for relative, content in plan.get("nested", {}).items():
        write(work, f"assets/{relative}", content)
    for name, content in plan["local"]:
        write(work, f"assets/{name}", content)
    for name, target in plan["links"].items():
        symlink(work, f"assets/{name}", target)
    existing = [asset_of(name, content) for name, content in plan["existing"]]
    responses = [{
        "capability": "assets.list", "input": {"release": plan["release"]},
        "results": [{"output": existing}],
    }]
    for capability, given in calls[1:]:
        if capability == "assets.upload":
            kind = plan["failures"].get(given["name"])
            if kind is not None:
                result = {"error": {"kind": kind, "message": f"{given['name']}: {kind}", "performed": False}}
            else:
                result = {"output": {
                    "name": given["name"], "size": given["size"], "sha256": given["sha256"],
                }}
        else:
            result = {"output": {"release": plan["release"], "state": "published"}}
        responses.append({"capability": capability, "input": given, "results": [result]})
    return Setup(argv=[plan["release"]], responses=responses)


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
    calls, report, status = walk(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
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
    return Verdict.ok(calls=len(found), uploads=len(calls_to(outcome, "assets.upload")))
