import os
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

ROOT_MODE = 0o755

# Each service maps to its `run` entry (a mode for a regular file, "dir", "link", or None)
# and the text of its `depends` file (None when the file is absent).
PLANS = {
    "public": {
        "root_files": ["README"],
        "services": {
            "api": {"run": 0o755, "depends": "db\n"},
            "db": {"run": 0o755, "depends": None},
            "web": {"run": 0o750, "depends": "api\n"},
        },
        "argv": ["/work/services"],
        "usage": False,
    },
    "execbits": {
        "root_files": [],
        "root_links": [("link-svc", "../stray-target")],
        "stray_dirs": ["stray-target"],
        "services": {
            "svc-dir": {"run": "dir", "depends": None},
            "svc-exec": {"run": 0o711, "depends": None},
            "svc-link": {"run": "link", "depends": None},
            "svc-missing": {"run": None, "depends": None},
            "svc-noexec": {"run": 0o644, "depends": None},
        },
        "argv": ["/work/services"],
        "usage": False,
    },
    "dangling": {
        "root_files": ["notes.txt"],
        "services": {
            "api": {"run": 0o755, "depends": "  db \n\n\tzeta\napha\nzeta\n"},
            "db": {"run": 0o755, "depends": None},
            "worker": {"run": 0o755, "depends": "api\nother\n"},
            ".hidden": {"run": 0o755, "depends": "ghost\n"},
        },
        "argv": ["/work/services"],
        "usage": False,
    },
    "cycles": {
        "root_files": [],
        "services": {
            "a": {"run": 0o755, "depends": "b\n"},
            "b": {"run": 0o755, "depends": "c\n"},
            "c": {"run": 0o755, "depends": "a\n"},
            "ok": {"run": 0o755, "depends": "tail\n"},
            "self": {"run": 0o755, "depends": "self\n"},
            "tail": {"run": 0o755, "depends": "a\n"},
        },
        "argv": ["/work/services"],
        "usage": False,
    },
    "usage": {
        "root_files": [],
        "services": {
            "api": {"run": 0o644, "depends": None},
        },
        "argv": ["/work/services", "/work/extra"],
        "usage": True,
    },
    "not-dir": {
        "root_files": [],
        "services": {},
        "argv": ["/work/services"],
        "usage": True,
        "root_file": True,
    },
    "depends-link": {
        "root_files": [],
        "services": {
            "api": {"run": 0o755, "depends": None, "depends_link": "run"},
        },
        "argv": ["/work/services"],
        "usage": True,
    },
}


def dependencies(text: str) -> list[str]:
    words: list[str] = []
    for line in text.split("\n"):
        name = line.strip(" \t")
        if name and name not in words:
            words.append(name)
    return words


def in_cycle(name: str, edges: dict[str, list[str]]) -> bool:
    seen: set[str] = set()
    queue = [name]
    while queue:
        current = queue.pop(0)
        for dep in edges.get(current, []):
            if dep == name:
                return True
            if dep not in seen:
                seen.add(dep)
                queue.append(dep)
    return False


def findings(plan: dict) -> list[str]:
    services = plan["services"]
    names = sorted(services, key=lambda name: name.encode())
    deps = {name: dependencies(services[name]["depends"] or "") for name in names}
    edges = {name: [dep for dep in deps[name] if dep in services] for name in names}
    lines: list[str] = []
    for name in names:
        service = services[name]
        run = service["run"]
        if not isinstance(run, int):
            lines.append(f"missing-run {name}")
        elif run & 0o111 == 0:
            lines.append(f"not-executable {name}")
        for dep in deps[name]:
            if dep not in services:
                lines.append(f"dangling {name} {dep}")
        if in_cycle(name, edges):
            lines.append(f"cycle {name}")
    return lines


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    if plan.get("root_file"):
        write(work, "services", "not a directory\n")
        return Setup(argv=list(plan["argv"]))
    root = work / "services"
    root.mkdir()
    root.chmod(ROOT_MODE)
    for name in plan["root_files"]:
        write(work, f"services/{name}", "x\n")
    for name in plan.get("stray_dirs", []):
        target = work / name
        target.mkdir()
        target.chmod(ROOT_MODE)
    for name, target in plan.get("root_links", []):
        symlink(work, f"services/{name}", target)
    for name, service in plan["services"].items():
        directory = root / name
        directory.mkdir()
        directory.chmod(0o755)
        run = service["run"]
        if run == "dir":
            (directory / "run").mkdir()
            (directory / "run").chmod(0o755)
        elif run == "link":
            symlink(work, f"services/{name}/run", "../../README")
        elif isinstance(run, int):
            write(work, f"services/{name}/run", "#!/bin/sh\n", mode=run)
        depends = service["depends"]
        if depends is not None:
            write(work, f"services/{name}/depends", depends)
        link = service.get("depends_link")
        if link is not None:
            symlink(work, f"services/{name}/depends", link)
    return Setup(argv=list(plan["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if plan["usage"]:
        if outcome.after != outcome.before:
            return Verdict.wrong("the tree changed after a usage error")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        return Verdict.ok()
    if outcome.after != outcome.before:
        return Verdict.wrong("the file system changed")
    lines = findings(plan)
    wanted = 4 if lines else 0
    if outcome.exit != wanted:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {wanted}")
    if outcome.stderr != "":
        return Verdict.wrong("the program wrote to standard error")
    printed = outcome.stdout.splitlines()
    if printed != lines or (lines and not outcome.stdout.endswith("\n")):
        return Verdict.wrong(f"printed {printed[:12]}, expected {lines[:12]}")
    return Verdict.ok(findings=len(lines))
