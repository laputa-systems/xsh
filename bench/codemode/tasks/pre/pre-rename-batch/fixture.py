import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

PLANS = {
    "public": {
        "files": [
            "Quarterly Report.PDF", "holiday_photo__01.JPG", "My--Notes  v2.txt", "already-ok.txt",
            "Archive.TAR.GZ", "_draft_.md", ".Hidden File", "x.txt", "Zeta file.Txt",
        ],
        "dirs": {"Sub Dir": ["Inner File.TXT"]},
        "links": {"Link Name": "already-ok.txt"},
    },
    "collide": {
        "files": ["Alpha One.TXT", "Third_One.md", "Fine.txt", "ok.txt", "Zed_Q.txt", "zed q.TXT", "ZED--Q.txt.bak"],
        "dirs": {},
        "links": {},
    },
    "occupied": {
        "files": ["Alpha One.TXT", "Beta_Two.md", "Notes Old.txt", "notes-old.md", "Zulu Pad", "plain.txt"],
        "dirs": {"zulu-pad": ["inside.txt"]},
        "links": {"Dangling Link": "missing-target"},
    },
    "edges": {
        "files": [
            "Mixed.Case.", ".ENV", "a - b - c.txt", "-lead.TXT", "trail-.txt", "UPPER", "Éclair Recipe.TXT",
            "___.txt", "two..dots.Name.TXT", "-_-.md", "v1.2_Final Release.Tar.GZ", "no_ext_ ", "dash-ed.txt",
        ],
        "dirs": {"KEEP_THIS Dir": []},
        "links": {},
    },
}


def split_name(name: str) -> tuple[str, str]:
    dot = name.rfind(".")
    if 0 < dot < len(name) - 1:
        return name[:dot], name[dot:]
    return name, ""


def lower(text: str) -> str:
    return "".join(c.lower() if "A" <= c <= "Z" else c for c in text)


def normalize(name: str) -> str:
    stem, extension = split_name(name)
    core = re.sub(r"[ _-]+", "-", lower(stem)).strip("-")
    if not core:
        return name
    return core + lower(extension)


def plan(variant: str) -> dict:
    spec = PLANS[variant]
    entries = list(spec["files"]) + list(spec["dirs"]) + list(spec["links"])
    mapping = {name: normalize(name) for name in sorted(spec["files"], key=lambda n: n.encode())}
    mapping = {old: new for old, new in mapping.items() if old != new}
    targets = list(mapping.values())
    refused = any(targets.count(new) > 1 or new in entries for new in targets)
    return {"mapping": mapping, "refused": refused}


def setup(variant: str, work: Path) -> Setup:
    spec = PLANS[variant]
    for name in spec["files"]:
        write(work, f"inbox/{name}", f"content of {name}\n")
    for directory, inner in spec["dirs"].items():
        (work / "inbox" / directory).mkdir(parents=True, exist_ok=True)
        for name in inner:
            write(work, f"inbox/{directory}/{name}", f"inner {name}\n")
    for name, target in spec["links"].items():
        symlink(work, f"inbox/{name}", target)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    wanted = plan(variant)
    before, after = outcome.before, outcome.after
    if wanted["refused"]:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if not outcome.stderr.strip():
            return Verdict.wrong("a refused batch printed nothing to standard error")
        if after != before:
            changed = sorted(set(before) ^ set(after) | {p for p in before.keys() & after.keys() if before[p] != after[p]})
            return Verdict.wrong(f"a refused batch changed {changed[:6]}")
        if outcome.stdout.strip():
            return Verdict.wrong("a refused batch printed to standard output")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    mapping = wanted["mapping"]
    expected = {}
    for path, info in before.items():
        parts = path.split("/")
        if len(parts) == 2 and parts[0] == "inbox" and parts[1] in mapping:
            expected[f"inbox/{mapping[parts[1]]}"] = info
        else:
            expected[path] = info
    if set(after) != set(expected):
        return Verdict.wrong(f"the tree holds {sorted(set(after) ^ set(expected))[:6]} where it should not or lacks them")
    for path, info in expected.items():
        got = after[path]
        keys = ("kind", "size", "sha256", "inode", "mode", "target")
        if any(got.get(k) != info.get(k) for k in keys):
            return Verdict.wrong(f"{path} is not the file that should be there (it was copied or changed)")
    lines = [f"{old} -> {new}" for old, new in mapping.items()]
    found = outcome.stdout.splitlines()
    if found != lines:
        return Verdict.wrong(f"the printed mapping {found[:4]} differs from {lines[:4]}")
    return Verdict.ok(renamed=len(mapping))
