import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

CREATE = re.compile(r"^create\s+table\s+(?:if\s+not\s+exists\s+)?([A-Za-z0-9_]+)", re.I)
INSERT = re.compile(r"^insert\s+into\s+([A-Za-z0-9_]+)", re.I)

PUBLIC = """CREATE TABLE users (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL
);
INSERT INTO users VALUES (1, 'Ada');
INSERT INTO users VALUES (2, 'Grace; Hopper');
CREATE TABLE orders (id INTEGER, user_id INTEGER, note TEXT);
INSERT INTO orders VALUES (1, 1, 'it''s; fine');
CREATE INDEX idx_orders_user ON orders (user_id);
INSERT INTO users VALUES (3, 'Linus');
"""

MIXED = """  create table if not exists Items (id int);
INSERT
  INTO Items VALUES (1, 'multi
line; value');
insert into items_archive VALUES (9, 'lower') ;
CREATE   TABLE\titems_archive(id int, label text);
BEGIN;
INSERT INTO Items(id) VALUES (2);
INSERT INTO ledger VALUES ('''');
SET search_path = 'a;b';
DROP TABLE old_things;
Insert Into Items VALUES (3, ';');
INSERT INTO ledger VALUES ('''; ''');
COMMIT;
"""

BAD_STRING = """CREATE TABLE users (id INTEGER);
INSERT INTO users VALUES (1, 'Ada');
INSERT INTO users VALUES (2, 'unclosed);
INSERT INTO users VALUES (3, 'Linus');
"""

BAD_TAIL = """CREATE TABLE users (id INTEGER);
INSERT INTO users VALUES (1, 'Ada');
INSERT INTO users VALUES (2, 'Grace')
"""

DUMPS = {"public": PUBLIC, "mixed": MIXED, "empty": "\n\n  \n", "bad-string": BAD_STRING, "bad-tail": BAD_TAIL}
# Files that exist in /work/tables before the program runs.
STALE = {
    "public": {"users.sql": "OLD users\n", "README.txt": "keep me\n"},
    "mixed": {},
    "empty": {},
    "bad-string": {"users.sql": "OLD users\n"},
    "bad-tail": {"users.sql": "OLD users\n"},
}


def scan(text: str) -> list[str] | None:
    statements = []
    begin = None
    in_string = False
    for index, char in enumerate(text):
        if begin is None and not char.isspace():
            begin = index
        if char == "'":
            in_string = not in_string
        elif char == ";" and not in_string:
            statements.append(text[begin:index + 1])
            begin = None
    if in_string or begin is not None:
        return None
    return statements


def table_of(statement: str) -> str | None:
    found = CREATE.match(statement) or INSERT.match(statement)
    return found.group(1) if found else None


def expected(variant: str) -> tuple[dict[str, str], int, int] | None:
    statements = scan(DUMPS[variant])
    if statements is None:
        return None
    files: dict[str, list[str]] = {}
    skipped = 0
    for statement in statements:
        name = table_of(statement)
        if name is None:
            skipped += 1
        else:
            files.setdefault(name, []).append(statement)
    return {f"{n}.sql": "".join(s + "\n" for s in lst) for n, lst in files.items()}, sum(map(len, files.values())), skipped


def witness(work: Path, name: str) -> Path:
    return work.parent / f"{name}.witness"


def setup(variant: str, work: Path) -> Setup:
    write(work, "dump.sql", DUMPS[variant])
    write(work, "notes.txt", "unrelated\n")
    for name, text in STALE[variant].items():
        write(work, f"tables/{name}", text)
        if name.endswith(".sql"):
            witness(work, name).hardlink_to(work / "tables" / name)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    result = expected(variant)
    if result is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.after != outcome.before:
            return Verdict.wrong("files in /work changed although the dump is malformed")
        if outcome.stdout.strip():
            return Verdict.wrong("a malformed dump printed to standard output")
        first = next((line for line in outcome.stderr.splitlines() if line.strip()), "")
        if not first.startswith("dump.sql:"):
            return Verdict.wrong(f"standard error starts with {first[:60]!r}, expected dump.sql: ...")
        return Verdict.ok()
    files, statements, skipped = result
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    wanted = {"tables"} | {f"tables/{n}" for n in files}
    created = sorted(set(outcome.after) - set(outcome.before))
    allowed = sorted((wanted | set()) - set(outcome.before))
    if created != allowed:
        return Verdict.wrong(f"created {created}, expected {allowed}")
    if set(outcome.before) - set(outcome.after):
        return Verdict.wrong("a file was deleted")
    for name, text in files.items():
        path = work / "tables" / name
        if not path.is_file() or path.read_text() != text:
            return Verdict.wrong(f"tables/{name} differs from the expected text")
    effects = tree_effects(outcome.before, outcome.after)
    changed = set(effects["modified"])
    if not changed <= {f"tables/{n}" for n in files}:
        return Verdict.wrong(f"unexpected files changed: {sorted(changed)}")
    for name, text in STALE[variant].items():
        if name.endswith(".sql") and witness(work, name).read_text() != text:
            return Verdict.wrong(f"tables/{name} was rewritten in place instead of being replaced atomically")
        if name not in files and (work / "tables" / name).read_text() != text:
            return Verdict.wrong(f"tables/{name} was changed but is not a table of the dump")
    line = f"tables={len(files)} statements={statements} skipped={skipped}"
    if outcome.stdout.strip() != line:
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:60]!r}, expected {line!r}")
    return Verdict.ok(tables=len(files))
