from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

FILES = {
    "public": [
        "Report Final.TXT", "my_notes  v2.md", "Holiday Photo.JPG", "already-fine.txt", "README", "Budget_2024.CSV",
    ],
    "collide": [
        "A b.txt", "a B.txt", "a_b.txt", "Tax Return.pdf", "tax-return.pdf", "Reports 2024", "X Y.txt", "B c.txt",
        "b-c.txt", "Plain.txt", "Other Doc.txt",
    ],
    "tricky": [
        "a - b.txt", "notes.", "Archive_v2.TAR.GZ", "_Draft_.md", "  lead.txt", "UPPER", "Mixed.Case.Name",
        ".Old Notes.TXT", "..Odd Name", "File 01.txt", "no_ext", "Z_.txt", "a.b c",
    ],
    "clean": ["one.txt", "two-words.md", "x.TXT", "makefile", "a---b.txt"],
}
DIRECTORIES = {
    "public": ["Drafts"],
    "collide": ["reports-2024"],
    "tricky": ["Some Dir", "UPPER Dir.d"],
    "clean": [],
}
LINKS = {
    "public": [("Link To File.TXT", "already-fine.txt")],
    "collide": [("x-y.txt", "/work/nowhere")],
    "tricky": [("Dangling_Link", "missing")],
    "clean": [],
}
NESTED = {"public": ["Drafts/Inner File.TXT"], "collide": ["reports-2024/Old File.txt"], "tricky": [], "clean": []}


def normalize(name: str) -> str:
    dot = name.rfind(".")
    stem, extension = (name[:dot], name[dot:]) if dot >= 0 else (name, "")
    out = []
    for character in stem:
        if "A" <= character <= "Z":
            out.append(character.lower())
        elif character in " _":
            if not out or out[-1] != "\0":
                out.append("\0")
        else:
            out.append(character)
    return "".join(out).replace("\0", "-") + extension


def plan(variant: str) -> list[tuple[str, str, bool]]:
    taken = set(FILES[variant]) | set(DIRECTORIES[variant]) | {n for n, _ in LINKS[variant]}
    steps = []
    candidates = sorted(n for n in FILES[variant] if not n.startswith("."))
    for name in candidates:
        new = normalize(name)
        if new == name:
            continue
        if new in taken:
            steps.append((name, new, False))
        else:
            taken.add(new)
            steps.append((name, new, True))
    return steps


def setup(variant: str, work: Path) -> Setup:
    for name in FILES[variant]:
        write(work, f"inbox/{name}", f"content of {name}\n")
    for name in DIRECTORIES[variant]:
        (work / "inbox" / name).mkdir(parents=True, exist_ok=True)
    for name in NESTED[variant]:
        write(work, f"inbox/{name}", f"content of {name}\n")
    for name, target in LINKS[variant]:
        symlink(work, f"inbox/{name}", target)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    steps = plan(variant)
    status = 4 if any(not done for _, _, done in steps) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    lines = [f"{'rename' if done else 'skip'} {old} -> {new}" for old, new, done in steps]
    printed = outcome.stdout.split("\n")
    if printed and printed[-1] == "":
        printed.pop()
    if printed != lines:
        for number, (got, want) in enumerate(zip(printed, lines), start=1):
            if got != want:
                return Verdict.wrong(f"line {number} is {got[:60]!r}, expected {want!r}")
        return Verdict.wrong(f"{len(printed)} lines printed, expected {len(lines)}")
    moved = {f"inbox/{old}": f"inbox/{new}" for old, new, done in steps if done}
    wanted = {moved.get(path, path): path for path in outcome.before}
    if set(outcome.after) != set(wanted):
        missing = sorted(set(wanted) - set(outcome.after))
        extra = sorted(set(outcome.after) - set(wanted))
        return Verdict.wrong(f"the tree differs: missing {missing[:3]}, unexpected {extra[:3]}")
    for new, old in wanted.items():
        before, after = outcome.before[old], outcome.after[new]
        if before["kind"] != after["kind"] or before.get("target") != after.get("target"):
            return Verdict.wrong(f"{new} is not the same kind of entry as {old}")
        if before["kind"] == "file" and (
            before["sha256"] != after["sha256"] or before["inode"] != after["inode"] or before["mtime_ns"] != after["mtime_ns"]
        ):
            return Verdict.wrong(f"{new} is not the file that was {old}")
    return Verdict.ok()
