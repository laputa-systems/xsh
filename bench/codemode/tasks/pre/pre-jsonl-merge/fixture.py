import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write

# Each file is a list of lines; the file is the lines joined with \n, plus a final \n unless NOFINAL.
FILES = {
    "public": (
        [
            '{"id": "u2", "name": "Bo", "email": "bo@old.example", "tags": ["a", "b"], "active": true}',
            '{"id": "u1", "name": "Ada", "score": 10}',
            '{"id": "u3", "name": "Cy", "address": {"city": "Oslo", "zip": "0150"}}',
            '{"id": "u9", "name": "Zed"}',
        ],
        [
            '{"id": "u3", "address": {"city": "Bergen"}, "score": null}',
            '{"id": "u2", "email": "bo@new.example", "tags": []}',
            '{"id": "u5", "name": "Eve", "note": "caf\u00e9 \u00fcn\u00ef"}',
            '{"id": "u1", "score": 12.5}',
        ],
        True,
    ),
    "order": (
        [
            '{"id": "b-2", "v": 1}',
            '',
            '{"v": 2, "id": "m"}',
            '  {"id": "B-3", "v": 3}  ',
            '{"id": "m", "w": "first", "x": [1, 2]}',
            '   ',
            '{"id": "a-1", "v": 5}',
            '{"id": "10", "v": 6}',
            '{"id": "9", "v": 7}',
            '{"id": "_x", "v": 8}',
            '{"id": "\u00e91", "v": 9}',
            '{"id": "m", "w": "second"}',
        ],
        [
            '{"id": "Z-0", "v": 10}',
            '{"id": "a-1", "v": 11, "extra": {"deep": {"k": 1}}}',
            '',
            '{"id": "a-1", "extra": {"other": true}}',
            '{"id": "9", "x": false, "v": null}',
            '{"id": "m", "x": [3]}',
        ],
        True,
    ),
    "malformed": (
        [
            '{"id": "k1", "v": 1}',
            '{"id": "k2", "v": ',
            '',
            '[1, 2, 3]',
            '{"name": "no id"}',
            '{"id": 7}',
            '{"id": "k3"} trailing',
            '{"id": "k4", "v": 4}',
            '"just text"',
        ],
        [
            'not json at all',
            '{"id": "k5"}',
            'null',
            '{"id": null}',
            '{"id": "k6", "v": 6}',
            '{"id": "k7"',
        ],
        False,
    ),
    "one-sided": (
        [],
        [
            '{"id": "w3", "n": 3}',
            '',
            '{"id": "w1", "n": 1, "list": [{"a": 1}]}',
            '{"id": "w2", "n": 2}',
            '{"id": "w1", "n": 11}',
        ],
        False,
    ),
}


def render(lines: list[str], final_newline: bool) -> str:
    if not lines:
        return ""
    return "\n".join(lines) + ("\n" if final_newline else "")


def parse(line: str) -> dict | None:
    try:
        value = json.loads(line)
    except json.JSONDecodeError:
        return None
    if not isinstance(value, dict) or not isinstance(value.get("id"), str):
        return None
    return value


def expected(variant: str) -> tuple[list[dict], list[str]]:
    first, second, _ = FILES[variant]
    merged: dict[str, dict] = {}
    problems = []
    for name, lines in (("a.jsonl", first), ("b.jsonl", second)):
        for number, line in enumerate(lines, start=1):
            if not line.strip():
                continue
            record = parse(line)
            if record is None:
                problems.append(f"{name}:{number}:")
                continue
            merged[record["id"]] = {**merged.get(record["id"], {}), **record}
    return [merged[i] for i in sorted(merged, key=lambda i: i.encode())], problems


def setup(variant: str, work: Path) -> Setup:
    first, second, final_newline = FILES[variant]
    write(work, "a.jsonl", render(first, True))
    write(work, "b.jsonl", render(second, final_newline))
    return Setup()


def canonical(value: object) -> str:
    return json.dumps(value, sort_keys=True, ensure_ascii=True)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    records, problems = expected(variant)
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] or effects["deleted"] or effects["modified"]:
        return Verdict.wrong(f"the input files were changed: {effects}")
    if problems:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("something was printed to standard output although an input line is malformed")
        found = [line for line in outcome.stderr.splitlines() if line.strip()]
        prefixes = [re.match(r"(?:a|b)\.jsonl:\d+:", line) for line in found]
        if any(p is None for p in prefixes):
            return Verdict.wrong("a standard error line does not start with FILE:LINE:")
        got = [p.group(0) for p in prefixes if p is not None]
        if got != problems:
            return Verdict.wrong(f"reported {got}, expected {problems}")
        return Verdict.ok(malformed=len(problems))
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    lines = outcome.stdout.splitlines()
    if any(not line.strip() for line in lines):
        return Verdict.wrong("standard output has a blank line")
    try:
        printed = [json.loads(line) for line in lines]
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"a printed line is not JSON: {error.msg}")
    if [p.get("id") if isinstance(p, dict) else None for p in printed] != [r["id"] for r in records]:
        return Verdict.wrong("the records are not the expected ids in byte order of id")
    for got, want in zip(printed, records):
        if canonical(got) != canonical(want):
            return Verdict.wrong(f"record {want['id']} differs from the expected merge")
    return Verdict.ok(records=len(records))
