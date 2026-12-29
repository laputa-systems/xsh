from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json

PLANS = {
    "public": {
        "image": "web",
        "tag": "latest",
        "from": "testing",
        "to": "stable",
        "arches": ["amd64"],
        "source": [("amd64", "sha256:aaa")],
        "target": [],
        "source_tag": "sha256:idx-public",
        "target_tag": "sha256:old",
    },
    "multi-arch": {
        "image": "api",
        "tag": "edge",
        "from": "testing",
        "to": "stable",
        "arches": ["riscv64", "amd64", "arm64"],
        "source": [
            ("riscv64", "sha256:r"),
            ("arm64", "sha256:b"),
            ("amd64", "sha256:a"),
        ],
        "target": [],
        "source_tag": "sha256:idx-multi",
        "target_tag": None,
    },
    "already": {
        "image": "worker",
        "tag": "v2",
        "from": "testing",
        "to": "stable",
        "arches": ["amd64", "arm64"],
        "source": [
            ("amd64", "sha256:a"),
            ("arm64", "sha256:b"),
            ("s390x", "sha256:s390-new"),
        ],
        "target": [
            ("amd64", "sha256:a"),
            ("arm64", "sha256:oldarm"),
            ("s390x", "sha256:s390-old"),
        ],
        "source_tag": "sha256:idx-worker",
        "target_tag": "sha256:oldtag",
    },
    "same-tag": {
        "image": "worker",
        "tag": "v3",
        "from": "testing",
        "to": "stable",
        "arches": ["amd64"],
        "source": [("amd64", "sha256:a")],
        "target": [("amd64", "sha256:a")],
        "source_tag": "sha256:idx-same",
        "target_tag": "sha256:idx-same",
    },
    "missing-arch": {
        "image": "db",
        "tag": "latest",
        "from": "testing",
        "to": "stable",
        "arches": ["s390x", "amd64", "ppc64le", "arm64"],
        "source": [("amd64", "sha256:a"), ("arm64", "sha256:b")],
        "target": [("amd64", "sha256:old")],
        "source_tag": "sha256:idx-db",
        "target_tag": "sha256:old",
    },
}


def byte_order(text: str) -> bytes:
    return text.encode()


def walk(variant: str) -> tuple[list[tuple[str, dict]], dict, int]:
    plan = PLANS[variant]
    image, tag, source_channel, target_channel = plan["image"], plan["tag"], plan["from"], plan["to"]
    calls: list[tuple[str, dict]] = [
        ("images.arches", {"image": image}),
        ("images.manifests", {"image": image, "channel": source_channel}),
    ]
    source = {arch: digest for arch, digest in plan["source"]}
    missing = sorted((arch for arch in plan["arches"] if arch not in source), key=byte_order)
    if missing:
        return calls, {"status": "blocked", "copied": [], "missing": missing, "tag": None}, 4

    calls.append(("images.tag_get", {"image": image, "channel": source_channel, "tag": tag}))
    wanted = plan["source_tag"]
    calls.append(("images.manifests", {"image": image, "channel": target_channel}))
    target = {arch: digest for arch, digest in plan["target"]}
    copied: list[dict] = []
    for arch in sorted(plan["arches"], key=byte_order):
        digest = source[arch]
        if target.get(arch) != digest:
            calls.append(("images.copy", {
                "image": image, "from": source_channel, "to": target_channel, "digest": digest,
            }))
            copied.append({"arch": arch, "digest": digest})
    calls.append(("images.tag_get", {"image": image, "channel": target_channel, "tag": tag}))
    if plan["target_tag"] == wanted:
        status = "unchanged"
    else:
        calls.append(("images.tag_set", {
            "image": image, "channel": target_channel, "tag": tag, "digest": wanted,
        }))
        status = "promoted"
    report = {"status": status, "copied": copied, "missing": [], "tag": wanted}
    return calls, report, 0


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    calls, _, _ = walk(variant)
    source_records = [{"digest": digest, "arch": arch} for arch, digest in plan["source"]]
    target_records = [{"digest": digest, "arch": arch} for arch, digest in plan["target"]]
    responses = [{
        "capability": "images.arches",
        "input": calls[0][1],
        "results": [{"output": list(plan["arches"])}],
    }]
    for capability, given in calls[1:]:
        if capability == "images.manifests":
            records = source_records if given["channel"] == plan["from"] else target_records
            responses.append({"capability": capability, "input": given, "results": [{"output": records}]})
        elif capability == "images.tag_get":
            digest = plan["source_tag"] if given["channel"] == plan["from"] else plan["target_tag"]
            responses.append({"capability": capability, "input": given, "results": [{"output": {"digest": digest}}]})
        elif capability == "images.copy":
            arch = next(arch for arch, digest in plan["source"] if digest == given["digest"])
            responses.append({
                "capability": capability, "input": given,
                "results": [{"output": {"digest": given["digest"], "arch": arch}}],
            })
        else:
            responses.append({
                "capability": capability, "input": given,
                "results": [{"output": {"digest": given["digest"]}}],
            })
    return Setup(argv=[plan["image"], plan["tag"], plan["from"], plan["to"]], responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed")
    if outcome.stderr != "":
        return Verdict.wrong("standard error was not empty")
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a write was made twice")
    if peak_in_flight(outcome.calls) > 1:
        return Verdict.wrong("calls overlapped; they are made one at a time")
    calls, report, status = walk(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    found = [(c["capability"], c["input"]) for c in sorted(outcome.calls, key=lambda c: c["seq"])]
    if found != calls:
        at = next((i for i, (a, b) in enumerate(zip(found, calls)) if a != b), min(len(found), len(calls)))
        return Verdict.wrong(
            f"call {at + 1} was {found[at] if at < len(found) else 'missing'}, "
            f"expected {calls[at] if at < len(calls) else 'none'}"
        )
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("the printed object differs from the expected result")
    return Verdict.ok(calls=len(found), copies=len(calls_to(outcome, "images.copy")))
