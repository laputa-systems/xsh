from pathlib import Path

from fixtures import Outcome, Setup, Verdict, peak_in_flight, stdout_json, write


def record(name: str, route: str) -> str:
    return f"{name}\thttps://hooks.example.test/{route}"


FILES = {
    "public": "\n".join([
        record("zeta", "logistics"),
        record("Zebra", "alerts?team=ops"),
        record("metrics", "aggregate"),
    ]),
    "timeout-recovery": "billing\t/ingress/receipts\n audit \t /ingress/events \r\n",
    "middle-failure": "\n".join([
        record("zeta", "last"),
        record("delta", "changes"),
        record("alpha", "first"),
        record("orders", "dispatch"),
        record("charlie", "updates"),
        "",
    ]),
    "malformed-extra-tab": "\n".join([
        record("alpha", "first"),
        record("broken", "updates") + "\textra",
        record("zeta", "last"),
        "",
    ]),
    "malformed-blank": "\n".join([
        record("alpha", "first"),
        "",
        record("zeta", "last"),
        "",
    ]),
    "empty": "",
    "usage-missing": record("audit", "events") + "\n",
    "usage-extra": record("audit", "events") + "\n",
}


def arguments(variant: str) -> list[str]:
    if variant == "usage-missing":
        return []
    if variant == "usage-extra":
        return ["/work/hooks.tsv", "extra"]
    return ["/work/hooks.tsv"]


def registered(webhook_id: str) -> dict:
    return {"output": {"id": webhook_id}}


def failure(kind: str, performed: bool = False) -> dict:
    return {
        "error": {
            "kind": kind,
            "message": f"Registration service replied with {kind}",
            "performed": performed,
        }
    }


# A script gives the create replies in order, then the lookup reply if one is needed.
SCRIPTS = {
    "timeout-recovery": {
        " audit ": ([failure("Timeout", True)], registered("wh-702")),
        "billing": ([failure("Timeout"), registered("wh-815")], failure("NotFound")),
    },
    "middle-failure": {
        "charlie": ([failure("PermissionDenied")], None),
        "delta": ([failure("Timeout"), failure("Timeout", True)], failure("NotFound")),
        "orders": ([failure("Timeout", True)], failure("Unavailable")),
    },
}


def input_records(text: str) -> tuple[list[dict], bool]:
    lines = text.split("\n")
    if lines[-1] == "":
        lines.pop()
    records = []
    malformed = False
    for line in lines:
        fields = line.split("\t")
        if len(fields) != 2:
            malformed = True
        else:
            records.append({"name": fields[0], "url": fields[1]})
    return records, malformed


def script(variant: str, name: str) -> tuple[list[dict], dict | None]:
    special = SCRIPTS.get(variant, {}).get(name)
    return special if special is not None else ([registered(f"wh-{name}")], None)


def setup(variant: str, work: Path) -> Setup:
    write(work, "hooks.tsv", FILES[variant])
    records, _ = input_records(FILES[variant])
    responses = []
    for hook in records:
        creates, lookup = script(variant, hook["name"])
        responses.append({
            "capability": "webhooks.create",
            "input": hook,
            "results": [{**reply, "delay_ms": 250} for reply in creates],
        })
        if lookup is not None:
            responses.append({
                "capability": "webhooks.lookup",
                "input": {"name": hook["name"]},
                "results": [{**lookup, "delay_ms": 250}],
            })
    return Setup(argv=arguments(variant), responses=responses)


def expected(variant: str) -> tuple[list[tuple[str, dict]], dict | None, int]:
    if len(arguments(variant)) != 1:
        return [], None, 2
    records, malformed = input_records(FILES[variant])
    if malformed:
        return [], None, 4

    calls = []
    results = []
    for hook in sorted(records, key=lambda hook: hook["name"].encode("utf-8")):
        name = hook["name"]
        creates, lookup = script(variant, name)
        create_call = ("webhooks.create", hook)
        calls.append(create_call)
        reply = creates[0]
        stage = "create"
        if reply.get("error", {}).get("kind") == "Timeout":
            calls.append(("webhooks.lookup", {"name": name}))
            assert lookup is not None
            reply, stage = lookup, "lookup"
            if lookup.get("error", {}).get("kind") == "NotFound":
                calls.append(create_call)
                reply, stage = creates[1], "create"
        if "output" in reply:
            results.append({"name": name, "id": reply["output"]["id"], "stage": None, "kind": None})
        else:
            results.append({"name": name, "id": None, "stage": stage, "kind": reply["error"]["kind"]})

    return calls, {"results": results}, 5 if any(row["id"] is None for row in results) else 0


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    calls, report, status = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the program did not finish")
    if outcome.after != outcome.before:
        return Verdict.wrong("the final file tree under /work differs from the initial tree")
    made = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if made != calls:
        at = next((i for i, (a, b) in enumerate(zip(made, calls)) if a != b), min(len(made), len(calls)))
        actual = made[at] if at < len(made) else "missing"
        wanted = calls[at] if at < len(calls) else "no call"
        return Verdict.wrong(f"call {at + 1}: got {actual}, expected {wanted}")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("service calls overlapped")
    if any(c["outcome"] == "abandoned" for c in outcome.calls):
        return Verdict.wrong("the program did not wait for a service result")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if report is None:
        if outcome.stdout != "":
            return Verdict.wrong("an input or usage error wrote to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("missing diagnostic on standard error")
    else:
        if outcome.stderr != "":
            return Verdict.wrong("a valid file produced output on standard error")
        actual, problem = stdout_json(outcome)
        if problem:
            return Verdict.wrong(problem)
        if actual != report:
            return Verdict.wrong("the JSON report has incorrect rows, fields, or order")
    return Verdict.ok()
