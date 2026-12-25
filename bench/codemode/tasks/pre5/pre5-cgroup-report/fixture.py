import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

FIELDS = ("memory.current", "memory.max", "pids.current")
ROOT = "/work/hierarchy"

GROUPS = {
    "public": {
        ".": ("810\n", "1000\n", "35\n"),
        "batch": ("749\n", "1000\n", "120\n"),
        "api": ("900\n", "1000\n", "0007\n"),
        "api/worker": ("1120\n", "1000\n", "11"),
        "unlimited": ("2000\n", "max\n", "3\n"),
        "api-old": ("750", "1000\n", "2\n"),
        "large-near": ("751000000000\n", "1000000000000\n", "8\n"),
        "large-below": ("500000000\n", "1000000000\n", "9\n"),
        "zero-limit": ("0\n", "0\n", "0\n"),
    },
    "missing-counters": {
        ".": ("0\n", "max\n", "1\n"),
        "z-last": ("90\n", "100\n", "5\n"),
        "m-unlimited": ("1\n", "max\n", None),
        "b-broken/worker": ("89\n", "100\n", "4\n"),
        "b-broken": ("80\n", None, "3\n"),
        "a-first": ("85\n", "100\n", "2\n"),
        "n-incomplete": (None, "50\n", None),
    },
    "malformed": {
        ".": ("90\r\n", "100\n", "1\n"),
        "bare-cr": ("90\n", "100\r", "3\n"),
        "unicode-digits": ("\u0669\u0660\n", "100\n", "3\n"),
        "space": ("90 \n", "100\n", "3\n"),
        "suffix": ("90kb\n", "100\n", "3\n"),
        "sign": ("+90\n", "100\n", "3\n"),
        "extra-line": ("90\n\n", "100\n", "3\n"),
        "split-number": ("9\n0\n", "100\n", "3\n"),
        "empty-pids": ("1\n", "100\n", "\n"),
        "bad-limit": ("90\n", "Max\n", "3\n"),
        "bad-current": ("max\n", "100\n", "3\n"),
        "bad-pids": ("90\n", "max\n", "max\n"),
        "valid": ("95\n", "100\n", "0\n"),
    },
    "empty": {
        ".": ("0\n", "max", "0\n"),
        "idle": ("3\n", "10\n", "2\n"),
    },
}
INVALID_ARGV = {
    "no-args": [],
    "extra-args": [ROOT, "/work/extra"],
    "missing-root": ["/work/absent"],
    "file-root": ["/work/not-a-tree"],
}


def setup(variant: str, work: Path) -> Setup:
    groups = GROUPS.get(variant, GROUPS["public"])
    for path, values in groups.items():
        directory = work / "hierarchy" / path
        directory.mkdir(parents=True, exist_ok=True)
        for field, text in zip(FIELDS, values):
            if text is not None:
                write(work, (directory / field).relative_to(work).as_posix(), text)
    write(work, "hierarchy/cgroup.procs", "218\n387\n")
    if variant == "file-root":
        write(work, "not-a-tree", "This is a file.\n")
    return Setup(argv=list(INVALID_ARGV.get(variant, [ROOT])))


def counter(text: str | None, allow_max: bool = False) -> int | None:
    if allow_max and text in ("max", "max\n"):
        return None
    if text is None or re.fullmatch(r"[0-9]+\n?", text) is None:
        raise ValueError("missing or malformed counter")
    return int(text)


def expected(variant: str) -> tuple[int, dict | None]:
    if variant in INVALID_ARGV:
        return 2, None
    near = []
    skipped = []
    for path in sorted(GROUPS[variant], key=lambda name: name.encode("utf-8")):
        current_text, limit_text, pids_text = GROUPS[variant][path]
        try:
            current = counter(current_text)
            limit = counter(limit_text, allow_max=True)
            pids = counter(pids_text)
        except ValueError:
            skipped.append(path)
            continue
        if limit is not None and current * 4 >= limit * 3:
            near.append({"path": path, "current": current, "limit": limit, "pids": pids})
    return (4 if skipped else 0), {"near": near, "skipped": skipped}


def matches(actual: object, wanted: object) -> bool:
    if isinstance(wanted, dict):
        return isinstance(actual, dict) and actual.keys() == wanted.keys() and all(
            matches(actual[key], value) for key, value in wanted.items()
        )
    if isinstance(wanted, list):
        return isinstance(actual, list) and len(actual) == len(wanted) and all(
            matches(a, b) for a, b in zip(actual, wanted)
        )
    if isinstance(wanted, int):
        return type(actual) in (int, float) and actual == wanted
    return actual == wanted


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, report = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the scan timed out")
    if outcome.after != outcome.before:
        return Verdict.wrong("the program changed /work")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if status == 0 and outcome.stderr != "":
        return Verdict.wrong("a clean scan wrote to standard error")
    if status != 0 and outcome.stderr == "":
        return Verdict.wrong("the required standard error message is missing")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("invalid invocation wrote to standard output")
        return Verdict.ok()
    try:
        actual = json.loads(outcome.stdout)
    except (ValueError, RecursionError):
        return Verdict.wrong("standard output is not one JSON document")
    if not isinstance(actual, dict) or actual.keys() != report.keys():
        return Verdict.wrong("the report must contain exactly near and skipped")
    if not matches(actual["near"], report["near"]):
        return Verdict.wrong("near rows, values, or order differ")
    if not matches(actual["skipped"], report["skipped"]):
        return Verdict.wrong("skipped paths or their order differ")
    return Verdict.ok()
