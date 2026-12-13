from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, rejected_inputs, write

TRANSIENT = ("Timeout", "Unavailable", "RateLimited")
HEADER = "host,count,min,max,mean\n"

# variant: (metric, existing metrics.csv or None, pages); a page is (samples, the service's answers in order).
PLANS = {
    "public": ("latency_ms", None, [
        ([("web-1", 120), ("web-2", 95), ("db-1", 40), ("web-1", 130)], ["ok"]),
        ([("db-1", 55), ("web-2", 105), ("web-1", 110), ("db-1", None)], ["Unavailable", "ok"]),
        ([("web-2", 100), ("cache-1", 5), ("cache-1", 9)], ["ok"]),
    ]),
    "rounding": ("load", "stale\n", [
        ([("Zeta", 1), ("alpha", 2), ("Alpha", 1), ("beta-10", 1), ("beta-2", 0), ("nulls-only", None), ("zero", 0)], ["ok"]),
        ([("Zeta", 2), ("alpha", 3), ("Alpha", 1), ("beta-10", 2), ("beta-2", 0), ("nulls-only", None), ("gamma", 7),
          ("big", 1000000000), ("Alpha", 2), ("beta-10", 2), ("beta-2", 1), ("big", 999999999)], ["RateLimited", "Timeout", "ok"]),
    ]),
    "exhausted": ("mem", "stale\n", [
        ([("a", 1)], ["ok"]),
        ([("b", 2)], ["RateLimited", "Timeout", "Unavailable"]),
        ([("c", 3)], ["ok"]),
        ([("d", 4)], ["ok"]),
    ]),
    "denied": ("disk", None, [
        ([("a", 10), ("b", 20)], ["ok"]),
        ([("a", 30)], ["PermissionDenied"]),
        ([("c", 40)], ["ok"]),
    ]),
    "empty": ("idle", "stale\n", [
        ([("a", None), ("b", None)], ["ok"]),
    ]),
}


def simulate(variant: str) -> dict:
    metric, _, pages = PLANS[variant]
    sent: list[int] = []
    totals: dict[str, list[int]] = {}
    for number, (samples, steps) in enumerate(pages, start=1):
        done = False
        for attempt, step in enumerate(steps[:3], start=1):
            sent.append(number)
            if step == "ok":
                done = True
                break
            if step not in TRANSIENT:
                break
        if not done:
            return {"sent": sent, "exit": 4, "csv": None, "stdout": ""}
        for host, value in samples:
            if value is not None:
                totals.setdefault(host, []).append(value)
    lines = []
    for host in sorted(totals, key=lambda h: h.encode()):
        values = totals[host]
        mean = (2 * sum(values) + len(values)) // (2 * len(values))
        lines.append(f"{host},{len(values)},{min(values)},{max(values)},{mean}\n")
    return {"sent": sent, "exit": 0, "csv": HEADER + "".join(lines), "stdout": f"{len(lines)}"}


def setup(variant: str, work: Path) -> Setup:
    metric, existing, pages = PLANS[variant]
    if existing is not None:
        write(work, "metrics.csv", existing)
        (work.parent / "metrics.csv.witness").hardlink_to(work / "metrics.csv")
    responses = []
    for number, (samples, steps) in enumerate(pages, start=1):
        output = {"pages": len(pages), "samples": [{"host": h, "value": v} for h, v in samples]}
        results = [
            {"output": output} if step == "ok"
            else {"error": {"kind": step, "message": f"page {number}: {step}", "performed": False}}
            for step in steps
        ]
        responses.append({"capability": "metrics.page", "input": {"metric": metric, "page": number}, "results": results})
    return Setup(argv=[metric], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    want = simulate(variant)
    existing = PLANS[variant][1]
    if outcome.exit != want["exit"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {want['exit']}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    calls = sorted(calls_to(outcome, "metrics.page"), key=lambda c: c["seq"])
    order = [c["input"]["page"] for c in calls]
    if order != want["sent"]:
        return Verdict.wrong(f"the pages were read as {order}, expected {want['sent']}")
    if want["exit"] == 4:
        if not outcome.stderr.strip():
            return Verdict.wrong("the failure printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("something was printed to standard output")
        if outcome.after != outcome.before:
            return Verdict.wrong("files under /work changed although a page could not be read")
        return Verdict.ok(calls=len(calls))
    extra = sorted(set(outcome.after) - set(outcome.before) - {"metrics.csv"})
    if extra:
        return Verdict.wrong(f"extra files were left in /work: {extra}")
    if not (work / "metrics.csv").is_file() or (work / "metrics.csv").read_bytes() != want["csv"].encode():
        return Verdict.wrong("metrics.csv differs from the expected text")
    if outcome.stdout.strip() != want["stdout"]:
        return Verdict.wrong(f"printed {outcome.stdout.strip()[:40]!r}, expected {want['stdout']!r}")
    witness = work.parent / "metrics.csv.witness"
    if existing is not None and witness.read_text() != existing:
        return Verdict.wrong("metrics.csv was written in place instead of renamed over")
    return Verdict.ok(calls=len(calls))
