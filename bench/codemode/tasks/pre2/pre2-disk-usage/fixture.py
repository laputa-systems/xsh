import os
import stat
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write


def fill(work: Path, relative: str, size: int) -> Path:
    return write(work, relative, "x" * size)


def public(work: Path) -> None:
    fill(work, "root/app/bin/run", 4000)
    fill(work, "root/app/src/main.c", 1200)
    fill(work, "root/app/src/.hidden", 300)
    fill(work, "root/app/src/util/x.h", 50)
    symlink(work, "root/app/latest", "bin/run")
    fill(work, "root/docs/a.md", 700)
    fill(work, "root/docs/b.md", 700)
    os.link(work / "root/docs/a.md", work / "root/docs/a-copy.md")
    fill(work, "root/.cache/blob", 2500)
    write(work, "root/.cache/.gitignore", "blob\n")
    fill(work, "root/data.bin", 9000)
    symlink(work, "root/shortcut", "app")
    (work / "root/empty").mkdir()


def links(work: Path) -> None:
    fill(work, "root/mid/shared.dat", 3000)
    (work / "root/aaa").mkdir(parents=True)
    os.link(work / "root/mid/shared.dat", work / "root/aaa/shared-link.dat")
    fill(work, "root/mid/own.txt", 100)
    os.link(work / "root/mid/shared.dat", work / "root/mid/second-name.dat")
    fill(work, "root/Zed/report.pdf", 450)
    os.link(work / "root/Zed/report.pdf", work / "root/zeta.pdf")
    fill(work, "root/solo/one.bin", 20)
    fill(work, "root/solo/two.bin", 20)
    os.link(work / "root/solo/one.bin", work / "root/solo/three.bin")
    fill(work, "outside.dat", 800)
    os.link(work / "outside.dat", work / "root/solo/outside-name.dat")
    symlink(work, "root/mid/to-zed", "../Zed")
    symlink(work, "root/aaa/dangling", "no-such-file")


def ties(work: Path) -> None:
    for name, size in [("b", 10), ("B", 10), ("a", 10), ("_x", 10), (".z", 10), ("a.b", 10), ("a-b", 10), ("big", 30)]:
        fill(work, f"root/{name}/f", size)
    fill(work, "root/my dir/inner file.txt", 10)
    fill(work, "root/plain.txt", 7)
    fill(work, "root/Plain.txt", 7)
    symlink(work, "root/a0", "b")
    (work / "root/z-empty").mkdir()


def missing(work: Path) -> None:
    fill(work, "elsewhere/data.bin", 123)


def notdir(work: Path) -> None:
    fill(work, "root", 64)


BUILD = {"public": public, "links": links, "ties": ties, "missing": missing, "notdir": notdir}
FAILING = ("missing", "notdir")


def totals(root: Path) -> list[tuple[int, str]]:
    seen: set[tuple[int, int]] = set()
    rows = []
    for name in sorted(os.listdir(root), key=lambda n: n.encode()):
        total = 0
        stack = [root / name]
        while stack:
            path = stack.pop()
            info = path.lstat()
            if stat.S_ISDIR(info.st_mode):
                stack.extend(path / child for child in os.listdir(path))
            elif stat.S_ISREG(info.st_mode):
                key = (info.st_dev, info.st_ino)
                if key not in seen:
                    seen.add(key)
                    total += info.st_size
        rows.append((total, name))
    return sorted(rows, key=lambda r: (-r[0], r[1].encode()))


def setup(variant: str, work: Path) -> Setup:
    write(work, "marker.txt", "keep\n")
    BUILD[variant](work)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    if variant in FAILING:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if not outcome.stderr.strip():
            return Verdict.wrong("a missing root printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a missing root printed to standard output")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    wanted = [f"{total}\t{name}" for total, name in totals(work / "root")]
    got = outcome.stdout.splitlines()
    if got != wanted:
        for index, (a, b) in enumerate(zip(got, wanted)):
            if a != b:
                return Verdict.wrong(f"line {index + 1} is {a!r}, expected {b!r}")
        return Verdict.wrong(f"{len(got)} lines printed, expected {len(wanted)}")
    return Verdict.ok(lines=len(wanted))
