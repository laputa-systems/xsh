from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write

LOCAL = "desired.rules"
CHAIN = {"chain": "ingress"}

# Each case supplies the arguments, file contents, initial rules, and optional
# failed write (operation, source, action, kind, performed).
CASES = {
    "public": (
        [LOCAL],
        "vpn deny 40\r\nops allow 110\r\noffice deny 20\r\nany allow 130\r\n"
        "vpn allow 50\r\noffice allow 80\r\naa deny 34\r\na-b deny 35\r\nstaff allow 45",
        [
            ("any", "allow", 100), ("office", "deny", 60), ("vpn", "deny", 5),
            ("Guest", "allow", 15), ("old", "deny", 25), ("ops", "allow", 110),
            ("office", "allow", 11), ("vpn", "allow", 75),
        ],
        None,
    ),
    "unchanged": (
        ["/work/" + LOCAL], "any deny 90\nvpn allow 40\n",
        [("vpn", "allow", 40), ("any", "deny", 90)], None,
    ),
    "create-fail": (
        [LOCAL], "staff deny 10\nlab deny 12\nany allow 90\n",
        [("staff", "deny", 30), ("guest", "allow", 25)],
        ("create", "lab", "deny", "PermissionDenied", False),
    ),
    "update-fail": (
        [LOCAL], "staff deny 10\nlab deny 12\nany allow 90\n",
        [("staff", "deny", 30), ("guest", "allow", 25)],
        ("update", "staff", "deny", "Timeout", True),
    ),
    "empty-delete-fail": (
        [LOCAL], "",
        [("any", "deny", 200), ("vpn", "allow", 40), ("staff", "deny", 50)],
        ("delete", "any", "deny", "Conflict", False),
    ),
    "malformed": (
        [LOCAL], "staff deny 10\nany allow\n", [("any", "deny", 100)], None,
    ),
    "duplicate": (
        [LOCAL], "staff deny 10\nstaff allow 20\nstaff deny 30\n",
        [("any", "deny", 100)], None,
    ),
    "usage-missing": (
        [], "any deny 100\n", [("any", "allow", 100)], None,
    ),
}


def read_desired(text: str) -> dict:
    desired = {}
    for line in text.splitlines():
        fields = line.split(" ")
        if len(fields) != 3:
            raise ValueError("truncated rule")
        source, action, priority = fields
        key = (source, action)
        if key in desired:
            raise ValueError("duplicate rule")
        desired[key] = int(priority)
    return desired


def transitions(initial: list, target: dict) -> list:
    old = {(source, action): priority for source, action, priority in initial}
    missing = 10000  # A rule that is absent ranks after every present rule.
    changes = []
    for source, action in old.keys() | target.keys():
        key = (source, action)
        before, after = old.get(key, missing), target.get(key, missing)
        if before == after:
            continue
        op = "create" if before == missing else "delete" if after == missing else "update"
        restrictive = (after < before) == (action == "deny")
        fields = {"source": source, "action": action}
        output = fields if op == "delete" else {**fields, "priority": after}
        order = (not restrictive, source.encode(), action.encode())
        changes.append((order, {"op": op, **fields}, {**CHAIN, **output}, output))
    return [(row, given, output) for _, row, given, output in sorted(changes, key=lambda c: c[0])]


def failure_for(row: dict, fault: tuple | None) -> dict | None:
    if fault is None or (row["op"], row["source"], row["action"]) != fault[:3]:
        return None
    kind, performed = fault[3:]
    return {"kind": kind, "message": f"firewall write failed: {kind}", "performed": performed}


def setup(variant: str, work: Path) -> Setup:
    argv, text, initial, fault = CASES[variant]
    write(work, LOCAL, text)
    if not argv:
        return Setup(argv=[], responses=[])
    try:
        target = read_desired(text)
    except ValueError:
        return Setup(argv=list(argv), responses=[])
    listed = [
        {"source": source, "action": action, "priority": priority}
        for source, action, priority in sorted(
            initial, key=lambda r: (r[2], r[0].encode(), r[1].encode())
        )
    ]
    responses = [{
        "capability": "rules.list", "input": CHAIN,
        "results": [{"output": listed, "delay_ms": 250}],
    }]
    for row, given, output in transitions(initial, target):
        error = failure_for(row, fault)
        result = {"output": output} if error is None else {"error": error}
        responses.append({
            "capability": "rules." + row["op"], "input": given,
            "results": [{**result, "delay_ms": 250}],
        })
    return Setup(argv=list(argv), responses=responses)


def expected(variant: str) -> tuple:
    argv, text, initial, fault = CASES[variant]
    if not argv:
        return 2, [], None
    try:
        target = read_desired(text)
    except ValueError:
        return 4, [], None
    calls = [("rules.list", CHAIN, "ok")]
    completed = []
    for row, given, _ in transitions(initial, target):
        capability = "rules." + row["op"]
        error = failure_for(row, fault)
        if error is not None:
            kind = error["kind"]
            calls.append((capability, given, kind))
            return 5, calls, {"completed": completed, "failure": {**row, "kind": kind}}
        calls.append((capability, given, "ok"))
        completed.append(row)
    return 0, calls, {"completed": completed, "failure": None}


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, wanted_calls, report = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.before != outcome.after:
        return Verdict.wrong("the program changed files")
    made = [
        (call.get("capability"), call.get("input"), call.get("outcome"))
        for call in sorted(outcome.calls, key=lambda c: c["seq"])
    ]
    if made != wanted_calls:
        at = next(
            (i for i, (a, b) in enumerate(zip(made, wanted_calls)) if a != b),
            min(len(made), len(wanted_calls)),
        )
        got = made[at] if at < len(made) else "no call"
        want = wanted_calls[at] if at < len(wanted_calls) else "no call"
        return Verdict.wrong(f"call {at + 1}: got {got}, expected {want}")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("printed to standard output on invalid arguments or input")
        if outcome.stderr == "":
            return Verdict.wrong("missing diagnostic on standard error")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("unexpected standard error output")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("JSON report does not match the completed writes and failure")
    return Verdict.ok(writes=len(report["completed"]))
