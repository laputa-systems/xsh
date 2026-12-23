import os
import re
import stat
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

OCTAL = re.compile(r"^[0-7]{3}$")

# policy is the text of /work/policy.txt, or None when the file is absent.
PLANS = {
    "public": {
        "argv": ["/work/tree"],
        "policy": "755 /work/tree\n",
        "entries": [
            ("tree", "dir", 0o755),
            ("tree/bin", "dir", 0o755),
            ("tree/bin/tool", "file", 0o755),
            ("tree/bin/data", "file", 0o644),
            ("tree/docs", "dir", 0o700),
        ],
        "links": [("tree/bin/link", "data")],
    },
    "fix": {
        "argv": ["--fix", "/work/tree"],
        "policy": "700 /work/tree/private\n750 /work/tree\n",
        "entries": [
            ("tree", "dir", 0o755),
            ("tree/private", "dir", 0o750),
            ("tree/private/key", "file", 0o640),
            ("tree/readme", "file", 0o750),
            ("tree/pipe", "fifo", 0o600),
        ],
        "links": [("tree/private/link", "../readme")],
    },
    "specificity": {
        "argv": ["/work/site"],
        "policy": (
            "# site policy with comments and odd spacing\n"
            "\n"
            "\t751\t/\t\n"
            "  700 /work/site/a/b\n"
            "\t750\t\t/work/site/a\n"
            "740 /work/site/a\n"
            "   # indented comment\n"
            "755\t/work/site/c\t\n"
            "755 /work/site/c/d\n"
        ),
        "entries": [
            ("site", "dir", 0o700),
            ("site/a", "dir", 0o750),
            ("site/a/file", "file", 0o755),
            ("site/a/b", "dir", 0o705),
            ("site/a/b/deep", "file", 0o700),
            ("site/c", "dir", 0o755),
            ("site/c/d", "file", 0o600),
            ("site/unruled", "file", 0o666),
            ("site/.hidden", "file", 0o640),
            ("site/.dir", "dir", 0o755),
            ("site/.dir/.deep", "file", 0o644),
        ],
        "links": [],
    },
    "clean": {
        "argv": ["/work/tree"],
        "policy": "755 /work/tree/sub\n",
        "entries": [
            ("tree", "dir", 0o755),
            ("tree/sub", "dir", 0o755),
            ("tree/sub/run", "file", 0o755),
            ("tree/sub/suid", "file", 0o4755),
            ("tree/sub/sgid", "file", 0o2755),
            ("tree/sub/sticky", "dir", 0o1755),
            ("tree/file", "file", 0o755),
        ],
        "links": [],
    },
    "invalid": {
        "argv": ["/work/tree"],
        "policy": "755 /work/tree\n0644 /work/tree/data\n",
        "entries": [
            ("tree", "dir", 0o755),
            ("tree/data", "file", 0o600),
        ],
        "links": [],
    },
    "bad-args": {
        "argv": ["--fix", "/work/tree", "extra"],
        "policy": "755 /work/tree\n",
        "entries": [
            ("tree", "dir", 0o755),
            ("tree/file", "file", 0o600),
        ],
        "links": [],
    },
    "missing-root": {
        "argv": ["/work/missing"],
        "policy": "755 /work/missing\n",
        "entries": [
            ("tree", "dir", 0o755),
            ("tree/file", "file", 0o600),
        ],
        "links": [],
    },
    "missing-policy": {
        "argv": ["/work/tree"],
        "policy": None,
        "entries": [
            ("tree", "dir", 0o755),
            ("tree/file", "file", 0o600),
        ],
        "links": [],
    },
}


def parse_policy(text: str) -> list[tuple[str, int]] | None:
    rules: list[tuple[str, int]] = []
    for raw in text.split("\n"):
        line = raw.strip(" \t")
        if line == "" or line.startswith("#"):
            continue
        fields = re.split(r"[ \t]+", line)
        if len(fields) != 2:
            return None
        mode_text, path = fields
        if not OCTAL.fullmatch(mode_text):
            return None
        if not path.startswith("/") or (path != "/" and path.endswith("/")):
            return None
        rules.append((path, int(mode_text, 8)))
    return rules


