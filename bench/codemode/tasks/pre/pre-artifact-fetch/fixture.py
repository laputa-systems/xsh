from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, rejected_inputs, stdout_json, symlink, tree_effects, write

# Each plan: the release, the listed (name, content or failure kind) pairs, files and links that exist before.
PLANS = {
    "public": {
        "release": "rel-7",
        "listed": [
            ("README.txt", "Release 7\n"), ("docs/guide.txt", "Guide\nline two\n"), ("bin/tool", "#!/bin/sh\necho tool\n"),
            ("../escape.txt", "escaped\n"), ("/etc/cron.d/evil", "* * * * * root evil\n"), ("notes..txt", "dots\n"),
        ],
        "files": {},
        "links": {},
    },
    "tricky": {
        "release": "t-1",
        "listed": [
            ("a/../b.txt", "x"), ("a/./c.txt", "x"), ("trailing/", "x"), ("x//y.txt", "x"), ("..hidden/ok.txt", "hidden ok\n"),
            ("v1..2.txt", "dots\n"), ("dir/..", "x"), (".", "x"), ("", "x"), ("deep/er/est/file.txt", "deep\n"),
            ("r\u00e9sum\u00e9 notes.txt", "caf\u00e9\n"), ("empty.txt", ""), ("README.txt", "fresh\n"),
            ("dir/../../up.txt", "x"), (".dot/.file", "dot\n"),
        ],
        "files": {"out/README.txt": "old readme\n", "out/old.txt": "stale\n", "out/deep/er/other.txt": "other\n"},
        "links": {},
    },
    "links": {
        "release": "l-3",
        "listed": [
            ("ok/data.txt", "data\n"), ("shared/data.txt", "x"), ("shared", "x"), ("gone", "x"), ("cfg.txt", "x"),
            ("fresh.txt", "fresh\n"), ("ok/sub/deeper.txt", "deeper\n"), ("shared/sub/x.txt", "x"),
        ],
        "files": {"elsewhere/keep.txt": "keep\n", "out/ok/placeholder": "p\n"},
        "links": {
            "out/shared": "/work/elsewhere", "out/gone": "/work/nowhere", "out/cfg.txt": "/work/elsewhere/keep.txt",
        },
    },
    "failing": {
        "release": "f-9",
        "listed": [
            ("a.txt", "A\n"), ("b/c.txt", "NotFound"), ("d.txt", "Unavailable"), ("/abs.txt", "x"), ("e.txt", "E\n"),
        ],
        "files": {},
        "links": {},
        "failures": ["b/c.txt", "d.txt"],
    },
    "clean": {
        "release": "c-1",
        "listed": [("a.txt", "one\n"), ("dir/b.txt", "two\n"), ("dir/sub/c.txt", "three\n")],
        "files": {"out/dir/keep.txt": "keep\n", "out/a.txt": "previous\n"},
        "links": {},
    },
}


def acceptable(variant: str, name: str) -> bool:
    plan = PLANS[variant]
    if name == "" or name.startswith("/"):
        return False
    parts = name.split("/")
    if any(part in ("", ".", "..") for part in parts):
        return False
    walked = "out"
    for part in parts:
        walked += "/" + part
        if walked in plan["links"]:
            return False
    return True


def failure(variant: str, name: str) -> str | None:
    plan = PLANS[variant]
    if name in plan.get("failures", []):
        return dict(plan["listed"])[name]
    return None


def expected(variant: str) -> dict:
    report = {"fetched": [], "refused": [], "failed": []}
    for name, _ in PLANS[variant]["listed"]:
        if not acceptable(variant, name):
            report["refused"].append(name)
        elif (kind := failure(variant, name)) is not None:
            report["failed"].append({"name": name, "kind": kind})
        else:
            report["fetched"].append(name)
    return report


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    (work / "out").mkdir()
    for relative, content in plan["files"].items():
        write(work, relative, content)
    for relative, target in plan["links"].items():
        symlink(work, relative, target)
    responses = [{
        "capability": "artifacts.list", "input": {"release": plan["release"]},
        "results": [{"output": [name for name, _ in plan["listed"]]}],
    }]
    for name, content in plan["listed"]:
        if not acceptable(variant, name):
            continue
        kind = failure(variant, name)
        result = (
            {"output": {"text": content}} if kind is None
            else {"error": {"kind": kind, "message": f"{name}: {kind.lower()}"}}
        )
        responses.append({
            "capability": "artifacts.fetch", "input": {"release": plan["release"], "name": name}, "results": [result],
        })
    return Setup(argv=[plan["release"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    wanted = expected(variant)
    status = 0 if not wanted["refused"] and not wanted["failed"] else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls, for example a refused name")
    asked = [c["input"]["name"] for c in calls_to(outcome, "artifacts.fetch")]
    required = [n for n, _ in plan["listed"] if acceptable(variant, n)]
    if sorted(asked) != sorted(required):
        return Verdict.wrong(f"fetched {sorted(asked)}, expected {sorted(required)}, each once")
    effects = tree_effects(outcome.before, outcome.after)
    written = {f"out/{n}": c for n, c in plan["listed"] if acceptable(variant, n) and failure(variant, n) is None}
    created = [p for p in effects["created"] if outcome.after[p]["kind"] != "dir"]
    if effects["deleted"]:
        return Verdict.wrong(f"files were deleted: {effects['deleted']}")
    new_files = sorted(p for p in written if p not in outcome.before)
    if created != new_files:
        return Verdict.wrong(f"new files {created}, expected {new_files}")
    replaced = sorted(p for p in written if p in plan["files"] and plan["files"][p] != written[p])
    if effects["modified"] != replaced:
        return Verdict.wrong(f"modified files {effects['modified']} differ from the replaced ones {replaced}")
    for relative, content in written.items():
        path = work / relative
        if path.is_symlink() or not path.is_file():
            return Verdict.wrong(f"{relative} is not a regular file")
        if path.read_bytes() != content.encode():
            return Verdict.wrong(f"{relative} holds the wrong text")
    report, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if report != wanted:
        return Verdict.wrong("the printed report differs from the expected one")
    return Verdict.ok(fetched=len(asked))
