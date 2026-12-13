from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, rejected_inputs

# A lease is (id, expires_at, version, script). The script holds the answers the service gives, in the order
# the rules reach them: the first renewal ("ok" or a failure kind), then the re-read (a row (expires_at,
# version) or a failure kind), then the second renewal.
PLANS = {
    "public": {
        "pool": "db-pool", "now": 10000, "window": 600,
        "leases": [
            ("a1", 10100, 3, ["ok"]),
            ("L10", 10600, 1, ["ok"]),
            ("L2", 10601, 1, []),
            ("b7", 9999, 1, []),
            ("L9", 10000, 4, ["ok"]),
            ("c3", 10300, 7, ["Conflict", (15000, 8)]),
            ("c4", 10200, 2, ["Conflict", (10250, 3), "ok"]),
            ("d5", 10400, 5, ["Unavailable"]),
            ("a1", 10100, 3, []),
        ],
    },
    "conflicts": {
        "pool": "cache", "now": 500, "window": 100,
        "leases": [
            ("c-1", 510, 1, ["Conflict", (510, 2), "Conflict"]),
            ("c-2", 520, 4, ["Conflict", "Unavailable"]),
            ("c-3", 530, 1, ["Conflict", (700, 2)]),
            ("c-4", 599, 9, ["ok"]),
            ("c-5", 600, 2, ["PermissionDenied"]),
            ("c-6", 580, 6, ["Conflict", (590, 7), "ok"]),
            ("c-7", 601, 1, []),
        ],
    },
    "calm": {
        "pool": "queue", "now": 0, "window": 1,
        "leases": [("q-1", 0, 1, ["ok"]), ("q-2", 1, 1, ["ok"]), ("q-3", 2, 1, []), ("q-4", 90, 1, [])],
    },
    "usage": {"pool": "db-pool", "now": 100, "window": 0, "leases": [("u-1", 120, 1, [])], "args": ["db-pool", "100", "0"]},
}


def needs(plan: dict, expires_at: int) -> bool:
    return plan["now"] <= expires_at <= plan["now"] + plan["window"]


def distinct(plan: dict) -> list[tuple]:
    seen: dict[str, tuple] = {}
    for lease in plan["leases"]:
        seen.setdefault(lease[0], lease)
    return list(seen.values())


def walk(plan: dict, lease: tuple) -> tuple[list[tuple], str, str | None]:
    """Returns the calls the rules make for one lease, its outcome ("renewed", "failed", "left") and failure kind."""
    lease_id, expires_at, version, script = lease
    if not needs(plan, expires_at):
        return [], "left", None
    calls: list[tuple] = [("leases.renew", version)]
    first = script[0]
    if first == "ok":
        return calls, "renewed", None
    if first != "Conflict":
        return calls, "failed", first
    calls.append(("leases.get", None))
    fresh = script[1]
    if isinstance(fresh, str):
        return calls, "failed", fresh
    if not needs(plan, fresh[0]):
        return calls, "left", None
    calls.append(("leases.renew", fresh[1]))
    second = script[2]
    return (calls, "renewed", None) if second == "ok" else (calls, "failed", second)


def expected(variant: str) -> tuple[list[str], list[tuple[str, str]]]:
    plan = PLANS[variant]
    renewed, failed = [], []
    for lease in distinct(plan):
        _, outcome, kind = walk(plan, lease)
        if outcome == "renewed":
            renewed.append(lease[0])
        elif outcome == "failed":
            failed.append((lease[0], kind))
    return sorted(renewed, key=lambda i: i.encode()), failed


def answer(kind: str, message: str) -> dict:
    return {"error": {"kind": kind, "message": message, "performed": False}}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    pool = plan["pool"]
    rows = [{"id": i, "expires_at": e, "version": v} for i, e, v, _ in plan["leases"]]
    responses = [{"capability": "leases.list", "input": {"pool": pool}, "results": [{"output": rows}]}]
    for lease in distinct(plan):
        lease_id, expires_at, version, script = lease
        calls, _, _ = walk(plan, lease)
        step = 0
        for name, used in calls:
            result = script[step]
            if name == "leases.renew":
                body = (
                    {"output": {"id": lease_id, "expires_at": plan["now"] + 3600, "version": used + 1}}
                    if result == "ok" else answer(result, f"{lease_id}: {result}")
                )
                responses.append({"capability": name, "input": {"pool": pool, "id": lease_id, "version": used}, "results": [body]})
            else:
                body = (
                    answer(result, f"{lease_id}: {result}") if isinstance(result, str)
                    else {"output": {"id": lease_id, "expires_at": result[0], "version": result[1]}}
                )
                responses.append({"capability": name, "input": {"pool": pool, "id": lease_id}, "results": [body]})
            step += 1
    return Setup(argv=plan.get("args", [pool, str(plan["now"]), str(plan["window"])]), responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if "args" in plan:
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.calls:
            return Verdict.wrong("a usage error still called the service")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("a usage error printed to standard output")
        return Verdict.ok()
    renewed, failed = expected(variant)
    status = 4 if failed else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a lease was renewed or read again after its last answer")
    if len(calls_to(outcome, "leases.list")) != 1:
        return Verdict.wrong("the pool was not listed exactly once")
    for lease in distinct(plan):
        calls, _, _ = walk(plan, lease)
        mine = sorted((c for c in outcome.calls if c["capability"] != "leases.list" and c["input"]["id"] == lease[0]),
                      key=lambda c: c["seq"])
        found = [(c["capability"], c["input"].get("version")) for c in mine]
        wanted = [(name, used) for name, used in calls]
        if found != wanted:
            return Verdict.wrong(f"lease {lease[0]}: calls {found}, expected {wanted}")
    if outcome.stdout.splitlines() != renewed:
        return Verdict.wrong(f"printed {outcome.stdout.splitlines()}, expected {renewed}")
    for lease_id, kind in failed:
        if not any(line.strip().startswith(f"{lease_id}: {kind}") for line in outcome.stderr.splitlines()):
            return Verdict.wrong(f"standard error has no line '{lease_id}: {kind}'")
    return Verdict.ok(calls=len(outcome.calls))
