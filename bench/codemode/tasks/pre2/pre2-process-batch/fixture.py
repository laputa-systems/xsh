from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, tree_effects, write

CHECK = """#!/bin/sh
for last; do :; done
tab=$(printf '\\t')
line=start
for arg; do line="$line$tab$arg"; done
printf '%s\\n' "$line" >> /work/.batch/runs.log
printf 'checking %s\\n' "$last"
printf 'warning for %s\\n' "$last" >&2
sleep 0.4
read -r word number < "$last"
printf 'end\\t%s\\n' "$last" >> /work/.batch/runs.log
case "$word" in
  exit) exit "$number" ;;
  term) kill -TERM $$ ;;
esac
exit 0
"""

CHECKER = "/work/bin/check"

PLANS = {
    "public": {
        "command": [CHECKER, "--level=2", "two words", ""],
        "files": {
            "B-report.txt": "exit 3\n",
            "a.txt": "ok\n",
            "c d.txt": "ok\n",
            ".hidden": "exit 255\n",
            "10": "ok\n",
            "9": "exit 7\n",
            "kill.me": "term\n",
        },
        "ignored": {"sub/inner.txt": "exit 1\n"},
        "links": {"link.txt": "a.txt"},
    },
    "literal": {
        "command": [CHECKER, "*.txt", "$HOME", "a;b", "'q'"],
        "files": {"one.txt": "ok\n", "two.txt": "ok\n", "three.txt": "ok\n", "four.txt": "ok\n", "five.txt": "ok\n"},
        "ignored": {},
        "links": {},
    },
    "missing": {
        "command": ["/work/bin/not-installed", "--flag"],
        "files": {"x": "ok\n", "y": "ok\n", "z": "ok\n", "w": "ok\n"},
        "ignored": {},
        "links": {},
    },
    "usage": {
        "command": [],
        "files": {"x": "ok\n", "y": "ok\n"},
        "ignored": {},
        "links": {},
    },
}


def status_of(command: list[str], content: str) -> int | None:
    if command[0] != CHECKER:
        return None
    word, _, number = content.partition("\n")[0].partition(" ")
    if word == "exit":
        return int(number)
    if word == "term":
        return None
    return 0


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "bin/check", CHECK, mode=0o755)
    write(work, ".batch/runs.log", "")
    for name, content in plan["files"].items():
        write(work, f"in/{name}", content)
    for name, content in plan["ignored"].items():
        write(work, f"in/{name}", content)
    for name, target in plan["links"].items():
        symlink(work, f"in/{name}", target)
    return Setup(argv=list(plan["command"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    command = plan["command"]
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] or effects["deleted"] or set(effects["modified"]) - {".batch/runs.log"}:
        return Verdict.wrong(f"files were created, deleted or modified: {effects}")
    if not command:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty after a usage error")
        if not outcome.stderr.strip():
            return Verdict.wrong("no usage message on standard error")
        return Verdict.ok()
    names = sorted(plan["files"], key=lambda n: n.encode())
    wanted = [{"file": n, "exit": status_of(command, plan["files"][n])} for n in names]
    running = peak = 0
    started: dict[str, list[str]] = {}
    for line in (work / ".batch" / "runs.log").read_text().splitlines():
        kind, _, rest = line.partition("\t")
        if kind == "start":
            running += 1
            peak = max(peak, running)
            argv = rest.split("\t")
            started.setdefault(argv[-1], []).append("\t".join(argv[:-1]))
        else:
            running -= 1
    if command[0] == CHECKER:
        for name in names:
            runs = started.get(f"/work/in/{name}", [])
            if len(runs) != 1:
                return Verdict.wrong(f"{name} was run {len(runs)} times, expected once", peak=peak)
            if runs[0].split("\t") != command[1:]:
                return Verdict.wrong(f"{name} was run with the arguments {runs[0].split(chr(9))!r}", peak=peak)
        if len(started) != len(names):
            return Verdict.wrong("the command ran for files that are not in the directory", peak=peak)
        if peak > 3:
            return Verdict.wrong(f"{peak} runs overlapped, more than 3", peak=peak)
        if peak < 3:
            return Verdict.wrong(f"at most {peak} runs overlapped, the limit is 3", peak=peak)
    import json
    rows = []
    for number, line in enumerate(outcome.stdout.splitlines(), start=1):
        try:
            rows.append(json.loads(line))
        except json.JSONDecodeError:
            return Verdict.wrong(f"standard output line {number} is not JSON: {line[:60]!r}", peak=peak)
    if rows != wanted:
        return Verdict.wrong("the printed lines differ from the expected result", peak=peak)
    status = 0 if all(r["exit"] == 0 for r in wanted) else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}", peak=peak)
    return Verdict.ok(peak=peak)
