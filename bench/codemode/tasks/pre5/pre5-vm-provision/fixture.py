from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write


CASES = {
    "public": (["vm-z", "worker", " api ", "vm-a", "Worker"], {}),
    "network-and-disk-failures": (
        ["web", "mail", "db", "cache", "edge", "api"],
        {
            ("cache", "network"): "PermissionDenied",
            ("edge", "network"): "Unavailable",
            ("db", "disk"): "Unavailable",
            ("mail", "disk"): "Conflict",
        },
    ),
    "machine-failures": (
        ["worker", "front", "web"],
        {("front", "machine"): "Conflict", ("worker", "machine"): "Failed"},
    ),
    "empty": ([], {}),
    "leading-empty-label": (["", "api", "web"], {}),
    "interior-empty-label": (["api", "", "web"], {}),
    "trailing-empty-label": (["api", "web", ""], {}),
    "duplicate-label": (["web", "api", "web"], {}),
}

# Network, disk, and machine ids assigned by the service.
RESOURCE_IDS = {
    "vm-z": ("nq-851", "bulk-407", "compute/95"),
    "worker": ("segment/08", "v181", "guest-670"),
    " api ": ("segment/92", "v632", "instance/207"),
    "vm-a": ("nq-194", "block/51", "guest-314"),
    "Worker": ("nq-711", "bulk-796", "instance/16"),
    "api": ("network/107", "v909", "guest-804"),
    "cache": ("segment/11", "block/37", "compute/62"),
    "db": ("nq-230", "bulk-812", "instance/753"),
    "edge": ("segment/29", "v480", "guest-502"),
    "mail": ("network/418", "block/76", "instance/187"),
    "web": ("nq-906", "v287", "guest-223"),
    "front": ("segment/85", "bulk-147", "compute/40"),
}


def labels(argv: list[str]) -> list[str] | None:
    if "" in argv or len(argv) != len(set(argv)):
        return None
    return sorted(argv, key=lambda host: host.encode("utf-8"))


def operations(host: str):
    network, disk, machine = RESOURCE_IDS[host]
    return [
        ("network", "networks.create", {"host": host}, network),
        ("disk", "disks.create", {"host": host}, disk),
        ("machine", "machines.create", {"host": host, "network": network, "disk": disk}, machine),
    ]


def setup(variant: str, work: Path) -> Setup:
    argv, failures = CASES[variant]
    write(work, "existing.txt", "Leave this file unchanged.\n")
    responses = []

    def add(capability: str, given: dict, result: dict) -> None:
        responses.append({
            "capability": capability,
            "input": given,
            "results": [{**result, "delay_ms": 250}],
        })

    for host in labels(argv) or []:
        for stage, capability, given, identifier in operations(host):
            kind = failures.get((host, stage))
            if kind is not None:
                add(capability, given, {
                    "error": {
                        "kind": kind,
                        "message": f"could not allocate {stage} for {host}",
                        "performed": False,
                    },
                })
                break
            add(capability, given, {"output": {"id": identifier}})
            if stage != "machine":
                add("resources.remove", {"kind": stage, "id": identifier},
                    {"output": {"id": identifier}})

    return Setup(argv=list(argv), responses=responses)


def expected(hosts: list[str], failures: dict):
    calls = []
    results = []
    for host in hosts:
        steps = operations(host)
        for index, (stage, capability, given, identifier) in enumerate(steps):
            kind = failures.get((host, stage))
            if kind is None:
                calls.append((capability, given, "ok", True))
                continue
            calls.append((capability, given, kind, False))
            for prior_stage, _, _, prior_id in reversed(steps[:index]):
                calls.append(("resources.remove", {"kind": prior_stage, "id": prior_id}, "ok", True))
            results.append({"host": host, "stage": stage, "kind": kind})
            break
        else:
            results.append({"host": host, "machine": steps[-1][3]})
    return calls, {"results": results}, 5 if any("stage" in row for row in results) else 0


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.timed_out:
        return Verdict.wrong("the program timed out")
    if outcome.after != outcome.before:
        return Verdict.wrong("the final file tree differs from its initial snapshot")

    argv, failures = CASES[variant]
    hosts = labels(argv)
    if hosts is None:
        if outcome.calls:
            return Verdict.wrong("a usage error made a service call")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2 for a usage error")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error wrote to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("a usage error left standard error empty")
        return Verdict.ok()

    calls, report, status = expected(hosts, failures)
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    made = [
        (c.get("capability"), c.get("input"), c.get("outcome"), c.get("performed"))
        for c in sorted(outcome.calls, key=lambda c: c["seq"])
    ]
    if made != calls:
        at = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b),
                  min(len(made), len(calls)))
        got = made[at] if at < len(made) else "missing"
        want = calls[at] if at < len(calls) else "no call"
        return Verdict.wrong(f"call {at + 1}: got {got}, expected {want}")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stderr != "":
        return Verdict.wrong("valid input produced standard error output")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("the results do not match the expected entries in host order")
    return Verdict.ok(hosts=len(hosts), calls=len(calls))
