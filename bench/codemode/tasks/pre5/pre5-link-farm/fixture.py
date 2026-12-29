from collections import defaultdict
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, symlink, write


PLANS = {
    "public": {
        "selection": "zeta\nalpha\nzeta\nlocal docs",
        "packages": {
            "zeta": ["bin/z-tool", "lib/ready", "lib/share/z.txt", "empty/"],
            "alpha": ["bin/a-tool", "lib/already", "lib/share/z.txt.bak"],
            "local docs": ["share/doc/local/readme.txt"],
            "spare": ["bin/local", "share/extra"],
        },
        "files": ["bin/local"],
        "links": {
            "lib/ready": "/work/packages/zeta/lib/ready",
            "lib/already": "/work/packages/alpha/lib/already",
        },
    },
    "duplicate-destinations": {
        "selection": "tools\nsuite\n",
        "packages": {
            "tools": ["bin/zip", "bin/check"],
            "suite": ["bin/check", "bin/zip"],
        },
        "links": {"bin/zip": "/work/packages/tools/bin/zip"},
    },
    "source-prefix": {
        "selection": "viewer\nmanual\n",
        "packages": {
            "viewer": ["lib/view"],
            "manual": ["lib/view/help.txt"],
        },
    },
    "blocked-target": {
        "selection": "tools\nextras\n",
        "packages": {
            "tools": [
                "s", "q", "m", "f/child", "d", "b/nested/child",
                "a/new", "z/new", "h/shared", "j/tool",
            ],
            "extras": ["h/shared", "j/tool/help"],
        },
        "files": ["d", "f", "spare/nested/keep"],
        "dirs": ["m"],
        "links": {
            "b": "spare",
            "q": "missing",
            "s": "../packages/tools/s",
        },
    },
    "blank-line": {
        "selection": "tools\n\n",
        "packages": {"tools": ["bin/tool"]},
    },
    "unknown-package": {
        "selection": "tools\nextras\r\n",
        "packages": {"tools": ["bin/tool"], "extras": ["bin/extra"]},
    },
    "empty": {
        "selection": "",
        "packages": {"tools": ["bin/tool"]},
        "files": ["keep"],
    },
    "usage": {
        "argv": ["tools"],
        "selection": "tools\n",
        "packages": {"tools": ["bin/tool"]},
    },
}


def parents(path: str) -> list[str]:
    return [path[:i] for i, char in enumerate(path) if char == "/"]


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    (work / "packages").mkdir()
    (work / "target").mkdir()
    write(work, "selection.txt", plan["selection"])
    for name, entries in plan["packages"].items():
        root = work / "packages" / name
        root.mkdir()
        for entry in entries:
            if entry.endswith("/"):
                (root / entry).mkdir(parents=True, exist_ok=True)
            else:
                write(root, entry, f"{name}: {entry}\n")
    for path in plan.get("dirs", []):
        (work / "target" / path).mkdir(parents=True, exist_ok=True)
    for path in plan.get("files", []):
        write(work, f"target/{path}", f"local: {path}\n")
    for path, text in plan.get("links", {}).items():
        symlink(work, f"target/{path}", text)
    return Setup(argv=plan.get("argv", []))


def expected(variant: str) -> tuple[int, dict | None, dict[str, dict]]:
    plan = PLANS[variant]
    selection = plan["selection"]
    names = selection.split("\n") if selection else []
    if selection.endswith("\n"):
        names.pop()
    if plan.get("argv") or any(name not in plan["packages"] for name in names):
        return 2, None, {}

    proposals = defaultdict(list)
    for name in set(names):
        for path in plan["packages"][name]:
            if not path.endswith("/"):
                proposals[path].append(f"/work/packages/{name}/{path}")

    links = plan.get("links", {})
    files = set(plan.get("files", []))
    dirs = set(plan.get("dirs", []))
    for path in dirs | files | links.keys():
        dirs.update(parents(path))
    prefixes = {parent for path in proposals for parent in parents(path)}
    occupied = dirs | files | links.keys()

    conflicts = []
    created = []
    unchanged = []
    additions = {}
    for path in sorted(proposals, key=lambda p: p.encode("utf-8")):
        sources = proposals[path]
        source = sources[0]
        if (
            len(sources) > 1
            or path in prefixes
            or any(parent in files or parent in links for parent in parents(path))
            or (path in occupied and links.get(path) != source)
        ):
            conflicts.append(path)
        elif path in links:
            unchanged.append(path)
        else:
            created.append(path)
            additions[f"target/{path}"] = {"kind": "symlink", "target": source}
            for parent in parents(path):
                if parent not in dirs:
                    additions[f"target/{parent}"] = {"kind": "dir"}

    if conflicts:
        return 4, {"conflicts": conflicts}, {}
    return 0, {"created": created, "unchanged": unchanged}, additions


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, printed, additions = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("program did not finish")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if bool(outcome.stderr) != (status == 2):
        return Verdict.wrong("expected a diagnostic on stderr" if status == 2 else "unexpected stderr")
    if printed is None:
        if outcome.stdout != "":
            return Verdict.wrong("invalid input produced stdout")
    else:
        actual, error = stdout_json(outcome)
        if error:
            return Verdict.wrong(error)
        if actual != printed:
            return Verdict.wrong("reported paths or their order differ from the expected result")

    for path, info in outcome.before.items():
        if outcome.after.get(path) != info:
            return Verdict.wrong(f"existing entry changed: {path}")
    for path in outcome.after.keys() - outcome.before.keys():
        if path not in additions:
            return Verdict.wrong(f"unexpected new entry: {path}")
    for path, info in additions.items():
        actual = outcome.after.get(path)
        if actual is None:
            return Verdict.wrong(f"missing new entry: {path}")
        if any(actual.get(key) != value for key, value in info.items()):
            return Verdict.wrong(f"wrong entry kind or link text: {path}")
    return Verdict.ok()
