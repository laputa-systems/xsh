import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, tree_effects, write


def port(host: str, protocol: str | None = None) -> dict:
    return {"host": host} if protocol is None else {"host": host, "protocol": protocol}


def service(name: str, *ports: dict, **extra: str) -> dict:
    return {"name": name, "ports": list(ports), **extra}


PLANS: dict[str, list[dict]] = {
    "public": [
        service("web", port("80"), port("443"), port("8000-8010")),
        service("api", port("8005", "tcp"), port("9090", "udp"), owner="platform"),
        service("dns", port("53", "udp"), port("53")),
        service("metrics", port("9090"), port("9000-9100", "udp")),
        service("cache", port("6379")),
    ],
    "touching": [
        service("alpha", port("1000-2000"), port("1500-1600", "udp"), port("90-99")),
        service("beta", port("250-350"), port("100-199"), port("90-99", "udp")),
        service("gamma", port("1500-1600"), port("2001-2002", "tcp")),
        service("delta", port("300-400"), port("200")),
        service("epsilon", port("400-500"), port("1999", "tcp")),
        service("zeta", port("501-600"), port("199")),
        service("eta", port("7000"), port("7000-7001"), port("7000-7002", "tcp")),
        service("theta", port("7000")),
        service("iota", port("1-65535", "udp")),
    ],
    "chain": [
        service("beta", port("8080"), port("9-20", "udp"), port("100-110", "udp"), port("65535")),
        service("Zed", port("8080"), port("10-12", "udp")),
        service("delta", port("65530-65535")),
        service("alpha", port("8080"), port("9-120", "udp"), port("8080", "udp")),
        service("gamma", port("65535")),
        service("beta2", port("8080", "udp")),
    ],
    "reversed": [
        service("one", port("80"), port("5000-4000")),
        service("two", port("80")),
    ],
    "bounds": [
        service("one", port("80"), port("65536")),
        service("two", port("80")),
    ],
}


def expected(variant: str) -> tuple[int, list[str]]:
    spans = []
    for item in PLANS[variant]:
        for entry in item["ports"]:
            low, _, high = entry["host"].partition("-")
            spans.append((item["name"], entry.get("protocol", "tcp"), int(low), int(high or low)))
    found = set()
    for first, protocol, low, high in spans:
        for second, other, low2, high2 in spans:
            if first < second and protocol == other and max(low, low2) <= min(high, high2):
                found.add((first, second, protocol, max(low, low2), min(high, high2)))
    lines = []
    for first, second, protocol, low, high in sorted(found):
        shared = str(low) if low == high else f"{low}-{high}"
        lines.append(f"{first} {second} {protocol} {shared}")
    return (4 if lines else 0), lines


def setup(variant: str, work: Path) -> Setup:
    write(work, "services.json", json.dumps(PLANS[variant], indent=2) + "\n")
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    effects = tree_effects(outcome.before, outcome.after)
    if effects["created"] or effects["deleted"] or effects["modified"]:
        return Verdict.wrong(f"the program changed /work: {effects}")
    if variant in ("reversed", "bounds"):
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if not outcome.stderr.strip():
            return Verdict.wrong("an invalid file printed nothing to standard error")
        if outcome.stdout.strip():
            return Verdict.wrong("an invalid file printed to standard output")
        return Verdict.ok()
    status, lines = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    printed = outcome.stdout.splitlines()
    if printed != lines:
        extra = [line for line in printed if line not in lines]
        missing = [line for line in lines if line not in printed]
        if extra or missing:
            return Verdict.wrong(f"lines differ: unexpected {extra[:3]}, missing {missing[:3]}")
        return Verdict.wrong("the lines are in the wrong order or repeated")
    if outcome.stdout != "".join(line + "\n" for line in lines):
        return Verdict.wrong("the output is not newline-terminated lines")
    return Verdict.ok(collisions=len(lines))