def usage_error(plan: dict) -> bool:
    argv = plan["argv"]
    if not (len(argv) == 1 or (len(argv) == 2 and argv[0] == "--fix")):
        return True
    directories = {"/work/" + relative for relative, kind, _ in plan["entries"] if kind == "dir"}
    if argv[-1] not in directories:
        return True
    if plan["policy"] is None:
        return True
    return parse_policy(plan["policy"]) is None


def winner(path: str, rules: list[tuple[str, int]]) -> int | None:
    best_length = -1
    best_mode: int | None = None
    for rule_path, mode in rules:
        if rule_path != "/" and path != rule_path and not path.startswith(rule_path + "/"):
            continue
        length = len(rule_path.encode())
        if length >= best_length:
            best_length = length
            best_mode = mode
    return best_mode


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    if plan["policy"] is not None:
        write(work, "policy.txt", plan["policy"])
    for relative, kind, mode in plan["entries"]:
        if kind == "dir":
            path = work / relative
            path.mkdir(parents=True, exist_ok=True)
            os.chmod(path, mode)
        elif kind == "fifo":
            path = work / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            os.mkfifo(path)
            os.chmod(path, mode)
        else:
            write(work, relative, "content " + relative + "\n", mode=mode)
    for relative, target in plan["links"]:
        symlink(work, relative, target)
    return Setup(argv=list(plan["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if usage_error(plan):
        if outcome.after != outcome.before:
            return Verdict.wrong("the tree changed after a usage error")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        return Verdict.ok()
    rules = parse_policy(plan["policy"])
    fix = plan["argv"][0] == "--fix"
    mismatches: list[tuple[str, int, int]] = []
    expected_modes: dict[str, int] = {}
    for relative, kind, mode in plan["entries"]:
        if kind == "fifo":
            expected_modes[relative] = mode
            continue
        full = "/work/" + relative
        expected_modes[relative] = mode
        wanted = winner(full, rules)
        if wanted is not None and (mode & 0o777) != wanted:
            mismatches.append((full, mode & 0o777, wanted))
            if fix:
                expected_modes[relative] = wanted
    mismatches.sort(key=lambda item: item[0].encode())
    wanted_exit = 0 if fix else (4 if mismatches else 0)
    if outcome.exit != wanted_exit:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {wanted_exit}")
    if outcome.stderr != "":
        return Verdict.wrong("the program wrote to standard error")

    def octal(mode: int) -> str:
        return format(mode, "03o")

    wanted_lines = [f"{path} {octal(actual)} {octal(expected)}" for path, actual, expected in mismatches]
    printed = outcome.stdout.splitlines()
    if printed != wanted_lines or (wanted_lines and not outcome.stdout.endswith("\n")):
        return Verdict.wrong(f"printed {printed[:10]}, expected {wanted_lines[:10]}")
    if set(outcome.after) != set(outcome.before):
        extra = sorted(set(outcome.after) - set(outcome.before))
        missing = sorted(set(outcome.before) - set(outcome.after))
        return Verdict.wrong(f"entries changed: created {extra}, deleted {missing}")
    if plan["policy"] is not None and outcome.after["policy.txt"] != outcome.before["policy.txt"]:
        return Verdict.wrong("the policy file changed")
    for relative, kind, _ in plan["entries"]:
        before = outcome.before[relative]
        after = outcome.after[relative]
        if kind == "fifo":
            if after.get("kind") != "other" or before.get("kind") != "other":
                return Verdict.wrong(f"{relative} is no longer a special file")
            info = os.lstat(work / relative)
            if not stat.S_ISFIFO(info.st_mode):
                return Verdict.wrong(f"{relative} is no longer a FIFO")
            if stat.S_IMODE(info.st_mode) != (expected_modes[relative] & 0o777):
                return Verdict.wrong(f"{relative} changed its mode")
            continue
        if after.get("mode") != expected_modes[relative]:
            return Verdict.wrong(f"{relative} has mode {after.get('mode')}, expected {expected_modes[relative]}")
        if kind == "file":
            for field in ("kind", "size", "sha256", "mtime_ns", "inode"):
                if before.get(field) != after.get(field):
                    return Verdict.wrong(f"{relative} changed its {field}")
        elif before.get("kind") != after.get("kind"):
            return Verdict.wrong(f"{relative} changed kind")
    for relative, _ in plan["links"]:
        if outcome.before[relative] != outcome.after[relative]:
            return Verdict.wrong(f"symlink {relative} changed")
    return Verdict.ok(mismatches=len(mismatches))
