import hashlib
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

# A checksum entry is (file name, kind of digest, notation); the notation shapes the listed line.
# kind: "good" lists the file's real digest, "stale" the digest of other content, "none" a digest of nothing real.

WELL_FORMED = re.compile(r"^([0-9a-fA-F]{64}) [ *](.+)$")


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


FILES = {
    "public": {
        "notes.txt": b"release notes\n",
        "data/blob.bin": bytes(range(256)) * 4,
        "data/my report.txt": b"quarterly figures\n",
        "tampered.cfg": b"mode = safe\n",
        "docs/readme.md": b"# docs\n",
    },
    "clean": {
        "a.txt": b"alpha\n",
        "b c.txt": b"bravo charlie\n",
        "empty.dat": b"",
        "dir/z": b"zulu",
    },
    "malformed": {"a.txt": b"alpha\n", "b.txt": b"beta\n", "c.txt": b"gamma\n"},
    "nolist": {"a.txt": b"alpha\n"},
}

SUM_LINES = {
    "public": [
        ("notes.txt", "good", " "),
        ("data/blob.bin", "good", "*"),
        ("tampered.cfg", "stale", " "),
        ("data/my report.txt", "good", " "),
        ("old/removed.txt", "stale", " "),
        ("docs", "stale", " "),
        ("docs/readme.md", "good", " "),
    ],
}


def clean_lines() -> list[str]:
    files = FILES["clean"]
    return [
        digest(files["a.txt"]).upper() + "  a.txt",
        "",
        digest(files["b c.txt"]) + " *b c.txt",
        "   \t ",
        digest(files["empty.dat"]) + "  empty.dat",
        digest(files["a.txt"]) + "  a.txt",
        digest(files["dir/z"]) + "  dir/z",
    ]


def list_text(variant: str) -> str | None:
    if variant == "public":
        files = FILES["public"]
        rows = []
        for name, kind, mark in SUM_LINES["public"]:
            if kind == "good":
                value = digest(files[name])
            else:
                value = digest(b"something else entirely\n")
            rows.append(f"{value} {mark}{name}")
        return "\n".join(rows) + "\n"
    if variant == "clean":
        return "\n".join(clean_lines())
    if variant == "malformed":
        files = FILES["malformed"]
        rows = [
            digest(files["a.txt"]) + "  a.txt",
            digest(files["b.txt"])[:63] + "  b.txt",
            "",
            digest(b"not gamma\n") + "  c.txt",
            digest(files["c.txt"]) + " c.txt",
            "zz" + digest(files["c.txt"])[2:] + "  c.txt",
            digest(files["c.txt"]) + "  ",
        ]
        return "\n".join(rows) + "\n"
    return None


def expected(variant: str) -> tuple[int, list[str]]:
    """Exit status and the expected standard output lines."""
    text = list_text(variant)
    if text is None:
        return 2, []
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    entries = []
    for line in lines:
        if not line.strip(" \t"):
            continue
        match = WELL_FORMED.match(line)
        if match is None:
            return 2, []
        entries.append((match.group(1).lower(), match.group(2)))
    files = FILES[variant]
    rows, counts = [], {"OK": 0, "FAILED": 0, "MISSING": 0}
    for want, name in entries:
        if name not in files:
            verdict = "MISSING"
        else:
            verdict = "OK" if digest(files[name]) == want else "FAILED"
        counts[verdict] += 1
        rows.append(f"{verdict} {name}")
    rows.append(f"ok={counts['OK']} failed={counts['FAILED']} missing={counts['MISSING']}")
    status = 0 if counts["FAILED"] == 0 and counts["MISSING"] == 0 else 4
    return status, rows


def setup(variant: str, work: Path) -> Setup:
    for name, data in FILES[variant].items():
        write(work, name, data)
    if variant == "public":
        (work / "docs").mkdir(exist_ok=True)
    text = list_text(variant)
    if text is not None:
        write(work, "SHA256SUMS", text)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, rows = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    effects = tree_effects(outcome.before, outcome.after)
    if any(effects[k] for k in ("created", "deleted", "modified", "rewritten_same_content")):
        return Verdict.wrong(f"verification changed files: {effects}")
    if status == 2:
        if not outcome.stderr.strip():
            return Verdict.wrong("an unusable checksum list printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("an unusable checksum list printed results to standard output")
        return Verdict.ok()
    if outcome.stdout.splitlines() != rows:
        return Verdict.wrong("the printed results differ from the expected results")
    return Verdict.ok(entries=len(rows) - 1)
