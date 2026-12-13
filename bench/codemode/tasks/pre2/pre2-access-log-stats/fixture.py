import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, tree_effects, write

CLASSES = ("2xx", "3xx", "4xx", "5xx")
FORM = re.compile(
    r'[^ ]+ [^ ]+ [^ ]+ \[[^\]]+\] "[A-Z]+ (/[^ "]*) HTTP/[0-9]+\.[0-9]+" ([2-5])[0-9]{2} (?:-|[0-9]+)\Z'
)


def entry(host: str, user: str, target: str, status: int, size: str = "512", method: str = "GET") -> str:
    return f'{host} - {user} [10/Oct/2025:13:55:36 +0000] "{method} {target} HTTP/1.1" {status} {size}'


# Each log is a list of raw lines (bytes) that are joined with newlines; "ends" says whether the
# file ends with a newline. "requests" are the valid (path, status) pairs and "malformed" the count.
LOGS = {
    "public": {
        "lines": [
            entry("10.0.0.1", "-", "/", 200),
            entry("10.0.0.2", "alice", "/index.html", 200, "1043"),
            entry("10.0.0.1", "-", "/api/items?page=2", 200, "88"),
            entry("10.0.0.3", "-", "/api/items", 404, "-"),
            entry("10.0.0.4", "bob", "/api/items?page=1&sort=asc", 500, "0"),
            entry("10.0.0.2", "alice", "/index.html", 304, "0"),
            entry("10.0.0.5", "-", "/login", 302, "0", "POST"),
            "10.0.0.6 - - [10/Oct/2025:13:56:01 +0000] \"GET /broken HTTP/1.1\" 200",
            entry("10.0.0.7", "-", "/index.html", 503, "12"),
            "not a log line at all",
            entry("10.0.0.7", "-", "/login", 401, "33", "POST"),
            entry("10.0.0.8", "-", "/index.html", 200, "1043"),
        ],
        "ends": True,
    },
    "edges": {
        "lines": [
            entry("h1", "-", "/a", 200),
            entry("h1", "-", "/a/", 200),
            entry("h1", "-", "/a?x=1", 404),
            entry("h1", "-", "/a?", 404),
            entry("h1", "-", "/?q=1", 200),
            entry("h1", "-", "/", 301),
            entry("h1", "-", "/-a", 200),
            entry("h1", "-", "/a-b", 200),
            entry("h1", "-", "/a/b", 200),
            entry("h1", "-", "/A", 200),
            entry("h1", "-", "/caf\u00e9", 200),
            entry("h1", "-", "/cafz", 500),
            entry("h1", "-", "/a?b?c", 200),
            entry("h1", "-", "/z", 199),
            entry("h1", "-", "/z", 600),
            entry("h1", "-", "/z", 99),
            entry("h1", "-", "/z", 1000),
            entry("h1", "-", "/z", 200, "-1"),
            entry("h1", "-", "/z", 200, "12x"),
            entry("h1", "-", "/z", 200, "-"),
            entry("h1", "-", "/z", 200, method="get"),
            entry("h1", "-", "z", 200),
            "h1 - - [10/Oct/2025:13:55:36 +0000] \"GET /z HTTP/2\" 200 5",
            "h1 - - [10/Oct/2025:13:55:36 +0000] \"GET /z HTTP/1.1\"  200 5",
            "h1 - - [10/Oct/2025:13:55:36 +0000] \"GET /z HTTP/1.1\" 200 5 extra",
            "h1 - - [10/Oct/2025:13:55:36 +0000] \"GET /z\" 200 5",
            "h1 - - [] \"GET /z HTTP/1.1\" 200 5",
            "h1 - [10/Oct/2025:13:55:36 +0000] \"GET /z HTTP/1.1\" 200 5",
            " h1 - - [10/Oct/2025:13:55:36 +0000] \"GET /z HTTP/1.1\" 200 5",
            "h1 - - [10/Oct/2025:13:55:36 +0000] \"GET /z HTTP/1.1\" 200 5 ",
            "h1 - - [10/Oct/2025 +0000] [x] \"GET /z HTTP/1.1\" 200 5",
            b"h1 - - [10/Oct/2025:13:55:36 +0000] \"GET /bad\xff HTTP/1.1\" 200 5",
            "",
            entry("h2", "carol", "/a", 200),
            "   ",
            entry("h2", "-", "/Z", 204),
        ],
        "ends": False,
    },
    "empty": {
        "lines": ["", "garbage", "", "10.0.0.1 - - [x] \"GET / HTTP/1.1\" 99 1", ""],
        "ends": True,
    },
}


def raw(variant: str) -> bytes:
    spec = LOGS[variant]
    text = b"\n".join(l if isinstance(l, bytes) else l.encode() for l in spec["lines"])
    return text + (b"\n" if spec["ends"] else b"")


def parse(line: bytes) -> tuple[str, str] | None:
    try:
        text = line.decode("utf-8")
    except UnicodeDecodeError:
        return None
    found = FORM.match(text)
    if found is None:
        return None
    return found.group(1).split("?", 1)[0], found.group(2) + "xx"


def expected(variant: str) -> dict:
    counts: dict[str, dict[str, int]] = {}
    malformed = 0
    for line in raw(variant).split(b"\n"):
        if line == b"":
            continue
        parsed = parse(line)
        if parsed is None:
            malformed += 1
            continue
        path, cls = parsed
        counts.setdefault(path, {c: 0 for c in CLASSES})[cls] += 1
    paths = {p: counts[p] for p in sorted(counts, key=lambda p: p.encode())}
    return {"malformed": malformed, "paths": paths}


def setup(variant: str, work: Path) -> Setup:
    if variant != "missing":
        write(work, "access.log", raw(variant))
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    effects = tree_effects(outcome.before, outcome.after)
    if any(effects[k] for k in ("created", "deleted", "modified")):
        return Verdict.wrong(f"the program changed files: {effects}")
    if variant == "missing":
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message on standard error")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    found, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    wanted = expected(variant)
    if not isinstance(found, dict) or found.get("malformed") != wanted["malformed"]:
        return Verdict.wrong("the malformed count differs from the expected one")
    paths = found.get("paths")
    if not isinstance(paths, dict) or paths != wanted["paths"]:
        return Verdict.wrong("the per-path counts differ from the expected ones")
    if list(paths) != list(wanted["paths"]):
        return Verdict.wrong("the paths are not in byte order")
    if any(list(v) != list(CLASSES) for v in paths.values()):
        return Verdict.wrong("a path does not list the four classes in order")
    return Verdict.ok(paths=len(paths), malformed=wanted["malformed"])
