import hashlib
import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

MANIFEST = "manifest.json"

PLANS = {
    "public": {
        "files": {
            "README.md": b"readme\n",
            "src/main.c": b"int main(void) { return 0; }\n",
            "src/util/helpers.h": b"#pragma once\n",
            "src/cache.tmp": b"scratch\n",
            "build/out.o": b"\x7fELF-object",
            "docs/notes.txt": b"notes\nmore notes\n",
        },
        "links": {},
        "exclude": "# generated files\n*.tmp\nbuild\n\n  \t\n",
        "manifest": "stale",
        "state": "updated",
    },
    "same": {
        "files": {"a.txt": b"alpha\n", "logs/x.log": b"noise\n", "z/deep/c.bin": b"\x00\x01\x02", "z/b.txt": b""},
        "links": {},
        "exclude": "*.log\n",
        "manifest": "reformatted",
        "state": "unchanged",
    },
    "tricky": {
        "files": {
            ".hidden": b"h\n",
            ".config/settings.ini": b"[a]\nb=1\n",
            ".git/HEAD": b"ref: refs/heads/main\n",
            "a-b.txt": b"dash\n",
            "a/b.txt": b"slash\n",
            "a.txt": b"dot\n",
            "B.txt": b"upper\n",
            "empty.dat": b"",
            "v1.0[beta].txt": b"brackets\n",
            "v1.0b.txt": b"b\n",
            "data1.csv": b"1\n",
            "data10.csv": b"10\n",
            "data.csv": b"0\n",
            "deep/er/est/file.txt": b"deep\n",
            "deep/skip/inner.txt": b"skipped\n",
            ".old.bak": b"old\n",
            "keep/x{1,2}.txt": b"braces\n",
            "keep/x1.txt": b"one\n",
        },
        "links": {"link.txt": "a.txt", "linkdir": "deep", "dangling": "nowhere"},
        "exclude": "# patterns\n  *.bak\t\n.git\nskip\n*[beta]*\ndata?.csv\nx{1,2}.txt\n",
        "manifest": None,
        "state": "updated",
    },
    "fresh": {
        "files": {"one.txt": b"1\n", "dir/two.txt": b"22\n", "dir/sub/three.txt": b"333\n"},
        "links": {},
        "exclude": None,
        "manifest": "garbage",
        "state": "updated",
    },
}


def pattern_regex(pattern: str) -> re.Pattern[str]:
    source = "".join(".*" if c == "*" else "." if c == "?" else re.escape(c) for c in pattern)
    return re.compile(f"^{source}$", re.DOTALL)


def patterns(variant: str) -> list[re.Pattern[str]]:
    found = []
    for raw in (PLANS[variant]["exclude"] or "").splitlines():
        line = raw.strip(" \t")
        if line and not line.startswith("#"):
            found.append(pattern_regex(line))
    return found


def expected(variant: str) -> list[dict]:
    rules = patterns(variant)
    rows = []
    for relative, content in PLANS[variant]["files"].items():
        if any(rule.match(part) for part in relative.split("/") for rule in rules):
            continue
        rows.append({"path": relative, "size": len(content), "sha256": hashlib.sha256(content).hexdigest()})
    return sorted(rows, key=lambda row: row["path"].encode())


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    for relative, content in plan["files"].items():
        write(work, f"tree/{relative}", content)
    for name, target in plan["links"].items():
        symlink(work, f"tree/{name}", target)
    if plan["exclude"] is not None:
        write(work, "exclude.txt", plan["exclude"])
    rows = expected(variant)
    kind = plan["manifest"]
    if kind == "stale":
        old = [dict(row) for row in rows]
        old[1] = {**old[1], "sha256": "0" * 64}
        write(work, MANIFEST, json.dumps(old))
    elif kind == "reformatted":
        swapped = [{"sha256": r["sha256"], "size": r["size"], "path": r["path"]} for r in rows]
        write(work, MANIFEST, json.dumps(swapped, indent=4) + "\n\n")
    elif kind == "garbage":
        write(work, MANIFEST, "not json {")
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    rows = expected(variant)
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if outcome.stdout != f"{plan['state']} {len(rows)}\n":
        return Verdict.wrong("the printed line differs from the expected state and count")
    for relative, info in outcome.before.items():
        if relative != MANIFEST and outcome.after.get(relative) != info:
            return Verdict.wrong(f"{relative} was changed")
    extra = sorted(set(outcome.after) - set(outcome.before) - {MANIFEST})
    if extra:
        return Verdict.wrong(f"unexpected new files: {extra}")
    before = outcome.before.get(MANIFEST)
    after = outcome.after.get(MANIFEST)
    if after is None or after["kind"] != "file":
        return Verdict.wrong("manifest.json is missing")
    if plan["state"] == "unchanged":
        if before != after:
            return Verdict.wrong("manifest.json was touched although its value was current")
        return Verdict.ok(listed=len(rows))
    try:
        found = json.loads((work / MANIFEST).read_text())
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        return Verdict.wrong(f"manifest.json is not JSON: {error}")
    if found != rows:
        return Verdict.wrong("manifest.json differs from the expected manifest")
    if before is not None and before["inode"] == after["inode"]:
        return Verdict.wrong("manifest.json was overwritten in place, not replaced atomically")
    return Verdict.ok(listed=len(rows))
