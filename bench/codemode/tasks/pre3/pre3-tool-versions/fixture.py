import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

STUB = """#!/bin/sh
echo {name} >> /work/trace.log
if [ "$#" != 1 ] || [ "$1" != {arg} ]; then
  echo "usage: wrong arguments" >&2
  exit 2
fi
{body}
"""


def quote(text: str) -> str:
    return "'" + text.replace("'", "'\\''") + "'"


def tool(name: str, arg: str, minimum: str, want: tuple[str, str], out: str = "", err: str = "",
         code: int = 0, nap: str | None = None, hang: bool = False, timeout_ms: int = 5000) -> dict:
    lines = []
    if nap:
        lines.append(f"sleep {nap}")
    if out:
        lines.append(f"printf '%b' {quote(out)}")
    if err:
        lines.append(f"printf '%b' {quote(err)} >&2")
    lines.append("exec sleep 100" if hang else f"exit {code}")
    stub = STUB.format(name=name, arg=quote(arg), body="\n".join(lines))
    return {"name": name, "arg": arg, "min": minimum, "timeout_ms": timeout_ms, "want": want, "stub": stub,
            "path": f"/work/bin/{name}", "ran": True}


def absent(name: str) -> dict:
    return {"name": name, "arg": "--version", "min": "1", "timeout_ms": 5000, "want": ("missing", "-"),
            "stub": None, "path": f"/work/bin/{name}", "ran": False}


def plain(name: str) -> dict:
    # a file without the execute permission
    return {"name": name, "arg": "--version", "min": "1", "timeout_ms": 5000, "want": ("missing", "-"),
            "stub": "#!/bin/sh\necho 1.0.0\n", "path": f"/work/bin/{name}", "ran": False, "mode": 0o644}


# want is (status, version)
PLANS: dict[str, list[dict]] = {
    "public": [
        tool("gitx", "--version", "2.30", ("ok", "2.43.0"), out="gitx version 2.43.0\n"),
        tool("nodex", "-v", "18.0.0", ("old", "16.20.2"), out="v16.20.2\n"),
        tool("pyx", "--version", "3.9", ("ok", "3.11.4"), out="Python 3.11.4\n"),
        tool("jvm", "-version", "11", ("ok", "17.0.8"), err='openjdk version "17.0.8" 2023-07-18\n'),
        absent("ghost"),
        tool("hanger", "--version", "1", ("timeout", "-"), out="1.0.0\n", hang=True, timeout_ms=300),
    ],
    "edges": [
        tool("ten", "version", "1.9", ("ok", "1.10.0"), out="ten 1.10.0\n"),
        tool("pad", "-V", "2.0.0", ("ok", "2.0"), out="2.0\n"),
        tool("short", "-V", "2.0.1", ("old", "2.0"), out="2.0\n"),
        tool("nine", "-V", "1.10", ("old", "1.9.9"), out="1.9.9\n"),
        tool("build", "-V", "7.2", ("old", "7.1.9"), out="tool 12 (build 7.1.9-14) 8.0\n"),
        tool("four", "-V", "1.2.3.4", ("ok", "1.2.3.4"), out="v1.2.3.4-rc1\n"),
        tool("streams", "-V", "1.5", ("old", "1.0"), out="usage 1.0 compat\n", err="version 2.0.0\n"),
        tool("dated", "-V", "1", ("unknown", "-"), out="built 2024-05-01 rev 12\n"),
        tool("failing", "-V", "1", ("unknown", "-"), out="3.1.4\n", code=1),
        tool("silent", "-V", "1", ("unknown", "-")),
        plain("noexec"),
    ],
    "timeouts": [
        tool("slow", "--version", "5", ("ok", "5.0.1"), out="5.0.1\n", nap="0.4"),
        tool("stuck", "--version", "1", ("timeout", "-"), hang=True, timeout_ms=250),
        tool("late", "--version", "1", ("ok", "2.2"), out="2.2\n", nap="0.2", timeout_ms=3000),
        tool("chatty", "--version", "1", ("timeout", "-"), out="9.9.9\n", err="9.9.9\n", hang=True, timeout_ms=250),
        tool("last", "--version", "2.2", ("ok", "2.2.0"), out="2.2.0\n"),
    ],
    "clean": [
        tool("exact", "--version", "4.5.6", ("ok", "4.5.6"), out="4.5.6\n"),
        tool("newer", "--version", "0.9", ("ok", "1.0"), out="v1.0\n"),
        tool("equal", "--version", "10", ("ok", "10.0.0"), out="release 10.0.0 (stable)\n"),
    ],
    "empty": [],
}


def expected(variant: str) -> tuple[int, list[str]]:
    plan = PLANS[variant]
    lines = [f"{c['name']} {c['want'][0]} {c['want'][1]}" for c in plan]
    return (0 if all(c["want"][0] == "ok" for c in plan) else 4), lines


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    for check in plan:
        if check["stub"] is not None:
            write(work, f"bin/{check['name']}", check["stub"], mode=check.get("mode", 0o755))
    write(work, "trace.log", "")
    listed = [{"name": c["name"], "path": c["path"], "arg": c["arg"], "min": c["min"], "timeout_ms": c["timeout_ms"]}
              for c in plan]
    write(work, "tools.json", json.dumps(listed, indent=2) + "\n")
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] or effects["deleted"] or effects["modified"] not in ([], ["trace.log"]):
        return Verdict.wrong(f"unexpected file changes: {effects}")
    status, lines = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    printed = outcome.stdout.splitlines()
    if printed != lines or outcome.stdout != "".join(line + "\n" for line in lines):
        for got, want in zip(printed, lines):
            if got != want:
                return Verdict.wrong(f"printed {got!r}, expected {want!r}")
        return Verdict.wrong(f"printed {len(printed)} lines, expected {len(lines)}")
    traced = (work / "trace.log").read_text().split()
    wanted = sorted(c["name"] for c in plan if c["ran"])
    if sorted(traced) != wanted:
        return Verdict.wrong(f"the tools ran {sorted(traced)}, expected each of {wanted} exactly once")
    return Verdict.ok(tools=len(plan))
