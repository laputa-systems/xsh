from pathlib import Path

from fixtures import FIXED_MTIME, Outcome, Setup, Verdict, write

SRC_MTIME = FIXED_MTIME + 86_400
DST_MTIME = FIXED_MTIME

BINARY = bytes([0, 255, 254, 128, 10, 13, 0, 7]) * 3

# Each variant: the files and empty directories of /work/src and of /work/dst, and the arguments.
VARIANTS = {
    "public": {
        "argv": [],
        "src_files": {
            "README.md": b"mirror demo\n",
            ".gitignore": b"*.log\nbuild/\n",
            ".env": b"MODE=prod\n",
            "build.log": b"compiled 12 units\n",
            "app/main.txt": b"version 2\n",
            "app/lib/util.txt": b"shared helpers\n",
            "app/lib/extra.txt": b"extra helpers\n",
            "docs/guide.txt": b"read the guide\n",
            "docs/caf\u00e9 notes.txt": "caf\u00e9 notes\n".encode(),
            "assets/logo.bin": BINARY + b"\x01",
            "assets/blank.txt": b"",
            "data/rows.csv": b"id,name\n1,ann\n2,bo\n",
        },
        "src_dirs": ["cache", "app/empty"],
        "dst_files": {
            "README.md": b"mirror demo\n",
            ".gitignore": b"*.log\nbuild/\n",
            "app/main.txt": b"version 1\n",
            "app/lib/util.txt": b"shared helpers\n",
            "docs/guide.txt": b"read the guide\n",
            "assets/logo.bin": BINARY + b"\x02",
            "data/rows.csv": b"id,name\n1,ann\n2,bo\n",
            "old.txt": b"left over\n",
            "tmp/session.dat": b"stale\n",
            "tmp/deep/more.dat": b"stale\n",
            "docs/legacy/page.txt": b"gone\n",
        },
        "dst_dirs": ["docs/legacy/empty"],
    },
    "dryrun": {
        "argv": ["--dry-run"],
        "src_files": {
            "site/index.html": b"<h1>new</h1>\n",
            "site/style.css": b"body { margin: 0 }\n",
            ".htaccess": b"Options -Indexes\n",
            "keep.txt": b"same\n",
        },
        "src_dirs": ["site/img"],
        "dst_files": {
            "site/index.html": b"<h1>old</h1>\n",
            "keep.txt": b"same\n",
            "site/old.css": b"x\n",
            "scratch/a.txt": b"a\n",
        },
        "dst_dirs": ["site/archive"],
    },
    "swap": {
        "argv": [],
        "src_files": {
            "config": b"now a file\n",
            "data/index.txt": b"index\n",
            "app-notes.txt": b"notes\n",
            "app/run.sh": b"echo run\n",
            "README.txt": b"upper\n",
            "same/inner.txt": b"unchanged\n",
        },
        "src_dirs": ["logs/archive"],
        "dst_files": {
            "config/a.conf": b"a\n",
            "config/b/c.conf": b"c\n",
            "data": b"now a dir in src\n",
            "app-notes.txt": b"old notes\n",
            "app/run.sh": b"echo run\n",
            "readme.txt": b"lower\n",
            "same/inner.txt": b"unchanged\n",
            "logs": b"a file where src has a directory\n",
        },
        "dst_dirs": [],
    },
    "usage": {
        "argv": ["--dry-run", "--verbose"],
        "src_files": {"a.txt": b"new a\n", "b/c.txt": b"c\n"},
        "src_dirs": [],
        "dst_files": {"a.txt": b"old a\n", "z.txt": b"z\n"},
        "dst_dirs": [],
        "status": 2,
    },
}


def parents(path: str) -> list[str]:
    parts = path.split("/")[:-1]
    return ["/".join(parts[: i + 1]) for i in range(len(parts))]


def tree(files: dict, dirs: list) -> tuple[dict[str, bytes], set[str]]:
    contents = {path: (data if isinstance(data, bytes) else data.encode()) for path, data in files.items()}
    directories = set(dirs)
    for entry in list(contents) + list(directories):
        directories.update(parents(entry))
    return contents, directories


