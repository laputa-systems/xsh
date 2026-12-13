from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_jsonl, symlink, write

ROOT = "/work/root"

# Regular files, as paths under /work, and symbolic links as (path under /work, target text).
PLANS = {
    "public": {
        "files": [
            "root/README", "root/lib/tool.sh", "root/releases/1/app", "root/releases/2/app", "root/.cache/keep",
            "outside/hosts", "shared-data/index",
        ],
        "links": [
            ("root/bin/tool", "../lib/tool.sh"),
            ("root/current", "releases/2"),
            ("root/docs/readme", "/work/root/README"),
            ("root/etc/hosts", "/work/outside/hosts"),
            ("root/etc/old.conf", "../conf/old.conf"),
            ("root/data/shared", "/work/shared-data"),
            ("root/.cache/stale", "../gone"),
        ],
        "expected": [
            ("data/shared", "outside"), ("etc/hosts", "outside"), ("etc/old.conf", "missing"),
            (".cache/stale", "missing"),
        ],
    },
    "chains": {
        "files": [
            "root/inner/file", "root/deep/er/leaf", "outside/target", "outside/dir/file", "root-old/file",
            "root/real/data",
        ],
        "links": [
            ("root/a1", "a2"), ("root/a2", "a3"), ("root/a3", "/work/outside/target"),
            ("root/b1", "b2"), ("root/b2", "gone"),
            ("root/loop1", "loop2"), ("root/loop2", "loop1"),
            ("root/back", "/work/outside/return"),
            ("outside/return", "/work/root/inner"),
            ("root/sib", "/work/root-old/file"),
            ("root/up", ".."),
            ("root/deep/er/home", "../.."),
            ("root/deep/er/away", "../../../outside/target"),
            ("root/inner/dirlink", "/work/outside/dir"),
            ("root/inner/via", "dirlink/file"),
            ("root/inner/viamissing", "dirlink/nofile"),
            ("outside/dir/bad", "nowhere"),
            ("root/self", "/work/root"),
            ("root/dotted", "real/../real/./data"),
            ("root/escape-and-return", "../root/real/data"),
        ],
        "expected": [
            ("a1", "outside"), ("a2", "outside"), ("a3", "outside"), ("b1", "missing"), ("b2", "missing"),
            ("deep/er/away", "outside"), ("inner/via", "outside"), ("inner/viamissing", "missing"),
            ("inner/dirlink", "outside"), ("loop1", "missing"), ("loop2", "missing"), ("sib", "outside"),
            ("up", "outside"),
        ],
    },
    "order": {
        "files": ["root/a/inside", "root/my docs/note", "root/z/x", "outside/hosts", "root/-flag/f"],
        "links": [
            ("root/a/z", "/work/outside/hosts"),
            ("root/a-b", "nowhere"),
            ("root/a.b", "/work/outside/hosts"),
            ("root/a/a", "inside"),
            ("root/my docs/r\u00e9sum\u00e9 link", "/work/outside/hosts"),
            ("root/my docs/ok link", "note"),
            ("root/-flag/g", "../z/missing file"),
            ("root/Z", "/work/outside"),
            ("root/z/x2", "x"),
        ],
        "expected": [
            ("-flag/g", "missing"), ("Z", "outside"), ("a-b", "missing"), ("a.b", "outside"), ("a/z", "outside"),
            ("my docs/r\u00e9sum\u00e9 link", "outside"),
        ],
    },
    "clean": {
        "files": ["root/app/main", "root/app/lib/util", "outside/spare"],
        "links": [
            ("root/app/current", "lib"),
            ("root/app/lib/up", "../main"),
            ("root/top", "app/lib/util"),
            ("root/app/root", ".."),
            ("root/app/lib/viaroot", "/work/root/app/main"),
            ("outside/dangling", "nowhere"),
        ],
        "expected": [],
    },
}


def expected(variant: str) -> list[dict]:
    rows = [{"path": path, "problem": problem} for path, problem in PLANS[variant]["expected"]]
    return sorted(rows, key=lambda row: row["path"].encode())


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    for name in plan["files"]:
        write(work, name, f"{name}\n")
    (work / "root").mkdir(exist_ok=True)
    for path, target in plan["links"]:
        symlink(work, path, target)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    wanted = expected(variant)
    status = 4 if wanted else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.before != outcome.after:
        return Verdict.wrong("the tree under /work changed")
    rows, problem = stdout_jsonl(outcome)
    if problem:
        return Verdict.wrong(problem)
    if rows != wanted:
        found = [r.get("path") if isinstance(r, dict) else r for r in rows]
        return Verdict.wrong(f"the report differs from the expected lines; paths printed: {found}")
    return Verdict.ok(reported=len(wanted))
