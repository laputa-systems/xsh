import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

PUBLIC_BASE = """# Service configuration
# maintained by hand

[server]
host = 0.0.0.0
port=8080
# workers = 4
timeout   =  30 

[database]
dsn = postgres://app@db/app
pool = 5

# cache settings
[cache]
ttl = 60
"""

PUBLIC_OVERRIDE = """; overrides for production
[server]
port = 9090
host = 0.0.0.0
tls = on
timeout = 30

[database]
pool = 20
replica = db2

[metrics]
enabled = true
interval = 15

[cache]
ttl = 60
"""

TRICKY_BASE = """\t# leading tab comment
[ first ]
a = 1
b=two=2
; note

[second]

[third]
x =
; trailing comment


"""

TRICKY_OVERRIDE = """[third]
x = filled
y =
[ first ]
b = two=2
c = 3
[second]
n = 1
[fourth]
[fifth]
k = v=w
"""

BAD_BASE = """# top
stray = 1
[a]
k = 1
"""

BAD_BASE_OVERRIDE = """[a]
no equals sign here
"""

GOOD_BASE = """[a]
k = 1

[b]
m = 2
"""

BAD_OVERRIDE = """# changes
[a]
k = 5

k = 6
[c]
"""

PLANS = {
    "public": (PUBLIC_BASE, PUBLIC_OVERRIDE, "OLD merged text\n"),
    "tricky": (TRICKY_BASE, TRICKY_OVERRIDE, None),
    "empty": ("", "[a]\nk = 1\n[b]\n", None),
    "bad-base": (BAD_BASE, BAD_BASE_OVERRIDE, "OLD merged text\n"),
    "bad-override": (GOOD_BASE, BAD_OVERRIDE, "OLD merged text\n"),
}


def classify(line: str) -> tuple:
    text = line.strip(" \t")
    if not text:
        return ("blank",)
    if text[0] in "#;":
        return ("comment",)
    if text.startswith("[") and text.endswith("]"):
        name = text[1:-1].strip(" \t")
        if name and "[" not in name and "]" not in name:
            return ("header", name)
        return ("bad",)
    if "=" in line:
        key, value = line.split("=", 1)
        key = key.strip(" \t")
        if key and not key.startswith("["):
            return ("setting", key, value.strip(" \t"))
    return ("bad",)


def parse(name: str, text: str) -> tuple[list[tuple], tuple[str, int] | None]:
    lines = text.split("\n")[:-1]
    kinds = [classify(line) for line in lines]
    sections: list[str] = []
    keys: set[str] = set()
    current = None
    for number, kind in enumerate(kinds, start=1):
        if kind[0] == "bad":
            return kinds, (name, number)
        if kind[0] == "header":
            if kind[1] in sections:
                return kinds, (name, number)
            sections.append(kind[1])
            current, keys = kind[1], set()
        elif kind[0] == "setting":
            if current is None or kind[1] in keys:
                return kinds, (name, number)
            keys.add(kind[1])
    return kinds, None


def render(key: str, value: str) -> str:
    return f"{key} = {value}" if value else f"{key} ="


def merge(base: str, override: str) -> tuple[str, str] | tuple[str, int]:
    base_kinds, problem = parse("base.ini", base)
    if problem:
        return ("error", problem)
    over_kinds, problem = parse("override.ini", override)
    if problem:
        return ("error", problem)
    lines = [(line, kind) for line, kind in zip(base.split("\n")[:-1], base_kinds)]
    base_sections = {kind[1] for _, kind in lines if kind[0] == "header"}
    updated = added = appended = 0
    current = None
    for kind in over_kinds:
        if kind[0] == "header":
            current = kind[1]
            if current not in {k[1] for _, k in lines if k[0] == "header"}:
                if lines:
                    lines.append(("", ("blank",)))
                lines.append((f"[{current}]", ("header", current)))
                appended += 1
        elif kind[0] == "setting":
            _, key, value = kind
            start = next(i for i, (_, k) in enumerate(lines) if k == ("header", current))
            end = next((i for i in range(start + 1, len(lines)) if lines[i][1][0] == "header"), len(lines))
            found = next((i for i in range(start + 1, end) if lines[i][1][0] == "setting" and lines[i][1][1] == key), None)
            if found is not None:
                if lines[found][1][2] != value:
                    lines[found] = (render(key, value), ("setting", key, value))
                    updated += 1
            else:
                last = max(i for i in range(start, end) if i == start or lines[i][1][0] != "blank")
                lines.insert(last + 1, (render(key, value), ("setting", key, value)))
                if current in base_sections:
                    added += 1
    merged = "".join(line + "\n" for line, _ in lines)
    return merged, f"updated={updated} added={added} sections={appended}"


def expected(variant: str) -> tuple:
    base, override, _ = PLANS[variant]
    return merge(base, override)


def witness(work: Path) -> Path:
    return work.parent / "merged.ini.witness"


def setup(variant: str, work: Path) -> Setup:
    base, override, old = PLANS[variant]
    write(work, "base.ini", base)
    write(work, "override.ini", override)
    write(work, "notes.txt", "unrelated\n")
    if old is not None:
        write(work, "merged.ini", old)
        witness(work).hardlink_to(work / "merged.ini")
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    result = expected(variant)
    old = PLANS[variant][2]
    if result[0] == "error":
        name, number = result[1]
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.after != outcome.before:
            return Verdict.wrong("files in /work changed after a malformed line")
        if outcome.stdout.strip():
            return Verdict.wrong("a malformed line printed to standard output")
        first = next((line for line in outcome.stderr.splitlines() if line.strip()), "")
        if not re.match(rf"^{re.escape(name)}:{number}:", first.strip()):
            return Verdict.wrong(f"standard error starts with {first[:60]!r}, expected {name}:{number}: ...")
        return Verdict.ok()
    text, line = result
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    effects = tree_effects(outcome.before, outcome.after)
    created = ["merged.ini"] if old is None else []
    modified = ["merged.ini"] if old is not None and old != text else []
    if effects["created"] != created or effects["deleted"] or effects["modified"] != modified:
        return Verdict.wrong(f"unexpected file changes: {effects}")
    found = work / "merged.ini"
    if not found.is_file():
        return Verdict.wrong("merged.ini was not written")
    if found.read_text() != text:
        return Verdict.wrong("merged.ini differs from the expected text")
    if old is not None and witness(work).read_text() != old:
        return Verdict.wrong("merged.ini was rewritten in place instead of being replaced atomically")
    if outcome.stdout.strip() != line:
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:60]!r}, expected {line!r}")
    return Verdict.ok()
