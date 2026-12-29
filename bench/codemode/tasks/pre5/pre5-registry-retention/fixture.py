from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write


def digest(code: str) -> str:
    return "sha256:" + code * 64 if code else ""


PAGES = {
    "public": [
        [("old-z", 2, "3"), ("v2", 80, "8")],
        [],
        [
            ("v3", 100, "9"), ("old-a", 4, "3"), ("old-m", 7, "2"),
            ("Old-b", 3, "1"), ("V2-alt", 80, "8"),
        ],
    ],
    "kept-alias": [
        [("old", 5, "7"), ("previous", 50, "6"), ("legacy", 1, "2")],
        [("stable", 60, "7")],
    ],
    "removal-failures": [
        [
            ("v2", 80, "8"), ("v3", 100, "9"), ("old-d", 6, "3"),
            ("old-b", 4, "2"), ("old-c", 5, "2"), ("old-a", 3, "1"),
            ("old-e", 7, "4"),
        ],
    ],
    "malformed": [
        [("v2", 80, "8"), ("v3", 100, "9"), ("old", 5, "1")],
        [("imported", 8, "")],
        [("archive", 2, "4")],
    ],
    "empty": [[]],
    "singleton": [[("stable", 60, "7")]],
}

TAG_ERRORS = {"removal-failures": {"old-b": "PermissionDenied"}}
MANIFEST_ERRORS = {"removal-failures": {digest("3"): "Unavailable"}}
USAGE_ARGS = {"usage-missing": [], "usage-extra": ["build/worker", "build/extra"]}
REPOSITORIES = {"removal-failures": "stage/worker", "singleton": "build/helper"}


def repository_for(variant: str) -> str:
    return REPOSITORIES.get(variant, "build/worker")


def cursor(index: int) -> str:
    return "" if index == 0 else f"resume-{index + 17}"


def setup(variant: str, work: Path) -> Setup:
    write(work, "registry-notes.txt", "The registry listing is available through the service.\n")
    if variant in USAGE_ARGS:
        return Setup(argv=list(USAGE_ARGS[variant]), responses=[])

    repository = repository_for(variant)
    responses = []

    def add(capability, fields, output, kind=None):
        result = {"output": output} if kind is None else {
            "error": {"kind": kind, "message": "Removal refused", "performed": False}
        }
        responses.append({
            "capability": capability,
            "input": {"repository": repository, **fields},
            "results": [result],
        })

    pages = PAGES[variant]
    for i, page in enumerate(pages):
        add("tags.page", {"cursor": cursor(i)}, {
            "tags": [
                {"name": name, "pushedAt": at, "digest": digest(code)}
                for name, at, code in page
            ],
            "next": cursor(i + 1) if i + 1 < len(pages) else "",
        })

    tag_errors = TAG_ERRORS.get(variant, {})
    manifest_errors = MANIFEST_ERRORS.get(variant, {})
    digests = set()
    for page in pages:
        for name, _, code in page:
            add("tags.remove", {"tag": name}, {"tag": name}, tag_errors.get(name))
            if code:
                digests.add(digest(code))
    for value in sorted(digests, key=str.encode):
        add("manifests.remove", {"digest": value}, {"digest": value}, manifest_errors.get(value))

    return Setup(argv=[repository], responses=responses)


def expected(variant: str):
    calls = []
    if variant in USAGE_ARGS:
        return calls, None, 2

    repository = repository_for(variant)

    def call(capability, outcome="ok", **fields):
        calls.append((capability, {"repository": repository, **fields}, outcome))

    rows = []
    for i, page in enumerate(PAGES[variant]):
        call("tags.page", cursor=cursor(i))
        if any(not code for _, _, code in page):
            return calls, None, 4
        rows.extend(page)

    ranked = sorted(rows, key=lambda row: (-row[1], row[0].encode()))
    by_name = {name: digest(code) for name, _, code in rows}
    kept = [row[0] for row in ranked[:2]]
    report = {"kept": kept, "removedTags": [], "removedDigests": [], "failures": []}
    remaining = set(by_name)
    tag_errors = TAG_ERRORS.get(variant, {})
    for tag in sorted(remaining.difference(kept), key=str.encode):
        kind = tag_errors.get(tag)
        call("tags.remove", kind or "ok", tag=tag)
        if kind:
            report["failures"].append({"stage": "tag", "target": tag, "kind": kind})
        else:
            remaining.remove(tag)
            report["removedTags"].append(tag)

    live = {by_name[tag] for tag in remaining}
    manifest_errors = MANIFEST_ERRORS.get(variant, {})
    for value in sorted(set(by_name.values()) - live, key=str.encode):
        kind = manifest_errors.get(value)
        call("manifests.remove", kind or "ok", digest=value)
        if kind:
            report["failures"].append({"stage": "manifest", "target": value, "kind": kind})
        else:
            report["removedDigests"].append(value)
    return calls, report, 5 if report["failures"] else 0


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, report, status = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program did not finish")
    if outcome.before != outcome.after:
        return Verdict.wrong("files in /work changed")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    made = [
        (c.get("capability"), c.get("input"), c.get("outcome"))
        for c in sorted(outcome.calls, key=lambda c: c["seq"])
    ]
    if made != calls:
        at = next((i for i, pair in enumerate(zip(made, calls)) if pair[0] != pair[1]),
                  min(len(made), len(calls)))
        got = made[at] if at < len(made) else "missing"
        want = calls[at] if at < len(calls) else "no further call"
        return Verdict.wrong(f"call {at + 1}: got {got}, expected {want}")
    if outcome.exit != status:
        return Verdict.wrong(f"expected exit status {status}, got {outcome.exit}")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("an input error wrote to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("the input error diagnostic was missing")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("a completed run wrote to standard error")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if not isinstance(printed, dict) or printed.keys() != report.keys():
        return Verdict.wrong("report fields do not match the specification")
    for key, wanted in report.items():
        if printed[key] != wanted:
            return Verdict.wrong(f"incorrect report field: {key}")
    return Verdict.ok()
