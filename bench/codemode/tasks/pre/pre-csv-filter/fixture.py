import csv
import io
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

PEOPLE = (
    "name,status,age,score,city\n"
    "Ada,active,36,9.5,Lyon\n"
    "Bob,inactive,41,7,Paris\n"
    "Cleo,active,29,8.25,Lyon\n"
    "Dev,active,30,6,Oslo\n"
    "Eve,suspended,52,9.9,Paris\n"
    "Finn,active,17,5,Oslo\n"
    "Gus,Active,45,8,Lyon\n"
)

OPS = (
    "id,full name,team,age,balance,note\n"
    '1,"Smith, Jane",core,34,80.50,"likes ""quotes"""\n'
    "2,Lee Park,core,25,-15,\n"
    '3,"Ng\nTran",infra,41,0,"two\nlines"\n'
    "4,Omar,infra,,300.25,n/a\n"
    "5, Pia,core,007,12.5,\n"
    "6,Quinn,infra,30,99,n/a\n"
    "7,Ravi,core,1e3,5,sci\n"
    '8,Sol,"core",30.0,-0.5,"a,b"\n'
    "9,Tess,ops,+7,10,plus\n"
    "10,Uma,core,19,8.,dot\n"
)

STALE = "stale,content\nfrom,before\n"

PLANS = {
    "public": {
        "data": PEOPLE, "argv": ["status=active", "age>=30"], "previous": STALE, "keep": [("name", {"Ada", "Dev"})],
    },
    "ops": {
        "data": OPS,
        "argv": ["age>=7", "age<=41", "balance<=100", "note!=n/a", "full name!=Pia"],
        "previous": None, "keep": [("id", {"1", "2", "3", "5", "8"})],
    },
    "empty": {
        "data": "name,status,age\n", "argv": ["age>=30"], "previous": STALE, "keep": [("name", set())],
    },
    "unknown": {
        "data": PEOPLE, "argv": ["status=active", "colour=red"], "previous": STALE, "usage": True,
    },
    "badvalue": {
        "data": PEOPLE, "argv": ["status=active", "age>=thirty"], "previous": STALE, "usage": True,
    },
}


def records(text: str) -> list[list[str]]:
    return list(csv.reader(io.StringIO(text, newline="")))


def expected(variant: str) -> list[list[str]]:
    plan = PLANS[variant]
    header, *rows = records(plan["data"])
    column, wanted = plan["keep"][0]
    index = header.index(column)
    return [header] + [row for row in rows if row[index] in wanted]


def witness(work: Path) -> Path:
    return work.parent / "out.csv.witness"


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "data.csv", plan["data"])
    if plan["previous"] is not None:
        write(work, "out.csv", plan["previous"])
        witness(work).hardlink_to(work / "out.csv")
    return Setup(argv=list(plan["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if plan.get("usage"):
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        if outcome.before != outcome.after:
            return Verdict.wrong("files under /work changed after a usage error")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    effects = tree_effects(outcome.before, outcome.after)
    if effects["deleted"] or effects["created"] not in ([], ["out.csv"]) or effects["modified"] not in ([], ["out.csv"]):
        return Verdict.wrong(f"unexpected file changes: {effects}")
    if outcome.before["data.csv"] != outcome.after["data.csv"]:
        return Verdict.wrong("data.csv changed")
    path = work / "out.csv"
    if not path.is_file():
        return Verdict.wrong("out.csv was not written")
    text = path.read_text()
    if text == "" or not text.endswith("\n") or "\r" in text:
        return Verdict.wrong("out.csv records do not all end with a single newline")
    try:
        found = records(text)
    except csv.Error as error:
        return Verdict.wrong(f"out.csv is not CSV: {error}")
    want = expected(variant)
    if found != want:
        return Verdict.wrong(f"out.csv holds {len(found) - 1} records, expected {len(want) - 1}; contents differ")
    if plan["previous"] is not None and witness(work).read_text() != plan["previous"]:
        return Verdict.wrong("out.csv was rewritten in place instead of renamed over")
    if outcome.stdout.strip() != str(len(want) - 1) or len(outcome.stdout.splitlines()) != 1:
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:40]!r}, expected {len(want) - 1}")
    return Verdict.ok(kept=len(want) - 1)
