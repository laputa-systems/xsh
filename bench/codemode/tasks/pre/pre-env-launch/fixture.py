from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

PATH_VALUE = "/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"

# The probe records that it ran, prints its arguments and its environment (without the variables its own
# shell adds), then exits with PROBE_EXIT.
PROBE = """#!/bin/sh
echo run >> /work/ran.txt
for arg in "$@"; do printf 'arg<%s>\\n' "$arg"; done
/usr/bin/env | /bin/grep -v -e '^PWD=' -e '^SHLVL=' -e '^_=' -e '^OLDPWD=' | /usr/bin/sort
exit "${PROBE_EXIT:-0}"
"""

QUOTES = (
    "# a comment\n"
    "   # an indented comment\n"
    "  \t \n"
    "\n"
    "A=1\n"
    "A=2\n"
    'B="x \\"y\\" \\\\z"\n'
    "C='it is $HOME \\n'\n"
    "D=  spaced value  \n"
    "E=\n"
    "F=a=b=c\n"
    "G=x # y\n"
    'H="a#b"\n'
    'I=" padded "\n'
    "J=''\n"
    'K=""\n'
    'L=it\'s "fine"\n'
    "M=\\n\\t\n"
    'N="back\\\\"\n'
    "O=   'single'   \n"
    "_P1=ok\n"
    "last=end"
)

MALFORMED = (
    "# settings\n"
    "GOOD=1\n"
    "KEY = value\n"
    'B="a\\tb"\n'
    "\n"
    'S="ab" cd\n'
    "1ST=x\n"
    "U='a'b'\n"
    'V="open\n'
    'W="q"q"\n'
    'OK="fine \\" quote"\n'
    "just-a-word\n"
    " LEAD=1\n"
    "=novalue\n"
    "X='\n"
    "final=ok\n"
)

PLANS = {
    "public": {
        "file": (
            "# launcher settings\n"
            "APP_MODE=production\n"
            "\n"
            "APP_PORT=8080\n"
            'GREETING="hello world"\n'
            "PROBE_EXIT=7\n"
        ),
        "argv": ["/work/bin/probe", "one", "two words", ""],
        "env": {
            "APP_MODE": "production", "APP_PORT": "8080", "GREETING": "hello world", "PROBE_EXIT": "7",
        },
        "exit": 7,
    },
    "quotes": {
        "file": QUOTES,
        "argv": ["/work/bin/probe"],
        "env": {
            "A": "2", "B": 'x "y" \\z', "C": "it is $HOME \\n", "D": "spaced value", "E": "", "F": "a=b=c",
            "G": "x # y", "H": "a#b", "I": " padded ", "J": "", "K": "", "L": 'it\'s "fine"', "M": "\\n\\t",
            "N": "back\\", "O": "single", "_P1": "ok", "last": "end",
        },
        "exit": 0,
    },
    "override": {
        "file": "PATH=/work/bin:/usr/bin\nPROBE_EXIT=42\nPATH=/opt/none:/work/bin:/usr/bin\n",
        "argv": ["/work/bin/probe", "--flag", "-x"],
        "env": {"PATH": "/opt/none:/work/bin:/usr/bin", "PROBE_EXIT": "42"},
        "exit": 42,
    },
    "malformed": {
        "file": MALFORMED,
        "argv": ["/work/bin/probe", "never"],
        "malformed": [3, 4, 6, 7, 8, 9, 10, 12, 13, 14, 15],
        "exit": 2,
    },
    "missing": {
        "file": "A=1\n",
        "argv": ["/work/bin/absent", "x"],
        "exit": 127,
    },
}


def expected_stdout(plan: dict) -> str:
    if "env" not in plan:
        return ""
    environment = {"PATH": PATH_VALUE, **plan["env"]}
    lines = sorted(f"{name}={value}" for name, value in environment.items())
    return "".join(f"arg<{a}>\n" for a in plan["argv"][1:]) + "".join(line + "\n" for line in lines)


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "bin/probe", PROBE, mode=0o755)
    write(work, "app.env", plan["file"])
    return Setup(
        argv=list(plan["argv"]),
        env={"PATH": PATH_VALUE, "LEAK_TOKEN": "from-the-parent", "APP_MODE": "inherited"},
    )


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if outcome.exit != plan["exit"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {plan['exit']}")
    effects = tree_effects(outcome.before, outcome.after)
    ran = "env" in plan
    wanted = ["ran.txt"] if ran else []
    if effects["created"] != wanted or effects["deleted"] or effects["modified"]:
        return Verdict.wrong(f"unexpected file changes: {effects}" if ran else f"the command ran or files changed: {effects}")
    if "malformed" in plan:
        wanted_lines = [f"app.env:{n}: malformed line" for n in plan["malformed"]]
        if outcome.stderr.splitlines() != wanted_lines:
            return Verdict.wrong(f"standard error {outcome.stderr.splitlines()!r}, expected {wanted_lines!r}")
        if outcome.stdout != "":
            return Verdict.wrong("standard output is not empty")
        return Verdict.ok()
    if not ran:
        if not outcome.stderr.strip():
            return Verdict.wrong("a command that cannot start printed nothing to standard error")
        if outcome.stdout != "":
            return Verdict.wrong("standard output is not empty")
        return Verdict.ok()
    if outcome.stdout != expected_stdout(plan):
        found = outcome.stdout.splitlines()
        wanted_out = expected_stdout(plan).splitlines()
        extra = [line for line in found if line not in wanted_out]
        missing = [line for line in wanted_out if line not in found]
        return Verdict.wrong(f"standard output differs; unexpected {extra[:6]}, missing {missing[:6]}")
    return Verdict.ok()
