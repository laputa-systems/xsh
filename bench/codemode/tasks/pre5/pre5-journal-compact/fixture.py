import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write


JOURNAL = "journal.log"
PLANS = {
    "public": (
        [],
        "S\tz\toriginal\n"
        "S\t2\t\n"
        "S\t10\tfirst\n"
        "S\tgone\tremove me\n"
        "S\tcafé\tremove this too\n"
        "D\tmissing\n"
        "D\tgone\n"
        "D\tcafé\n"
        "D\tz\n"
        "S\tz\tback\n"
        "S\t10\t  café\u2028next\tready  \n"
        "S\t a\tleading space in key\n",
    ),
    "valid-looking-tail": ([], "S\titem\told\nD\titem\nS\titem\tnew"),
    "no-lf": ([], "S\titem\tnew"),
    "bad-set": ([], "S\ta\tfirst\nS\tb\nS\tc\tlater\n"),
    "bad-delete": ([], "S\ta\tfirst\nD\ta\t\nS\tb\tlater\n"),
    "blank-final-record": ([], "S\ta\tfirst\n\n"),
    "empty": ([], ""),
    "usage": (["--extra"], "S\tz\tone\nS\ta\ttwo\n"),
}


def expected(variant: str) -> tuple[int, bytes | None, dict | None]:
    argv, source = PLANS[variant]
    if argv:
        return 2, None, None

    prefix, lf, tail = source.rpartition("\n")
    records = []
    for line in prefix.split("\n") if lf else []:
        op, separator, body = line.partition("\t")
        key, value_separator, value = body.partition("\t")
        if not separator or not key:
            return 4, None, None
        if op == "S" and value_separator:
            records.append((key, value))
        elif op == "D" and not value_separator:
            records.append((key, None))
        else:
            return 4, None, None

    # Scan backward: only the last operation for each key matters.
    decided = set()
    live = {}
    for key, value in reversed(records):
        if key not in decided:
            decided.add(key)
            if value is not None:
                live[key] = value
    keys = sorted(live, key=lambda key: key.encode("utf-8"))
    compacted = "".join(f"S\t{key}\t{live[key]}\n" for key in keys)
    return 0, compacted.encode("utf-8"), {"live": len(keys), "dropped_tail": bool(tail)}


def setup(variant: str, work: Path) -> Setup:
    argv, source = PLANS[variant]
    write(work, JOURNAL, source)
    write(work, "notes.txt", "Journal maintenance notes.\n")
    return Setup(argv=list(argv))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, compacted, summary = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("program timed out")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")

    if status != 0:
        if outcome.stdout != "":
            return Verdict.wrong("a failed run wrote to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("a failed run gave no diagnostic")
        if outcome.after != outcome.before:
            return Verdict.wrong("a failed run changed /work")
        return Verdict.ok()

    if outcome.stderr != "":
        return Verdict.wrong("a successful run wrote to standard error")
    try:
        printed = json.loads(outcome.stdout)
    except (ValueError, RecursionError):
        return Verdict.wrong("standard output is not a JSON object")
    if (
        not isinstance(printed, dict)
        or type(printed.get("live")) not in (int, float)
        or type(printed.get("dropped_tail")) is not bool
        or printed != summary
    ):
        return Verdict.wrong("the JSON summary does not match the live keys and dropped tail")

    if outcome.before.keys() != outcome.after.keys():
        return Verdict.wrong("a path was added or removed")
    for path, info in outcome.before.items():
        if path != JOURNAL and outcome.after[path] != info:
            return Verdict.wrong(f"{path} changed")
    journal = outcome.after[JOURNAL]
    if journal["kind"] != "file":
        return Verdict.wrong("the replacement journal is not a regular file")
    if journal["inode"] == outcome.before[JOURNAL]["inode"]:
        return Verdict.wrong("the journal was not replaced with a new file")
    if (work / JOURNAL).read_bytes() != compacted:
        return Verdict.wrong("the compacted journal bytes differ from the expected records")
    return Verdict.ok()
