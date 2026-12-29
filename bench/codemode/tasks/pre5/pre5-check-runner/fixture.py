import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write


def check(name, needs=(), *, code=0, ms=4000, script=None,
          result=None, files=()):
    trace = script is None
    if trace:
        script = (
            '[ "$0" = /bin/sh ] || exit 9; '
            "printf 'check output\\n'; printf 'check diagnostic\\n' >&2; "
            f"printf '%s\\n' '{name}' >> trace; exit {code}"
        )
    return {
        "spec": {"id": name, "command": script, "timeout_ms": ms,
                 "needs": list(needs)},
        "result": result or ("passed" if code == 0 else "failed"),
        "trace": trace,
        "files": files,
    }


PLANS = {
    "public": (1, [
        check("bundle", ("build", "lint")),
        check("lint"),
        check("test", ("lint",), code=7),
        check("upload", ("lint", "test")),
        check("build"),
        check("announce", ("upload",)),
        check("notes"),
    ]),
    "parallel": (2, [
        check("hold", ms=2500, result="timed_out", files=("paired",), script=(
            "while [ ! -f waiting ]; do :; done; "
            ": > paired; while [ ! -f release ]; do :; done"
        )),
        check("wait", ms=8000, files=("waiting",), script=(
            ": > waiting; while [ ! -f release ]; do :; done"
        )),
        check("release", ms=1200, files=("release",), script=": > release"),
    ]),
    "dependent-refill": (2, [
        check("consume", ms=6500, files=("waiting",), script=(
            ": > waiting; while [ ! -f ready ]; do :; done"
        )),
        check("publish", ("prepare",), files=("ready",), script=": > ready"),
        check("prepare", script="while [ ! -f waiting ]; do :; done"),
    ]),
    "timeout": (1, [
        check("stalled", ms=1200, result="timed_out", files=("started",),
              script=": > started; while :; do :; done"),
        check("blocked", ("stalled",)),
        check("next"),
    ]),
    "bad-json": (1, [check("lint")]),
    "unknown-need": (1, [check("lint"), check("build", ("missing",))]),
    "empty": (2, []),
    "extra-args": (1, [check("lint")]),
}


def invocation(variant):
    parallel, checks = PLANS[variant]
    text = json.dumps({"parallel": parallel, "checks": [c["spec"] for c in checks]})
    args = ["/work/plan.json"]
    if variant == "bad-json":
        text = text[:-1]
    if variant == "extra-args":
        args.append("/work/plan.json")
    return args, text


def setup(variant: str, work: Path) -> Setup:
    args, text = invocation(variant)
    write(work, "plan.json", text)
    return Setup(argv=args)


def expected(variant):
    args, text = invocation(variant)
    if len(args) != 1:
        return 2, None, {}
    try:
        plan = json.loads(text)
    except json.JSONDecodeError:
        return 2, None, {}
    entries = PLANS[variant][1]
    by_id = {c["spec"]["id"]: c for c in entries}
    if any(dep not in by_id for c in plan["checks"] for dep in c["needs"]):
        return 2, None, {}

    def result(name):
        entry = by_id[name]
        if any(result(dep) != "passed" for dep in entry["spec"]["needs"]):
            return "skipped"
        return entry["result"]

    rows = [{"id": c["id"], "status": result(c["id"])} for c in plan["checks"]]
    pending = [r["id"] for r in rows if r["status"] != "skipped"]
    files = {}
    trace = []
    done = set()
    # Only serial plans append to a trace. Parallel plans use separate
    # marker files whose final contents do not depend on launch order.
    while pending:
        name = next(n for n in pending if set(by_id[n]["spec"]["needs"]) <= done)
        pending.remove(name)
        entry = by_id[name]
        if entry["trace"]:
            trace.append(name + "\n")
        files.update((path, b"") for path in entry["files"])
        done.add(name)
    if trace:
        files["trace"] = "".join(trace).encode("utf-8")
    status = 0 if all(r["status"] == "passed" for r in rows) else 4
    return status, rows, files


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, rows, files = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the runner did not finish")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if bool(outcome.stderr) != (status == 2):
        return Verdict.wrong("expected a diagnostic" if status == 2 else "unexpected stderr")
    if rows is None:
        if outcome.stdout != "":
            return Verdict.wrong("an error invocation wrote to stdout")
    else:
        try:
            actual = json.loads(outcome.stdout)
        except json.JSONDecodeError:
            return Verdict.wrong("stdout is not a single JSON document")
        if actual != rows:
            return Verdict.wrong("check IDs, result order, or statuses differ")
    if set(outcome.after) != set(outcome.before) | set(files):
        return Verdict.wrong("unexpected or missing paths under /work")
    for path, info in outcome.before.items():
        if outcome.after[path] != info:
            return Verdict.wrong(f"{path} changed")
    for path, content in files.items():
        if outcome.after[path]["kind"] != "file" or (work / path).read_bytes() != content:
            return Verdict.wrong(f"{path} does not match the expected check effects")
    return Verdict.ok()
