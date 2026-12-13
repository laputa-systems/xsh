import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

MACROS = {"@reboot", "@yearly", "@annually", "@monthly", "@weekly", "@daily", "@midnight", "@hourly"}
MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"]
# (label, low, high, names, base)
FIELDS = [
    ("minute", 0, 59, [], 0),
    ("hour", 0, 23, [], 0),
    ("day-of-month", 1, 31, [], 0),
    ("month", 1, 12, MONTHS, 1),
    ("day-of-week", 0, 7, DAYS, 0),
]

PUBLIC = """# m h dom mon dow command
MAILTO=ops@example.com
*/15 * * * * /usr/bin/sync
0 3 * * 1-5 /opt/backup.sh
60 3 * * * /bad/minute
0 24 * * * /bad/hour
0 0 1,15 * * /ok
0 0 31 2 * /feb-31-is-fine
@daily /usr/bin/rotate
@sometimes /nope
@hourly
30 2 * *
"""

RANGES = """5-10/2 * * * * a
*/0 * * * * a
*/60 * * * * a
1,,2 * * * * a
1,2, * * * * a
10-5 * * * * a
5/2 * * * * a
0 */24 * * * a
0 0 0 * * a
0 0 32 * * a
0 0 * 0 * a
0 0 * 13 * a
0 0 * * 8 a
0 0 * * 0-7 a
0 0 * * 7 a
007 0 * * * a
1-2-3 * * * * a
-5 * * * * a
5- * * * * a
*/ * * * * a
** * * * * a
1-5,*/20,30 * * * * a
x * * * * a
0 0 * jan * a
0 0 * JAN-MAr * a
0 0 * * Mon-Fri/2 a
0 0 * * mon-sun a
0 0 * * sun-sat a
0 0 * foo * a
0 0 * * fri-7 a
0 0 * jan/2 * a
0 0 * jan-dec/3 * a
0 0 * * 0-7/8 a
60 25 * * * a
0 0 * 13 9 a
59 23 31 12 7 a
0 0 1 * * a b c
"""

MACROS_FILE = """MAILTO=
 SHELL=/bin/sh
_X1=a b c
1BAD=x
@reboot /bin/start
@REBOOT /bin/start
@weekly
@yearly \t cmd with   spaces
@annually x
@monthly x
@midnight x
@every_minute x
@ hourly x
\t0\t0\t*\t*\t*\tcmd
# comment line
   # indented comment
0 0 * * * # is a command
FOO = bar
"""

CLEAN = """# nightly jobs
PATH=/usr/bin:/bin

0\t2\t*\t*\tSUN\t/opt/weekly.sh
*/5 8-18 * JAN-DEC MON-FRI /opt/poll.sh --quiet
@reboot /opt/start.sh
30 4 1,15 * * /opt/twice-monthly.sh
"""

CRONTABS = {"public": PUBLIC, "ranges": RANGES, "macros": MACROS_FILE, "clean": CLEAN, "empty": ""}


def number(text: str, spec: tuple) -> int | None:
    _, low, high, names, base = spec
    if re.fullmatch(r"[0-9]+", text):
        value = int(text)
    elif text.lower() in names:
        value = base + names.index(text.lower())
    else:
        return None
    return value if low <= value <= high else None


def item_ok(item: str, spec: tuple) -> bool:
    halves = item.split("/")
    if len(halves) > 2:
        return False
    stepped = len(halves) == 2
    if stepped:
        if not re.fullmatch(r"[0-9]+", halves[1]) or not 1 <= int(halves[1]) <= spec[2]:
            return False
    if halves[0] == "*":
        return True
    ends = halves[0].split("-")
    if len(ends) == 1:
        return not stepped and number(ends[0], spec) is not None
    if len(ends) == 2:
        first, last = number(ends[0], spec), number(ends[1], spec)
        return first is not None and last is not None and first <= last
    return False


def reason(line: str) -> str:
    words = re.split(r"[ \t]+", line)
    if words[0].startswith("@"):
        if words[0] not in MACROS:
            return "unknown macro"
        return "too few fields" if len(words) < 2 else ""
    if len(words) < 6:
        return "too few fields"
    for word, spec in zip(words[:5], FIELDS):
        if not all(item_ok(item, spec) for item in word.split(",")):
            return f"bad {spec[0]}"
    return ""


def expected(variant: str) -> tuple[list[str], int]:
    lines = CRONTABS[variant].split("\n")[:-1]
    printed = []
    valid = 0
    for number_, raw in enumerate(lines, start=1):
        line = raw.strip(" \t")
        if line == "" or line.startswith("#") or re.match(r"[A-Za-z_][A-Za-z0-9_]*=", line):
            continue
        why = reason(line)
        if why:
            printed.append(f"{number_}: {why}")
        else:
            valid += 1
    invalid = len(printed)
    printed.append(f"invalid={invalid} valid={valid}")
    return printed, (4 if invalid else 0)


def setup(variant: str, work: Path) -> Setup:
    write(work, "crontab", CRONTABS[variant])
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    lines, status = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    found = outcome.stdout.splitlines()
    if found != lines:
        at = next((i for i, (a, b) in enumerate(zip(found, lines)) if a != b), min(len(found), len(lines)))
        return Verdict.wrong(
            f"output line {at + 1} is {found[at] if at < len(found) else 'missing'!r}, "
            f"expected {lines[at] if at < len(lines) else 'none'!r}"
        )
    return Verdict.ok(invalid=len(lines) - 1)
