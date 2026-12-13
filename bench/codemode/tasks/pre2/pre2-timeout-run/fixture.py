import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

PROBE = """#!/bin/sh
# probe NAME EXIT NAP [EXTRA...]: records its run, writes to both streams, naps, exits with EXIT
echo "begin $1 args=$#" >> /work/trace.log
echo "output of $1"
echo "error output of $1" >&2
if [ "$3" != "0" ]; then sleep "$3"; fi
echo "end $1" >> /work/trace.log
exit "$2"
"""

HANG = """#!/bin/sh
# hang NAME [EXTRA...]: records its run, writes to both streams, then becomes a long sleep
echo "begin $1 args=$#" >> /work/trace.log
echo "output of $1"
echo "error output of $1" >&2
exec sleep 100
"""

DIE = """#!/bin/sh
# die NAME: records its start, then kills itself
echo "begin $1 args=$#" >> /work/trace.log
kill -KILL $$
"""

PROBE_PATH = "/work/bin/probe"
DIE_PATH = "/work/bin/die"
HANG_PATH = "/work/bin/hang"
EXTRAS = ["", "two words", "$HOME", "*.txt", "a;b"]


def job(name: str, kind: str, after: list[str] | None = None, code: int = 0, nap: str = "0", extras: list[str] | None = None) -> dict:
    return {"name": name, "kind": kind, "after": after or [], "code": code, "nap": nap, "extras": extras or []}


# kind: ok, fail (exits with code), hang (sleeps far past a 500 ms timeout), die (kills itself), absent
PLANS = {
    "public": [
        job("build", "ok"),
        job("lint", "fail", code=3),
        job("test", "ok", ["build"], nap="0.2"),
        job("docs", "ok", ["lint"]),
        job("e2e", "hang", ["build", "test"]),
        job("report", "ok", ["e2e"]),
        job("crash", "die", ["build"]),
        job("pkg", "absent"),
        job("notify", "ok", ["pkg"]),
        job("cleanup", "ok"),
    ],
    "clean": [
        job("fetch", "ok"),
        job("compile", "ok", ["fetch"], nap="0.3"),
        job("package", "ok", ["fetch", "compile"]),
    ],
    "tangle": [
        job("a", "ok", extras=EXTRAS),
        job("b", "fail", code=1),
        job("c", "ok", ["a", "b"]),
        job("d", "ok", ["c"]),
        job("e", "ok", ["a"], extras=["--flag=1", ""]),
        job("f", "hang", ["e"]),
        job("g", "fail", ["a", "e"], code=255),
        job("h", "ok", ["f"]),
        job("i", "ok", ["a", "g"]),
    ],
    "invalid": [job("one", "ok"), job("two", "ok", ["three"]), job("three", "ok")],
}
INVALID = ("invalid",)
TIMEOUT_MS = {"hang": 500}
DEFAULT_TIMEOUT_MS = 4000


def command(item: dict) -> list[str]:
    kind, name = item["kind"], item["name"]
    if kind == "die":
        return [DIE_PATH, name]
    if kind == "absent":
        return ["/work/bin/not-installed", name]
    if kind == "hang":
        return [HANG_PATH, name, *item["extras"]]
    code = item["code"] if kind == "fail" else 0
    return [PROBE_PATH, name, str(code), item["nap"], *item["extras"]]


def listed(plan: list[dict]) -> list[dict]:
    return [
        {"name": j["name"], "command": command(j), "timeout_ms": TIMEOUT_MS.get(j["kind"], DEFAULT_TIMEOUT_MS), "after": j["after"]}
        for j in plan
    ]


def expected(variant: str) -> tuple[list[dict], list[str]]:
    rows: list[dict] = []
    trace: list[str] = []
    status: dict[str, str] = {}
    for item in PLANS[variant]:
        name, kind = item["name"], item["kind"]
        if any(status[dep] != "ok" for dep in item["after"]):
            status[name] = "skipped"
            rows.append({"name": name, "status": "skipped", "exit": None})
            continue
        if kind == "absent":
            status[name], row = "failed", (None,)
        else:
            trace.append(f"begin {name} args={len(command(item)) - 1}")
            if kind == "hang":
                status[name], row = "timeout", (None,)
            elif kind == "die":
                status[name], row = "failed", (None,)
            else:
                trace.append(f"end {name}")
                code = item["code"] if kind == "fail" else 0
                status[name], row = ("ok" if code == 0 else "failed"), (code,)
        rows.append({"name": name, "status": status[name], "exit": row[0]})
    return rows, trace


def setup(variant: str, work: Path) -> Setup:
    write(work, "bin/probe", PROBE, mode=0o755)
    write(work, "bin/die", DIE, mode=0o755)
    write(work, "bin/hang", HANG, mode=0o755)
    write(work, "trace.log", "")
    write(work, "jobs.json", json.dumps(listed(PLANS[variant]), indent=2) + "\n")
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] or effects["deleted"] or effects["modified"] not in ([], ["trace.log"]):
        return Verdict.wrong(f"unexpected file changes: {effects}")
    if variant in INVALID:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("an invalid file printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("an invalid file printed nothing to standard error")
        if (work / "trace.log").read_text():
            return Verdict.wrong("a job was run although the file is invalid")
        return Verdict.ok()
    rows, trace = expected(variant)
    status = 0 if all(r["status"] == "ok" for r in rows) else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    found = []
    for number, text in enumerate(outcome.stdout.splitlines(), start=1):
        try:
            found.append(json.loads(text))
        except json.JSONDecodeError:
            return Verdict.wrong(f"standard output line {number} is not JSON: {text[:40]!r}")
    if len(found) != len(rows):
        return Verdict.wrong(f"{len(found)} lines printed, expected {len(rows)}")
    for got, want in zip(found, rows):
        if got != want or isinstance(got.get("exit"), bool):
            fields = sorted(k for k in want if got.get(k) != want[k])
            return Verdict.wrong(f"job {want['name']}: {', '.join(fields) or 'shape'} differ")
    seen = (work / "trace.log").read_text().splitlines()
    if seen != trace:
        return Verdict.wrong("the jobs that ran, or their order, differ from what the rules require")
    return Verdict.ok(jobs=len(rows))
