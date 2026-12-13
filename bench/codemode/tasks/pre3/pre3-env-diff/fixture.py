import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

KEY = re.compile(r"^[A-Za-z0-9_.\-]+$")
EXPORT = re.compile(r"^export[ \t]+(.*)$")

FILES = {
    "public": (
        """# database
DB_HOST=db1.internal
DB_PORT=5432
DB_NAME="orders"
export CACHE_URL=redis://cache:6379/0

LOG_LEVEL=info
FEATURE_X=on
TIMEOUT=30
OLD_ONLY=1
""",
        """# database (moved)
DB_HOST=db2.internal
DB_PORT=5432
DB_NAME=orders
export CACHE_URL=redis://cache:6379/0
LOG_LEVEL = debug
FEATURE_X=on
TIMEOUT=45
NEW_ONLY=2
SENTRY_DSN='https://k@sentry/1'
""",
    ),
    "quoting": (
        """A=
B='x y'
C="a=b#c"
  D  =  spaced  
export  E=1
Path=/usr/bin
_under=1
z=1
a.b=1
a-b=2
F="  keep "
G=tail=
H=\t
I=keep # one
""",
        """A=""
B=x y
C=a=b#c
\tD=spaced
E='1'
PATH=/usr/bin
_under=2
Z=1
a.b=1
a-b=3
F=keep
G=tail=
H=''
I=keep # two
""",
    ),
    "identical": (
        """# one
X=1
Y="two words"
export Z=3

W=
""",
        """W=''
Z = 3
# reordered
Y=two words
X='1'
""",
    ),
    "bad-old": (
        """A=1
B=2
# note
C=3
A=4
D="open
""",
        """A=1
bad key=1
""",
    ),
    "bad-new": (
        """A=1
B=2
""",
        """A=1
B=3
1 2=3
C="x'
""",
    ),
}


def parse(text: str) -> tuple[dict[str, str], int | None]:
    values: dict[str, str] = {}
    lines = text.split("\n")[:-1]
    for number, raw in enumerate(lines, start=1):
        line = raw.strip(" \t")
        if line == "" or line.startswith("#"):
            continue
        match = EXPORT.match(line)
        if match:
            line = match.group(1)
        if "=" not in line:
            return values, number
        key, value = line.split("=", 1)
        key = key.strip(" \t")
        value = value.strip(" \t")
        if not KEY.match(key):
            return values, number
        if value[:1] in ('"', "'"):
            if len(value) < 2 or value[-1] != value[0]:
                return values, number
            value = value[1:-1]
        if key in values:
            return values, number
        values[key] = value
    return values, None


def expected(variant: str) -> tuple[list[str], int, tuple[str, int] | None]:
    old_text, new_text = FILES[variant]
    old, bad = parse(old_text)
    if bad is not None:
        return [], 2, ("old.env", bad)
    new, bad = parse(new_text)
    if bad is not None:
        return [], 2, ("new.env", bad)
    lines = []
    counts = {"+": 0, "-": 0, "~": 0}
    for key in sorted(set(old) | set(new), key=lambda k: k.encode()):
        if key not in old:
            mark = "+"
        elif key not in new:
            mark = "-"
        elif old[key] != new[key]:
            mark = "~"
        else:
            continue
        counts[mark] += 1
        lines.append(f"{mark}{key}")
    lines.append(f"added={counts['+']} removed={counts['-']} changed={counts['~']}")
    return lines, (4 if len(lines) > 1 else 0), None


def setup(variant: str, work: Path) -> Setup:
    old, new = FILES[variant]
    write(work, "old.env", old)
    write(work, "new.env", new)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    lines, status, problem = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    if problem is not None:
        name, number = problem
        if outcome.stdout.strip():
            return Verdict.wrong("a malformed file printed to standard output")
        first = next((line for line in outcome.stderr.splitlines() if line.strip()), "")
        if not re.match(rf"^{re.escape(name)}:{number}:", first.strip()):
            return Verdict.wrong(f"standard error starts with {first[:60]!r}, expected {name}:{number}: ...")
        return Verdict.ok()
    if outcome.stdout.splitlines() != lines:
        return Verdict.wrong(f"printed {outcome.stdout.splitlines()[:12]!r}, expected {lines[:12]!r}")
    return Verdict.ok(differences=len(lines) - 1)
