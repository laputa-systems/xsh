from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

JOB = """#!/bin/sh
# job EXIT ARG...: copies the lock it runs under, echoes its arguments, exits with EXIT
cp /work/run.lock /work/observed.lock
code="$1"
shift
printf 'argc=%s\\n' "$#"
for arg in "$@"; do printf '<%s>\\n' "$arg"; done
echo "job note" >&2
exit "$code"
"""

JOB_PATH = "/work/bin/job"
HELD = "held by somebody else\n"
PLANS = {
    "public": {"argv": [JOB_PATH, "0", "two words", "", "--flag=1"], "state": "free", "exit": 0},
    "failing": {"argv": [JOB_PATH, "7", "*", "$HOME"], "state": "free", "exit": 7},
    "held": {"argv": [JOB_PATH, "0", "x"], "state": "file", "exit": 75},
    "dangling": {"argv": [JOB_PATH, "0", "x"], "state": "dangling", "exit": 75},
    "absent": {"argv": ["/work/bin/not-installed", "a", "b"], "state": "free", "exit": 127},
}


def job_output(argv: list[str]) -> str:
    args = argv[2:]
    return f"argc={len(args)}\n" + "".join(f"<{a}>\n" for a in args)


def setup(variant: str, work: Path) -> Setup:
    write(work, "bin/job", JOB, mode=0o755)
    state = PLANS[variant]["state"]
    if state == "file":
        write(work, "run.lock", HELD)
    elif state == "dangling":
        symlink(work, "run.lock", "/work/lock-target")
    return Setup(argv=list(PLANS[variant]["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if outcome.exit != plan["exit"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {plan['exit']}")
    created = sorted(set(outcome.after) - set(outcome.before))
    deleted = sorted(set(outcome.before) - set(outcome.after))
    if plan["exit"] == 75:
        if outcome.before["run.lock"] != outcome.after.get("run.lock"):
            return Verdict.wrong("the existing run.lock was changed")
        if created or deleted:
            return Verdict.wrong(f"files appeared or vanished: {created} {deleted}")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message was printed to standard error")
        if outcome.stdout:
            return Verdict.wrong("something was printed to standard output")
        return Verdict.ok()
    if "run.lock" in outcome.after:
        return Verdict.wrong("run.lock was left behind")
    if plan["exit"] == 127:
        if created or deleted:
            return Verdict.wrong(f"unexpected file changes: {created} {deleted}")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message was printed to standard error")
        if outcome.stdout:
            return Verdict.wrong("something was printed to standard output")
        return Verdict.ok()
    if created != ["observed.lock"] or deleted:
        return Verdict.wrong(f"unexpected file changes: {created} {deleted}")
    if (work / "observed.lock").read_bytes() != b"locked\n":
        return Verdict.wrong("the command did not see the lock file with the text 'locked' and a newline")
    if outcome.stdout != job_output(plan["argv"]):
        return Verdict.wrong("standard output is not the command's output")
    if outcome.stderr != "job note\n":
        return Verdict.wrong("standard error is not the command's output")
    return Verdict.ok()
