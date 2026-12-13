import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, symlink, tree_effects, write

# Each variant: the root directory name, the arguments after it is filled in, the files
# (relative path to size in bytes) and the symbolic links (relative path to target).
VARIANTS = {
    "public": {
        "root": "tree",
        "argv": ["{root}"],
        "files": {
            "big.iso": 9000, "app/server.bin": 4096, "app/server.log": 1500, "app/lib/core.so": 7000,
            ".cache/blob": 6500, "docs/manual.pdf": 3000, "docs/notes.txt": 120, "ignored.tmp": 8000,
            "empty.dat": 0, "build/out.o": 2048,
        },
        "extra": {".gitignore": b"*.tmp\nbuild/\n"},
        "links": {"latest": "big.iso", "shortcut": "app/lib", "dangling": "nowhere", "far": "../elsewhere/huge.bin"},
        "outside": {"elsewhere/huge.bin": 20000},
    },
    "ext": {
        "root": "my files",
        "argv": ["--ext", "log", "--ext", "TXT", "--count", "10", "{root}"],
        "files": {
            "a.log": 900, "b.LOG": 700, "c.txt": 800, "d.tar.gz": 5000, ".hidden.log": 600, ".log": 4000,
            "notes.": 3000, "x.log.bak": 2500, "Makefile": 1800, "deep/er/e.Txt": 650, "deep/f.txt.log": 100,
            "deep/g.logs": 3300, "h.TxT": 650,
        },
        "extra": {},
        "links": {"link.log": "a.log"},
        "outside": {},
    },
    "ties": {
        "root": "t",
        "argv": ["--count", "6", "{root}"],
        "files": {
            "top.bin": 500, "a/b.txt": 100, "a-b.txt": 100, "a.txt": 100, "a b.txt": 100, "B.txt": 100,
            "\u00e9.txt": 100, "z/deep/y.txt": 100, "b": 100, "small": 99,
        },
        "extra": {},
        "links": {},
        "outside": {},
    },
    "usage": {
        "root": "tree",
        "argv": ["--count", "0", "{root}"],
        "files": {"a.bin": 10, "b.bin": 20},
        "extra": {},
        "links": {},
        "outside": {},
        "status": 2,
    },
}


def extension(name: str) -> str | None:
    dot = name.rfind(".")
    if dot <= 0 or dot == len(name) - 1:
        return None
    return name[dot + 1:]


def expected(variant: str) -> list[dict]:
    spec = VARIANTS[variant]
    argv = spec["argv"]
    count = int(argv[argv.index("--count") + 1]) if "--count" in argv else 5
    wanted = {argv[i + 1].lower() for i, a in enumerate(argv) if a == "--ext"} or None
    sizes = dict(spec["files"])
    for name, data in spec["extra"].items():
        sizes[name] = len(data)
    rows = []
    for path, size in sizes.items():
        if wanted is not None:
            found = extension(path.rsplit("/", 1)[-1])
            if found is None or found.lower() not in wanted:
                continue
        rows.append((-size, path.encode(), path, size))
    rows.sort()
    return [{"path": path, "bytes": size} for _, _, path, size in rows[:count]]


def setup(variant: str, work: Path) -> Setup:
    spec = VARIANTS[variant]
    root = spec["root"]
    (work / root).mkdir()
    for path, size in spec["files"].items():
        write(work, f"{root}/{path}", b"x" * size)
    for path, data in spec["extra"].items():
        write(work, f"{root}/{path}", data)
    for path, size in spec["outside"].items():
        write(work, path, b"y" * size)
    for path, target in spec["links"].items():
        symlink(work, f"{root}/{path}", target)
    return Setup(argv=[a.replace("{root}", f"/work/{root}") for a in spec["argv"]])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    spec = VARIANTS[variant]
    status = spec.get("status", 0)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.after != outcome.before:
        return Verdict.wrong(f"the listing changed files: {tree_effects(outcome.before, outcome.after)}")
    if status == 2:
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        return Verdict.ok()
    result, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    wanted = expected(variant)
    if result != wanted:
        return Verdict.wrong(f"the listed files differ from the expected {len(wanted)} files")
    return Verdict.ok(listed=len(wanted))
