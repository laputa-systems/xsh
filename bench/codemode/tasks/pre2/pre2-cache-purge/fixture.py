import json
from pathlib import Path

from fixtures import (
    Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, write,
)

LIMIT = 3
OK_MS = 300
ERROR_MS = 150
WAIT_MS = 100

HOST = "https://cdn.example.com"

# Each URL has the answers of its successive calls: "ok" or a failure kind.
PLANS = {
    "public": {
        "lines": [
            f"  {HOST}/a.css  ", "# retired assets", f"{HOST}/b.js", f"{HOST}/c.png", f"{HOST}/a.css", "",
            f"{HOST}/d.html", f"\t{HOST}/e.json", f"{HOST}/f.svg", "   ", f"{HOST}/g.woff", f"{HOST}/h.map",
        ],
        "script": {
            f"{HOST}/a.css": ["ok"], f"{HOST}/b.js": ["RateLimited", "ok"], f"{HOST}/c.png": ["NotFound"],
            f"{HOST}/d.html": ["RateLimited", "RateLimited", "ok"], f"{HOST}/e.json": ["Unavailable"],
            f"{HOST}/f.svg": ["RateLimited", "RateLimited", "RateLimited"], f"{HOST}/g.woff": ["ok"],
            f"{HOST}/h.map": ["PermissionDenied"],
        },
    },
    "calm": {
        "lines": [f"{HOST}/{n}" for n in ("one", "two", "three", "four", "five")],
        "script": {f"{HOST}/{n}": ["ok"] for n in ("one", "two", "three", "four", "five")},
    },
    "few": {
        "lines": [f"{HOST}/x", f"{HOST}/y", "# only two"],
        "script": {f"{HOST}/x": ["RateLimited", "ok"], f"{HOST}/y": ["ok"]},
    },
    "retries": {
        "lines": [f"{HOST}/r{n}" for n in range(1, 7)],
        "script": {
            f"{HOST}/r1": ["RateLimited", "NotFound"], f"{HOST}/r2": ["RateLimited", "RateLimited", "Timeout"],
            f"{HOST}/r3": ["Timeout"], f"{HOST}/r4": ["RateLimited", "RateLimited", "ok"],
            f"{HOST}/r5": ["Conflict"], f"{HOST}/r6": ["NotFound"],
        },
    },
}


def urls(variant: str) -> list[str]:
    found: list[str] = []
    for line in PLANS[variant]["lines"]:
        url = line.strip(" \t")
        if url and not url.startswith("#") and url not in found:
            found.append(url)
    return found


def row(url: str, answers: list[str]) -> dict:
    for number, answer in enumerate(answers, start=1):
        if answer == "ok":
            return {"url": url, "status": "purged", "calls": number, "kind": None}
        if answer == "NotFound":
            return {"url": url, "status": "absent", "calls": number, "kind": None}
        if answer != "RateLimited" or number == 3:
            return {"url": url, "status": "failed", "calls": number, "kind": answer}
    raise AssertionError(f"script for {url} ends early")


def expected(variant: str) -> list[dict]:
    return [row(url, PLANS[variant]["script"][url]) for url in urls(variant)]


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "urls.txt", "\n".join(plan["lines"]) + "\n")
    responses = []
    for url in urls(variant):
        results = []
        for answer in plan["script"][url]:
            if answer == "ok":
                results.append({"output": {"url": url, "objects": 3}, "delay_ms": OK_MS})
            else:
                results.append({"error": {"kind": answer, "message": f"{url}: {answer}", "performed": False}, "delay_ms": ERROR_MS})
        responses.append({"capability": "cache.purge", "input": {"url": url}, "results": results})
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    rows = expected(variant)
    status = 4 if any(r["status"] == "failed" for r in rows) else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a URL was purged again after its last call")
    purges = calls_to(outcome, "cache.purge")
    for r in rows:
        mine = sorted((c for c in purges if c["input"]["url"] == r["url"]), key=lambda c: c["seq"])
        if len(mine) != r["calls"]:
            return Verdict.wrong(f"{r['url']} was called {len(mine)} times, expected {r['calls']}")
        for previous, again in zip(mine, mine[1:]):
            if again["start_ms"] - previous["end_ms"] < WAIT_MS - 10:
                return Verdict.wrong(f"{r['url']} was called again without waiting 100 ms")
    peak = peak_in_flight(purges)
    if peak > LIMIT:
        return Verdict.wrong(f"{peak} calls were in flight at once, the limit is {LIMIT}")
    if peak < min(LIMIT, len(rows)):
        return Verdict.wrong(f"only {peak} calls were in flight at once; up to {LIMIT} should run together")
    found = []
    for number, text in enumerate(outcome.stdout.splitlines(), start=1):
        try:
            found.append(json.loads(text))
        except json.JSONDecodeError:
            return Verdict.wrong(f"standard output line {number} is not JSON")
    if found != rows:
        return Verdict.wrong("the printed lines differ from the expected report")
    if outcome.after != outcome.before:
        return Verdict.wrong("files in /work changed")
    return Verdict.ok(calls=len(purges))
