import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, write

SIGNATURE = b"!<arch>\n"


def member(name, payload, *, size=None, trailer=b"`\n", pad=b"\n", metadata=None):
    if size is None:
        size = str(len(payload)).encode("ascii")
    if metadata is None:
        metadata = b"0".ljust(12) + b"100".ljust(6) + b"200".ljust(6) + b"100644".ljust(8)
    return (
        name.ljust(16) + metadata + size.ljust(10) + trailer
        + payload + (pad if len(payload) % 2 else b"")
    )


FIRST = member(b"zeta.o/", b"\xff\x00\x80", size=b"0003")
NEXT = member(b"alpha.o/", b"\n\x00")
LAST = member(b"last.o/", b"ok")

ARCHIVES = {
    "public": (
        SIGNATURE + FIRST + NEXT
        + member(b"zeta.o/", b"", metadata=b" " * 32)
        + member(b"sixteen-byte.txt", b"abcd", size=b"0000000004")
        + member(b" notes /", b"", metadata=b"\xff" * 32)
        + member(b"slashes//", b"\xfe")
    ),
    "empty": SIGNATURE,
    "usage": SIGNATURE + FIRST,
    "signature": b"?<arch>\n" + FIRST,
    "trailer": SIGNATURE + FIRST + member(b"middle.o/", b"ab", trailer=b" \n") + LAST,
    "size-field": SIGNATURE + FIRST + member(b"middle.o/", b"ab", size=b"2x") + LAST,
    "padding": SIGNATURE + FIRST + member(b"last.o/", b"x", pad=b"\x00"),
    "truncated": SIGNATURE + FIRST + member(b"last.o/", b"ab", size=b"8"),
}

ARGUMENTS = {"usage": ["input.a"]}


def expected(data: bytes) -> list[dict] | None:
    if not data.startswith(SIGNATURE):
        return None
    pos = len(SIGNATURE)
    rows = []
    while pos < len(data):
        header = data[pos:pos + 60]
        if len(header) != 60 or header[-2:] != b"`\n":
            return None
        number = header[48:58]
        if re.fullmatch(rb"[0-9]+ *", number) is None:
            return None
        size = int(number)
        end = pos + 60 + size
        pos = end + size % 2
        if pos > len(data) or (size % 2 and data[end:end + 1] != b"\n"):
            return None
        name = header[:16].rstrip(b" ").removesuffix(b"/").decode("ascii")
        rows.append({"name": name, "size": size})
    return rows


def setup(variant: str, work: Path) -> Setup:
    write(work, "input.a", ARCHIVES[variant])
    return Setup(argv=ARGUMENTS.get(variant, []))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.before != outcome.after:
        return Verdict.wrong("/work changed")
    args = ARGUMENTS.get(variant, [])
    rows = None if args else expected(ARCHIVES[variant])
    status = 2 if rows is None else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rows is None:
        if outcome.stdout != "":
            return Verdict.wrong("an error must not produce standard output")
        if outcome.stderr == "":
            return Verdict.wrong("an error must produce a diagnostic")
        return Verdict.ok()

    if outcome.stderr != "":
        return Verdict.wrong("a valid archive must not produce standard error")
    printed, error = stdout_json(outcome)
    if error is not None:
        return Verdict.wrong(error)
    if not isinstance(printed, list) or len(printed) != len(rows):
        return Verdict.wrong("expected a JSON array with one entry per member")
    for index, (actual, wanted) in enumerate(zip(printed, rows), start=1):
        if not isinstance(actual, dict) or actual.keys() != wanted.keys():
            return Verdict.wrong(f"member {index} must have exactly name and size fields")
        if actual["name"] != wanted["name"]:
            return Verdict.wrong(f"member {index} has the wrong name or is out of order")
        if type(actual["size"]) not in (int, float) or actual["size"] != wanted["size"]:
            return Verdict.wrong(f"member {index} has the wrong numeric size")
    return Verdict.ok(members=len(rows))
