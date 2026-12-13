import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

NAME = re.compile(r"[a-z][a-z0-9-]{0,31}")
LONG_OK = "a" + "b" * 31
LONG_BAD = "a" + "b" * 32

PUBLIC = {
    "api.json": '{"name": "api", "port": 8080, "replicas": 3, "tags": ["web", "edge"], "owner": "team-a"}',
    "db.json": '{"name": "db", "port": 5432}',
    "web.json": '{"name": "web", "port": 0}',
    "worker.json": '{"name": "Worker", "port": "9000"}',
    "cache.json": '{"port": 6379}',
}
BOUNDS = {
    "a1.json": '{"name": "%s", "port": 1, "replicas": 1, "tags": []}' % LONG_OK,
    "a2.json": '{"name": "%s", "port": 65535, "replicas": 10, "tags": ["x"]}' % LONG_BAD,
    "a3.json": '{"name": "a3", "port": 65536, "replicas": 11}',
    "a4.json": '{"name": "a4", "port": -1, "replicas": 0}',
    "a5.json": '{"name": "a5", "port": 8080.5, "replicas": 2.5}',
    "a6.json": '{"name": "a6", "port": true, "replicas": "3"}',
    "a7.json": '{"name": "a7", "port": null, "replicas": null}',
    "a8.json": '{"name": "9lives", "port": 80, "tags": ["a", 1]}',
    "a9.json": '{"name": "", "port": 80, "tags": "a"}',
    "b1.json": '{"name": "my_app", "port": 80, "tags": [["a"]]}',
    "b2.json": '{"name": 7, "port": [80], "tags": null}',
    "b3.json": '{"name": "ok-name-1", "port": {"n": 80}}',
}
FILES = {
    "B.json": '{"name": "svc", "port": 1}',
    "a.json": '{"name": "svc", "port": "x"}',
    ".hidden.json": '{"name": "hid", "port": 2}',
    "dup1.json": '{"name": "svc2"}',
    "dup2.json": '{"name": "svc2", "port": 3}',
    "dup3.json": '{"name": "svc2", "port": 3}',
    "bad1.json": '{"name": "Svc", "port": 4}',
    "bad2.json": '{"name": "Svc", "port": 4}',
    "broken.json": '{"name": "x", ',
    "empty.json": "",
    "list.json": '[{"name": "l", "port": 1}]',
    "nothing.json": "null",
    "text.json": '"just text"',
    "number.json": "12",
    "notes.json.bak": "not a config",
    "UPPER.JSON": '{"name": "upper"}',
    "sub/inner.json": '{"name": "inner"}',
}
CLEAN = {
    "one.json": '{"name": "one", "port": 22, "extra": [1, 2]}',
    "two.json": '{"name": "two", "port": 23, "replicas": 4, "tags": ["a", "b"]}',
    "A.json": '{"name": "a", "port": 24}',
}
PLANS = {"public": PUBLIC, "bounds": BOUNDS, "files": FILES, "clean": CLEAN}


def is_int(value: object) -> bool:
    return type(value) is int


def problems(text: str, taken: set[str]) -> tuple[list[str], str | None]:
    try:
        document = json.loads(text)
    except json.JSONDecodeError:
        return ["invalid-json"], None
    if not isinstance(document, dict):
        return ["not-an-object"], None
    found: list[str] = []
    name = document.get("name")
    valid = None
    if "name" not in document:
        found.append("name-missing")
    elif isinstance(name, str) and NAME.fullmatch(name):
        valid = name
        if name in taken:
            found.append("name-duplicate")
    else:
        found.append("name-invalid")
    if "port" not in document:
        found.append("port-missing")
    elif not is_int(document["port"]):
        found.append("port-type")
    elif not 1 <= document["port"] <= 65535:
        found.append("port-range")
    if "replicas" in document:
        if not is_int(document["replicas"]):
            found.append("replicas-type")
        elif not 1 <= document["replicas"] <= 10:
            found.append("replicas-range")
    if "tags" in document:
        tags = document["tags"]
        if not isinstance(tags, list) or not all(isinstance(item, str) for item in tags):
            found.append("tags-invalid")
    return sorted(found), valid


def expected(variant: str) -> tuple[int, list[str]]:
    configs = {n: t for n, t in PLANS[variant].items() if "/" not in n and n.endswith(".json")}
    lines: list[str] = []
    invalid = 0
    taken: set[str] = set()
    for name in sorted(configs, key=lambda n: n.encode()):
        found, valid = problems(configs[name], taken)
        if valid is not None:
            taken.add(valid)
        invalid += bool(found)
        lines += [f"{name}: {code}" for code in found]
    lines.append(f"checked {len(configs)} configs, {invalid} invalid")
    return (4 if invalid else 0), lines


def setup(variant: str, work: Path) -> Setup:
    (work / "configs").mkdir()
    for name, text in PLANS[variant].items():
        write(work, f"configs/{name}", text)
    (work / "configs" / "dir.json").mkdir()
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, lines = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    found = outcome.stdout.split("\n")
    if found and found[-1] == "":
        found.pop()
    if found != lines:
        for number, (got, want) in enumerate(zip(found, lines), start=1):
            if got != want:
                return Verdict.wrong(f"line {number} is {got[:60]!r}, expected {want!r}")
        return Verdict.wrong(f"{len(found)} lines printed, expected {len(lines)}")
    if outcome.after != outcome.before:
        return Verdict.wrong("files under /work changed")
    return Verdict.ok()
