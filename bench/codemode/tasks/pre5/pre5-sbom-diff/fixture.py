import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, write


PUBLIC = (
    [
        ("worker", "3.2.1"),
        ("web", "1.9"),
        ("legacy", "01.0"),
        ("db", "05.2"),
        ("agent", "2.4"),
        ("Codec", "1"),
        ("cafe", "1"),
        ("build", "2.9007199254740990"),
    ],
    [
        ("web", "01.10"),
        ("metrics", "00.7"),
        ("worker", "3.2"),
        ("agent", "2.4.1"),
        ("db", "5.02.0"),
        ("codec", "2"),
        ("cafe-alt", "2"),
        ("build", "2.9007199254740991"),
    ],
)

# Both suffixes go in each category, in reverse UTF-8 order in the inputs.
for suffix in ("z", "A"):
    PUBLIC[0].extend([
        (f"gone-{suffix}", "1"),
        (f"up-{suffix}", "1"),
        (f"down-{suffix}", "2"),
    ])
    PUBLIC[1].extend([
        (f"new-{suffix}", "1"),
        (f"up-{suffix}", "2"),
        (f"down-{suffix}", "1"),
    ])

BAD_JSON = ([("web", "1.9")], '[["web","1.10"],]')
PLANS = {
    "public": PUBLIC,
    "bad-version": (
        [("web", "1.9"), ("db", "5.2")],
        [("web", "1.10"), ("broken", "2..4"), ("db", "6")],
    ),
    "non-ascii-digit": (
        [("web", "1.9"), ("broken", "٢.4"), ("db", "5.2")],
        [("web", "1.10"), ("db", "6")],
    ),
    "version-newline": (
        [("web", "1.9")],
        [("web", "1.10\n")],
    ),
    "bad-json": BAD_JSON,
    "duplicate": (
        [("web", "1.9")],
        [("web", "1.10"), ("db", "5.2"), ("web", "1.10")],
    ),
    "empty": ([], []),
    "usage": BAD_JSON,
}

VERSION = re.compile(r"[0-9]+(?:\.[0-9]+)*")
CATEGORIES = ("added", "removed", "upgraded", "downgraded")


def contents(data: str | list) -> str:
    return data if isinstance(data, str) else json.dumps(data, ensure_ascii=False)


def argv(variant: str) -> list[str]:
    return ["extra"] if variant == "usage" else []


def inventory(data: str | list) -> dict[str, str]:
    result: dict[str, str] = {}
    for name, version in json.loads(contents(data)):
        if name in result or VERSION.fullmatch(version) is None:
            raise ValueError("invalid inventory")
        result[name] = version
    return result


def version_key(version: str) -> tuple[tuple[int, str], ...]:
    digits = [part.lstrip("0") for part in version.split(".")]
    while digits and not digits[-1]:
        digits.pop()
    return tuple((len(part), part) for part in digits)


def expected(variant: str) -> tuple[int, dict | None]:
    if argv(variant):
        return 2, None
    try:
        before, after = (inventory(data) for data in PLANS[variant])
    except ValueError:
        return 4, None

    report = {category: [] for category in CATEGORIES}
    for name in sorted(before.keys() | after.keys(), key=lambda name: name.encode("utf-8")):
        if name not in before:
            report["added"].append({"name": name, "version": after[name]})
        elif name not in after:
            report["removed"].append({"name": name, "version": before[name]})
        else:
            old, new = before[name], after[name]
            old_key, new_key = version_key(old), version_key(new)
            if old_key != new_key:
                category = "upgraded" if old_key < new_key else "downgraded"
                report[category].append({"name": name, "from": old, "to": new})
    return 0, report


def setup(variant: str, work: Path) -> Setup:
    before, after = PLANS[variant]
    write(work, "before.json", contents(before))
    write(work, "after.json", contents(after))
    return Setup(argv=argv(variant))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, report = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.after != outcome.before:
        return Verdict.wrong("the file tree under /work changed")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("an error printed to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("an error needs a standard error diagnostic")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("a successful comparison printed to standard error")
    actual, error = stdout_json(outcome)
    if error is not None:
        return Verdict.wrong(error)
    if not isinstance(actual, dict) or actual.keys() != report.keys():
        return Verdict.wrong("the report must have exactly the four specified fields")
    for category in CATEGORIES:
        if actual[category] != report[category]:
            return Verdict.wrong(f"{category} has incorrect entries, versions, or order")
    return Verdict.ok()
