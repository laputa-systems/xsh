import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

STAMP = re.compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}")

# variant: (the text of /work/app.log, the day files that exist before the run or None when /work/days is absent)
PLANS = {
    "public": (
        "orphan one\n"
        "  orphan two, indented\n"
        "2026-03-01T08:00:01Z INFO boot\n"
        "2026-03-01T08:00:02Z ERROR crash\n"
        "    at main (app.js:10)\n"
        "    at run (app.js:3)\n"
        "2026-03-02T00:00:00Z INFO rotate\n"
        "2026-03-02T09:30:00Z WARN slow\n"
        "2026-03-03T12:00:00Z INFO new day\n",
        {
            "2026-03-01.log": (
                "2026-03-01T08:00:01Z INFO boot\n"
                "2026-03-01T08:00:02Z ERROR crash\n"
                "    at main (app.js:10)\n"
                "    at run (app.js:3)\n"
            ),
            "2026-03-02.log": "2026-03-02T00:00:00Z INFO rotate\n",
            "2026-02-28.log": "2026-02-28T23:00:00Z INFO an older day\n",
            "notes.txt": "keep me\n",
        },
    ),
    "ragged": (
        "2026-03-05T10:00:00Z start\n"
        "2026-03-04T23:59:59Z straggler from café ✓\n"
        "  carried over\n"
        "2026-03-05 10:00:01 a space is not a T\n"
        " 2026-03-05T10:00:02Z leading space\n"
        "note: 2026-03-05T01:00:00Z inside a line\n"
        "\n"
        "2026-3-05T10:00:03Z one-digit month\n"
        "2026-03-05T10:00:04 no zone is fine\n"
        "2026-13-45T99:99:99 odd but a timestamp\n"
        "line with a return\r\n"
        "2026-03-05T11:00:00Z back again\r\n"
        "tail without newline",
        None,
    ),
    "rerun": (
        "2026-04-10T01:00:00Z a\n"
        "2026-04-10T02:00:00Z b\n"
        "2026-04-11T01:00:00Z c\n"
        "  detail\n"
        "2026-04-12T01:00:00Z d\n"
        "2026-04-11T05:00:00Z e",
        {
            "2026-04-10.log": "2026-04-10T01:00:00Z a\n2026-04-10T02:00:00Z b\n",
            "2026-04-11.log": "2026-04-11T01:00:00Z c\n  detail\n",
            "2026-04-12.log": "2026-04-12T01:00:00Z d",
            "2026-04-09.log": "2026-04-09T01:00:00Z stale\n",
            ".hidden": "x\n",
        },
    ),
    "bare": ("no timestamps here\n\n  nor here\n", None),
}


def lines_of(text: str) -> list[str]:
    parts = text.split("\n")
    if parts[-1] == "":
        parts.pop()
    return parts


def split(text: str) -> tuple[dict[str, list[str]], int]:
    days: dict[str, list[str]] = {}
    current = None
    orphans = 0
    for line in lines_of(text):
        if STAMP.match(line):
            current = line[:10]
        if current is None:
            orphans += 1
        else:
            days.setdefault(current, []).append(line)
    return days, orphans


def setup(variant: str, work: Path) -> Setup:
    text, existing = PLANS[variant]
    write(work, "app.log", text)
    if existing is not None:
        for name, content in existing.items():
            write(work, f"days/{name}", content)
            (work.parent / f"{name}.witness").hardlink_to(work / "days" / name)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    text, existing = PLANS[variant]
    existing = existing or {}
    days, orphans = split(text)
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    before, after = outcome.before, outcome.after
    wanted = {f"days/{day}.log" for day in days}
    stray = sorted(set(after) - set(before) - wanted - {"days"})
    if stray:
        return Verdict.wrong(f"unexpected entries were left under /work: {stray}")
    gone = sorted(set(before) - set(after))
    if gone:
        return Verdict.wrong(f"entries were deleted: {gone}")
    if after.get("days", {}).get("kind") != "dir":
        return Verdict.wrong("/work/days is not a directory")
    for path, info in before.items():
        if path not in wanted and after[path] != info:
            return Verdict.wrong(f"{path} was changed")
    summary = []
    for day in sorted(days):
        content = "".join(line + "\n" for line in days[day])
        path = f"days/{day}.log"
        if path not in after or after[path].get("kind") != "file":
            return Verdict.wrong(f"{path} is missing")
        if (work / path).read_bytes() != content.encode():
            return Verdict.wrong(f"{path} has the wrong content")
        old = existing.get(f"{day}.log")
        if old == content:
            if after[path] != before[path]:
                return Verdict.wrong(f"{path} already had its final content but was rewritten")
            summary.append(f"unchanged {day} {len(days[day])}")
            continue
        if old is not None:
            if after[path]["inode"] == before[path]["inode"]:
                return Verdict.wrong(f"{path} was written in place, not replaced atomically")
            witness = work.parent / f"{day}.log.witness"
            if witness.read_bytes() != old.encode():
                return Verdict.wrong(f"{path} was modified in place before it was replaced")
        summary.append(f"written {day} {len(days[day])}")
    changed = sum(1 for line in summary if line.startswith("written"))
    summary.append(f"{changed} written, {len(summary) - changed} unchanged")
    if outcome.stdout.splitlines() != summary:
        return Verdict.wrong(f"printed {outcome.stdout.splitlines()}, expected {summary}")
    if orphans:
        if outcome.stderr.strip() != f"orphaned {orphans}":
            return Verdict.wrong(f"standard error is {outcome.stderr.strip()[:60]!r}, expected 'orphaned {orphans}'")
    elif outcome.stderr.strip():
        return Verdict.wrong("something was printed to standard error although no line was orphaned")
    return Verdict.ok(days=len(days), orphans=orphans)
