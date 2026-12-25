import heapq
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write


def unit(name: str, *deps: str, version: str = "1.0.0") -> dict:
    return {"name": name, "version": version, "deps": list(deps)}


MANIFESTS = {
    "public": [
        unit("z-tool"),
        unit("dashboard", "widgets", "a-kit", version="2.0.0"),
        unit("a.kit"),
        unit("preview", "a-kit", "widgets"),
        unit("foundation", version="1.3.0"),
        unit("widgets", "foundation"),
        unit("a-kit"),
    ],
    "publish-failure": [
        unit("d-web", "c-api"),
        unit("z-docs", "a-base"),
        unit("c-api", "b-core", "a-base"),
        unit("e-admin", "a-base", "b-core"),
        unit("f-search", "a-base"),
        unit("b-core", "a-base"),
        unit("a-base"),
    ],
    "missing-dependency": [
        unit("alpha"),
        unit("frontend", "ui-kit"),
    ],
    "cycle": [
        unit("beta", "gamma"),
        unit("alpha"),
        unit("gamma", "beta"),
    ],
    "self-cycle": [
        unit("alpha"),
        unit("logger", "logger"),
    ],
    "empty": [],
}

PUBLISHED = {
    "public": {("foundation", "1.3.0"), ("dashboard", "1.9.0")},
    "publish-failure": {("c-api", "1.0.0")},
}

FAILURES = {
    "publish-failure": {
        ("b-core", "1.0.0"): "PermissionDenied",
        ("f-search", "1.0.0"): "Unavailable",
    },
}

ARGV = {
    "usage-missing": [],
    "usage-extra": ["workspace-public", "unexpected"],
}


def arguments(variant: str) -> list[str]:
    return list(ARGV.get(variant, [f"workspace-{variant}"]))


def key(package: dict) -> tuple[str, str]:
    return package["name"], package["version"]


def publish_result(variant: str, package: dict) -> dict:
    name, version = key(package)
    kind = FAILURES.get(variant, {}).get((name, version))
    if kind is not None:
        return {"error": {"kind": kind, "message": f"cannot publish {name}", "performed": False}}
    if (name, version) in PUBLISHED.get(variant, set()):
        return {"error": {"kind": "Conflict", "message": f"{name} is already published", "performed": False}}
    return {"output": {"name": name, "version": version}}


def setup(variant: str, work: Path) -> Setup:
    write(work, "workspace-notes.txt", "Publishing must leave local files alone.\n")
    argv = arguments(variant)
    if len(argv) != 1:
        return Setup(argv=argv, responses=[])
    packages = MANIFESTS[variant]
    responses = []

    def add(capability: str, given: dict, result: dict) -> None:
        responses.append({"capability": capability, "input": given, "results": [result]})

    add("workspace.manifest", {"workspace": argv[0]}, {"output": packages})
    for package in packages:
        name, version = key(package)
        given = {"name": name, "version": version}
        present = (name, version) in PUBLISHED.get(variant, set())
        add("registry.check", given, {"output": {"published": present}})
        add("registry.publish", given, publish_result(variant, package))
    return Setup(argv=argv, responses=responses)


def expected(variant: str):
    argv = arguments(variant)
    if len(argv) != 1:
        return [], None, 2
    calls = [("workspace.manifest", {"workspace": argv[0]}, "ok")]
    packages = {p["name"]: p for p in MANIFESTS[variant]}
    remaining = {name: len(p["deps"]) for name, p in packages.items()}
    dependents = {name: [] for name in packages}
    for name, package in packages.items():
        for dep in package["deps"]:
            if dep not in packages:
                return calls, None, 4
            dependents[dep].append(name)

    ready = [(name.encode("utf-8"), name) for name, count in remaining.items() if count == 0]
    heapq.heapify(ready)
    order = []
    while ready:
        _, name = heapq.heappop(ready)
        order.append(name)
        for child in dependents[name]:
            remaining[child] -= 1
            if remaining[child] == 0:
                heapq.heappush(ready, (child.encode("utf-8"), child))
    if len(order) != len(packages):
        return calls, None, 4

    blocked_or_failed = set()
    rows = []
    for name in order:
        package = packages[name]
        version = package["version"]
        given = {"name": name, "version": version}
        kind = None
        if blocked_or_failed.intersection(package["deps"]):
            status = "blocked"
            blocked_or_failed.add(name)
        else:
            calls.append(("registry.check", given, "ok"))
            if (name, version) in PUBLISHED.get(variant, set()):
                status = "already-published"
            else:
                kind = FAILURES.get(variant, {}).get((name, version))
                calls.append(("registry.publish", given, kind or "ok"))
                status = "published" if kind is None else "failed"
                if kind is not None:
                    blocked_or_failed.add(name)
        rows.append({**given, "status": status, "kind": kind})
    return calls, {"results": rows}, 5 if blocked_or_failed else 0


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.timed_out:
        return Verdict.wrong("program timed out")
    calls, report, status = expected(variant)
    if outcome.before != outcome.after:
        return Verdict.wrong("the final tree under /work differs from the initial tree")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    found = [
        (c.get("capability"), c.get("input"), c.get("outcome"))
        for c in sorted(outcome.calls, key=lambda c: c["seq"])
    ]
    for i in range(max(len(found), len(calls))):
        actual = found[i] if i < len(found) else None
        wanted = calls[i] if i < len(calls) else None
        if actual != wanted:
            return Verdict.wrong(f"call {i + 1}: got {actual!r}, expected {wanted!r}")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("error path wrote to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("error path did not write to standard error")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("valid manifest wrote to standard error")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("report has incorrect entries or handling order")
    return Verdict.ok(packages=len(report["results"]))
