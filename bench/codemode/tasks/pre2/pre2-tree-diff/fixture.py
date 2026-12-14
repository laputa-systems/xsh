from pathlib import Path

from fixtures import FIXED_MTIME, Outcome, Setup, Verdict, symlink, write

LATER = FIXED_MTIME + 86_400


def f(content: str) -> tuple[str, bytes]:
    return ("file", content.encode())


def link(target: str) -> tuple[str, str]:
    return ("link", target)


# Each side maps an entry path to ("file", bytes) or ("link", target text); "dirs" are extra
# empty directories. Directories that hold entries are created implicitly.
TREES = {
    "public": {
        "a": {
            "README": f("hello\n"),
            "src/main.c": f("int main(void) { return 0; }\n"),
            "src/util.c": f("version one\n"),
            "src/old.c": f("going away\n"),
            "docs/guide.txt": f("read the guide\n"),
            "docs/.hidden": f("secret\n"),
            "current": link("src/main.c"),
            "shared": link("docs"),
        },
        "b": {
            "README": f("hello\n"),
            "src/main.c": f("int main(void) { return 0; }\n"),
            "src/util.c": f("version two\n"),
            "src/new.c": f("fresh\n"),
            "docs/guide.txt": f("read the guide!\n"),
            "docs/.hidden": f("secret\n"),
            "current": link("src/util.c"),
            "shared": link("docs"),
        },
        "dirs": {"a": [], "b": ["empty"]},
    },
    "edges": {
        "a": {
            "a-b": f("only in a"),
            "a/b": f("same size 1"),
            "a/c": f("only in a too"),
            "same-size": f("abcd"),
            "empty": f(""),
            "x": f("a file in a"),
            "d/e": f("inside a directory"),
            "lnk": link("t.txt"),
            "t.txt": f("old text"),
            "dangling": link("nowhere"),
            "dangling2": link("nowhere"),
            "fl": f("t.txt"),
            "tl": link("t.txt/"),
            "sp ace/file name.txt": f("one"),
            ".hid/.f": f("hidden file"),
            "caf\u00e9/menu.txt": f("tea"),
            "same/deep/er/file": f("unchanged"),
            "tolink": link("same"),
        },
        "b": {
            "a.b": f("only in b"),
            "a/b": f("same size 2"),
            "same-size": f("abce"),
            "empty2": f(""),
            "x/y": f("now a directory"),
            "d": link("e"),
            "lnk": link("t.txt"),
            "t.txt": f("new text"),
            "dangling": link("nowhere"),
            "dangling2": link("elsewhere"),
            "fl": link("t.txt"),
            "tl": link("t.txt"),
            "sp ace/file name.txt": f("two"),
            "caf\u00e9/menu.txt": f("coffee"),
            "same/deep/er/file": f("unchanged"),
            "tolink": link("same"),
            "z/new-link": link("../a/b"),
        },
        "dirs": {"a": ["gone-dir"], "b": ["fresh-dir/inner"]},
    },
    "identical": {
        "a": {
            "one.txt": f("1\n"),
            "dir/two.txt": f("2\n"),
            "dir/link": link("two.txt"),
            "out": link("/etc/hostname"),
            "big.bin": ("file", bytes(range(256)) * 400),
        },
        "b": {
            "one.txt": f("1\n"),
            "dir/two.txt": f("2\n"),
            "dir/link": link("two.txt"),
            "out": link("/etc/hostname"),
            "big.bin": ("file", bytes(range(256)) * 400),
        },
        "dirs": {"a": [], "b": ["extra"]},
    },
    "missing": {
        "a": {"one.txt": f("1\n")},
        "b": None,
        "dirs": {"a": [], "b": []},
    },
}


def expected(variant: str) -> list[str]:
    a, b = TREES[variant]["a"], TREES[variant]["b"]
    lines = {}
    for path in set(a) | set(b):
        if path not in b:
            lines[path] = f"- {path}"
        elif path not in a:
            lines[path] = f"+ {path}"
        elif a[path] != b[path]:
            lines[path] = f"~ {path}"
    return [lines[p] for p in sorted(lines, key=lambda p: p.encode())]


def build(work: Path, side: str, entries: dict, dirs: list[str], mtime: int, mode: int) -> None:
    (work / side).mkdir(parents=True, exist_ok=True)
    for relative in dirs:
        (work / side / relative).mkdir(parents=True, exist_ok=True)
    for path, (kind, value) in entries.items():
        if kind == "file":
            write(work, f"{side}/{path}", value, mode=mode, mtime=mtime)
        else:
            symlink(work, f"{side}/{path}", value)


def setup(variant: str, work: Path) -> Setup:
    trees = TREES[variant]
    build(work, "a", trees["a"], trees["dirs"]["a"], FIXED_MTIME, 0o644)
    if trees["b"] is not None:
        build(work, "b", trees["b"], trees["dirs"]["b"], LATER, 0o600)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("the program changed the file tree")
    if variant == "missing":
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message on standard error")
        return Verdict.ok()
    lines = expected(variant)
    status = 4 if lines else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stdout.splitlines() != lines:
        return Verdict.wrong("the reported lines differ from the expected ones")
    if outcome.stdout and not outcome.stdout.endswith("\n"):
        return Verdict.wrong("the last line does not end with a newline")
    return Verdict.ok(reported=len(lines))
