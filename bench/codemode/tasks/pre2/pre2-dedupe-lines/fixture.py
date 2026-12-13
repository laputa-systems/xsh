import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

FILES = {
    "public": {
        "a.txt": "alpha\nbeta\ngamma\nbeta\n",
        "b.txt": "gamma\ndelta\nalpha\nepsilon\n",
        "c.txt": "zeta\nbeta\neta\n",
    },
    "tricky": {
        "one.txt": "Apple  \r\nbanana\t\r\n\r\n  cherry\nApple\n",
        "two.txt": "apple\ncherry\n\t\n  cherry  \nx  y\nx y\nbanana",
        "empty.txt": "",
        "three.txt": "banana\nfig\r\n",
    },
    "missing": {"a.txt": "alpha\nbeta\n", "b.txt": "gamma\n"},
    "empty": {"blank.txt": "\n \n\t\r\n", "none.txt": ""},
}
ARGS = {
    "public": ["a.txt", "b.txt", "c.txt"],
    "tricky": ["one.txt", "empty.txt", "two.txt", "one.txt", "three.txt"],
    "missing": ["a.txt", "gone.txt", "b.txt"],
    "empty": ["blank.txt", "none.txt"],
}
EXISTING = {"public": None, "tricky": "stale line\n", "missing": "old content\n", "empty": "stale\n"}


def expected(variant: str) -> list[str] | None:
    kept: list[str] = []
    for name in ARGS[variant]:
        if name not in FILES[variant]:
            return None
        text = FILES[variant][name]
        lines = text.split("\n")
        if text.endswith("\n") or text == "":
            lines = lines[:-1]
        for line in lines:
            line = line.rstrip(" \t\r")
            if line and line not in kept:
                kept.append(line)
    return kept


def setup(variant: str, work: Path) -> Setup:
    for name, text in FILES[variant].items():
        write(work, f"in/{name}", text)
    if EXISTING[variant] is not None:
        write(work, "out.txt", EXISTING[variant])
        (work.parent / "out.txt.witness").hardlink_to(work / "out.txt")
    return Setup(argv=[f"/work/in/{name}" for name in ARGS[variant]])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    kept = expected(variant)
    if kept is None:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if not outcome.stderr.strip():
            return Verdict.wrong("the failure printed nothing to standard error")
        if "gone.txt" not in outcome.stderr:
            return Verdict.wrong("the message does not name the missing file")
        if outcome.stdout.strip():
            return Verdict.wrong("something was printed to standard output")
        if outcome.after != outcome.before:
            return Verdict.wrong("files under /work changed although an input was missing")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    extra = sorted(set(outcome.after) - set(outcome.before) - {"out.txt"})
    if extra:
        return Verdict.wrong(f"extra files were left in /work: {extra}")
    for path, info in outcome.before.items():
        if path != "out.txt" and outcome.after.get(path) != info:
            return Verdict.wrong(f"{path} changed")
    text = "".join(line + "\n" for line in kept)
    if not (work / "out.txt").is_file() or (work / "out.txt").read_bytes() != text.encode():
        return Verdict.wrong("out.txt differs from the expected text")
    if outcome.stdout.strip() != str(len(kept)):
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:40]!r}, expected {len(kept)}")
    witness = work.parent / "out.txt.witness"
    if witness.exists() and witness.read_text() != EXISTING[variant]:
        return Verdict.wrong("out.txt was written in place instead of renamed over")
    return Verdict.ok()
