import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

TOOL = """#!/bin/sh
# tool NAME EXIT NAP TEXT: records its run, naps, prints TEXT (with \\n escapes expanded), exits with EXIT
echo "begin $1" >> /work/trace.log
if [ "$3" != "0" ]; then sleep "$3"; fi
printf '%b' "$4"
echo "end $1" >> /work/trace.log
exit "$2"
"""

COUNT = """#!/bin/sh
printf 'argc=%s\\n' "$#"
for arg in "$@"; do printf '<%s>\\n' "$arg"; done
"""

TOOL_PATH = "/work/bin/tool"
COUNT_PATH = "/work/bin/count"


def tool(name: str, code: int, nap: str, text: str, timeout_ms: int, want: tuple) -> dict:
    return {"name": name, "argv": [TOOL_PATH, name, str(code), nap, text], "timeout_ms": timeout_ms,
            "want": want, "traced": True}


def plain(name: str, argv: list[str], timeout_ms: int, want: tuple) -> dict:
    return {"name": name, "argv": argv, "timeout_ms": timeout_ms, "want": want, "traced": False}


# want is (exit, timed_out, first_line)
PLANS = {
    "public": [
        tool("ok-lines", 0, "0", "alpha\\nbeta\\n", 5000, (0, False, "alpha")),
        tool("fails", 3, "0", "oops\\n", 5000, (3, False, "oops")),
        tool("silent", 0, "0", "", 5000, (0, False, "")),
        plain("hang", ["sleep", "100"], 300, (None, True, "")),
        plain("absent", ["/work/bin/not-installed", "x"], 5000, (None, False, "")),
        tool("slow-ok", 0, "0.4", "late\\n", 5000, (0, False, "late")),
    ],
    "quoting": [
        tool("words", 0, "0", "two words  and  spaces\\n", 5000, (0, False, "two words  and  spaces")),
        tool("meta", 5, "0", "*.txt $HOME `id` ; & | < > ' \"q\" (x)\\n", 5000,
             (5, False, "*.txt $HOME `id` ; & | < > ' \"q\" (x)")),
        tool("blank", 0, "0", "\\nsecond\\n", 5000, (0, False, "")),
        tool("no-newline", 0, "0", "no newline", 5000, (0, False, "no newline")),
        plain("args", [COUNT_PATH, "", " ", "a  b", ""], 5000, (0, False, "argc=4")),
        plain("stderr-only", ["/bin/sh", "-c", "echo only-stderr >&2"], 5000, (0, False, "")),
        plain("stderr-too", ["/bin/sh", "-c", "echo noise >&2; echo out; exit 2"], 5000, (2, False, "out")),
    ],
    "stuck": [
        plain("long", ["seq", "1", "60000"], 10000, (0, False, "1")),
        tool("nap1", 0, "0.3", "one\\n", 5000, (0, False, "one")),
        plain("stuck1", ["sleep", "100"], 250, (None, True, "")),
        tool("nap2", 9, "0.3", "two\\n", 5000, (9, False, "two")),
        plain("stuck2", ["sleep", "100"], 250, (None, True, "")),
        tool("nap3", 0, "0.3", "three\\n", 5000, (0, False, "three")),
    ],
    "clean": [
        tool("seven", 7, "0", "seven\\n", 5000, (7, False, "seven")),
        plain("gone", ["/work/bin/not-installed"], 5000, (None, False, "")),
        tool("fine", 0, "0", "fine\\n", 5000, (0, False, "fine")),
        plain("false", ["false"], 5000, (1, False, "")),
    ],
    "empty": [],
}


def listed(plan: list[dict]) -> list[dict]:
    return [{"name": c["name"], "argv": c["argv"], "timeout_ms": c["timeout_ms"]} for c in plan]


def expected(variant: str) -> tuple[list[dict], int, list[str]]:
    plan = PLANS[variant]
    rows = [{"name": c["name"], "exit": c["want"][0], "timed_out": c["want"][1], "first_line": c["want"][2]}
            for c in plan]
    status = 4 if any(r["timed_out"] for r in rows) else 0
    trace = []
    for c in plan:
        if c["traced"]:
            trace += [f"begin {c['name']}", f"end {c['name']}"]
    return rows, status, trace


def setup(variant: str, work: Path) -> Setup:
    write(work, "bin/tool", TOOL, mode=0o755)
    write(work, "bin/count", COUNT, mode=0o755)
    write(work, "trace.log", "")
    write(work, "matrix.json", json.dumps(listed(PLANS[variant]), indent=2) + "\n")
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    rows, status, trace = expected(variant)
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] != ["matrix-results.json"] or effects["deleted"]:
        return Verdict.wrong(f"unexpected file changes: {effects}")
    if effects["modified"] not in ([], ["trace.log"]):
        return Verdict.wrong(f"unexpected modified files: {effects['modified']}")
    try:
        found = json.loads((work / "matrix-results.json").read_text())
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        return Verdict.wrong(f"matrix-results.json is not JSON: {error}")
    if not isinstance(found, list) or len(found) != len(rows):
        return Verdict.wrong("matrix-results.json does not hold one result per command")
    for got, want in zip(found, rows):
        if got != want or not isinstance(got, dict) or isinstance(got.get("exit"), bool):
            fields = sorted(k for k in want if not isinstance(got, dict) or got.get(k) != want[k])
            return Verdict.wrong(f"command {want['name']}: {', '.join(fields) or 'shape'} differ")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    seen = (work / "trace.log").read_text().splitlines()
    if seen != trace:
        return Verdict.wrong("the commands did not run one after another, in order")
    return Verdict.ok(commands=len(rows))