def plan(variant: str) -> list[str]:
    spec = VARIANTS[variant]
    src_files, src_dirs = tree(spec["src_files"], spec["src_dirs"])
    dst_files, dst_dirs = tree(spec["dst_files"], spec["dst_dirs"])
    rows = []
    for path in dst_files:
        if path not in src_files:
            rows.append((path, 0, f"delete {path}"))
    for path in dst_dirs:
        if path not in src_dirs:
            rows.append((path, 0, f"rmdir {path}"))
    for path in src_dirs:
        if path not in dst_dirs:
            rows.append((path, 1, f"mkdir {path}"))
    for path, data in src_files.items():
        if path not in dst_files:
            rows.append((path, 1, f"add {path}"))
        elif dst_files[path] != data:
            rows.append((path, 1, f"update {path}"))
    return [text for _, _, text in sorted(rows, key=lambda r: (r[0].encode(), r[1]))]


def final(variant: str) -> tuple[dict[str, bytes], set[str]]:
    spec = VARIANTS[variant]
    if "status" in spec:
        return tree(spec["dst_files"], spec["dst_dirs"])
    return tree(spec["src_files"], spec["src_dirs"])


def setup(variant: str, work: Path) -> Setup:
    spec = VARIANTS[variant]
    (work / "src").mkdir()
    (work / "dst").mkdir()
    for path, data in spec["src_files"].items():
        write(work, f"src/{path}", data, mtime=SRC_MTIME)
    for path in spec["src_dirs"]:
        (work / "src" / path).mkdir(parents=True, exist_ok=True)
    for path, data in spec["dst_files"].items():
        write(work, f"dst/{path}", data, mtime=DST_MTIME)
    for path in spec["dst_dirs"]:
        (work / "dst" / path).mkdir(parents=True, exist_ok=True)
    return Setup(argv=list(spec["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    spec = VARIANTS[variant]
    status = spec.get("status", 0)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    stray = sorted(p for p in set(outcome.after) - set(outcome.before) if not p.startswith(("src/", "dst/")) and p not in ("src", "dst"))
    if stray:
        return Verdict.wrong(f"unexpected entries in /work: {stray}")
    for path, info in outcome.before.items():
        if path.startswith("src") and outcome.after.get(path) != info:
            return Verdict.wrong(f"{path} in the source tree was changed")
    if status == 2:
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        if outcome.after != outcome.before:
            return Verdict.wrong("a usage error changed files")
        return Verdict.ok()
    lines = plan(variant)
    if outcome.stdout.splitlines() != lines:
        return Verdict.wrong(f"the printed plan differs from the expected plan ({len(lines)} lines expected)")
    if "--dry-run" in spec["argv"]:
        if outcome.after != outcome.before:
            return Verdict.wrong("a dry run changed files")
        return Verdict.ok(planned=len(lines))
    files, directories = final(variant)
    seen_files = {p[4:]: (work / p).read_bytes() for p, i in outcome.after.items() if p.startswith("dst/") and i["kind"] == "file"}
    seen_dirs = {p[4:] for p, i in outcome.after.items() if p.startswith("dst/") and i["kind"] == "dir"}
    other = [p for p, i in outcome.after.items() if p.startswith("dst/") and i["kind"] not in ("file", "dir")]
    if other:
        return Verdict.wrong(f"unexpected special entries in dst: {other}")
    if set(seen_files) != set(files):
        return Verdict.wrong(f"dst holds the wrong files: extra {sorted(set(seen_files) - set(files))}, missing {sorted(set(files) - set(seen_files))}")
    for path, data in files.items():
        if seen_files[path] != data:
            return Verdict.wrong(f"dst/{path} does not hold the source's bytes")
    if seen_dirs != directories:
        return Verdict.wrong(f"dst holds the wrong directories: extra {sorted(seen_dirs - directories)}, missing {sorted(directories - seen_dirs)}")
    old_files, _ = tree(spec["dst_files"], spec["dst_dirs"])
    for path, data in old_files.items():
        key = f"dst/{path}"
        if files.get(path) == data and key in outcome.before and outcome.before[key]["kind"] == "file":
            before, after = outcome.before[key], outcome.after[key]
            if (before["inode"], before["mtime_ns"]) != (after["inode"], after["mtime_ns"]):
                return Verdict.wrong(f"dst/{path} was rewritten although its content already matched")
    return Verdict.ok(planned=len(lines))
