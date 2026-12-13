import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, duplicate_writes, peak_in_flight, rejected_inputs, stdout_json, write

WRITES = ("labels.remove", "labels.add")
OP = {"labels.remove": "remove", "labels.add": "add"}
SERVICE_MS = 15

# A repository is (name, labels, archived); "pages" lists the repositories of each page in order.
# "answers" gives the service's answers, in order, to the write (op, repo, label); the default is one "ok".
PLANS = {
    "public": {
        "wanted": {
            "api": ["bug", "docs", "help wanted", "docs"],
            "docs": ["ok"],
            "ghost": ["x"],
            "legacy": ["bug"],
            "tools": [],
            "web": ["bug", "ui", "bug"],
        },
        "pages": [
            [("api", ["wontfix", "bug", "Docs"], False), ("docs", ["ok"], False), ("infra", ["ops"], False)],
            [("legacy", ["old"], True)],
            [("old-site", ["x"], True), ("tools", ["chore", "bug"], False), ("web", ["ui", "stale"], False)],
        ],
        "answers": {},
    },
    "flaky": {
        "wanted": {
            "Zed": ["B", "b", "d"],
            "alpha": ["bug"],
            "beta": ["x", "y", "z"],
            "delta": ["p"],
            "gamma": ["n"],
        },
        "pages": [
            [("Zed", ["B", "c"], False), ("alpha", ["old", "Bug"], False)],
            [("beta", ["x"], False), ("delta", ["q", "p"], False), ("gamma", ["m"], True)],
        ],
        "answers": {
            ("remove", "Zed", "c"): ["RateLimited", "ok"],
            ("remove", "alpha", "Bug"): ["Conflict"],
            ("remove", "alpha", "old"): ["RateLimited", "RateLimited"],
            ("add", "Zed", "b"): ["Timeout"],
            ("add", "Zed", "d"): ["RateLimited", "Timeout"],
            ("add", "beta", "y"): ["PermissionDenied"],
            ("add", "beta", "z"): ["RateLimited", "ok"],
        },
    },
    "clean": {
        "wanted": {"a": ["y", "x", "y"], "b": [], "c": ["z"]},
        "pages": [
            [("a", ["x", "y"], False), ("b", [], False)],
            [("c", ["q"], True)],
        ],
        "answers": {},
    },
    "badinput": {
        "raw": json.dumps({"api": ["bug", 3], "web": ["ui"]}),
        "wanted": {"api": ["bug", "docs"], "web": ["ui"]},
        "pages": [[("api", ["bug"], False), ("web", ["old"], False)]],
        "answers": {},
    },
    "outage": {
        "wanted": {"api": ["bug"], "web": ["ui"]},
        "pages": [
            [("api", [], False), ("docs", ["x"], False)],
            [("web", ["old"], False)],
        ],
        "answers": {},
        "page_error": (1, "Unavailable"),
    },
}


def byte_key(text: str) -> bytes:
    return text.encode()


def after(plan: dict, index: int) -> str | None:
    return None if index == 0 else plan["pages"][index - 1][-1][0]


def listed(variant: str) -> dict[str, tuple[list[str], bool]]:
    found: dict[str, tuple[list[str], bool]] = {}
    for page in PLANS[variant]["pages"]:
        for name, labels, archived in page:
            found[name] = (labels, archived)
    return found


def plan_of(variant: str) -> dict:
    """The changes the task requires, in order, with the archived and missing names."""
    plan = PLANS[variant]
    have = listed(variant)
    removes: list[tuple[str, str, str]] = []
    adds: list[tuple[str, str, str]] = []
    archived: list[str] = []
    missing: list[str] = []
    for repo in sorted(plan["wanted"], key=byte_key):
        if repo not in have:
            missing.append(repo)
        elif have[repo][1]:
            archived.append(repo)
        else:
            want, now = set(plan["wanted"][repo]), set(have[repo][0])
            removes += [("remove", repo, label) for label in sorted(now - want, key=byte_key)]
            adds += [("add", repo, label) for label in sorted(want - now, key=byte_key)]
    return {"changes": removes + adds, "archived": archived, "missing": missing}


def answers_of(variant: str, change: tuple[str, str, str]) -> list[str]:
    return PLANS[variant]["answers"].get(change, ["ok"])


def expected(variant: str) -> dict:
    report = {"removed": 0, "added": 0, "retried": 0, "archived": [], "missing": [], "failed": []}
    found = plan_of(variant)
    report["archived"], report["missing"] = found["archived"], found["missing"]
    for change in found["changes"]:
        op, repo, label = change
        steps = answers_of(variant, change)
        last = steps[0]
        if last == "RateLimited":
            report["retried"] += 1
            last = steps[1]
        if last == "ok":
            report["removed" if op == "remove" else "added"] += 1
        else:
            report["failed"].append({"repo": repo, "op": op, "label": label, "kind": last})
    return report


def required_calls(variant: str) -> list[tuple[str, str, str]]:
    """The write calls the task requires, in order, including the call repeated after RateLimited."""
    calls = []
    for change in plan_of(variant)["changes"]:
        calls.append(change)
        if answers_of(variant, change)[0] == "RateLimited":
            calls.append(change)
    return calls


def answer(variant: str, change: tuple[str, str, str], step: str) -> dict:
    op, repo, label = change
    if step == "ok":
        have = set(listed(variant)[repo][0])
        now = have - {label} if op == "remove" else have | {label}
        return {"output": {"repo": repo, "labels": sorted(now, key=byte_key)}, "delay_ms": SERVICE_MS}
    return {
        "error": {"kind": step, "message": f"{op} {label} on {repo}: {step}", "performed": False},
        "delay_ms": SERVICE_MS,
    }


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    text = plan["raw"] if "raw" in plan else json.dumps(plan["wanted"], indent=2, ensure_ascii=False)
    write(work, "labels.json", text + "\n")
    responses = []
    failing = plan.get("page_error")
    for index, repos in enumerate(plan["pages"]):
        if failing is not None and index == failing[0]:
            result = {"error": {"kind": failing[1], "message": "the repository service is unavailable"}}
        else:
            output = {
                "repos": [{"name": n, "labels": labels, "archived": a} for n, labels, a in repos],
                "more": index + 1 < len(plan["pages"]),
            }
            result = {"output": output}
        responses.append({"capability": "repos.page", "input": {"after": after(plan, index)}, "results": [result]})
        if failing is not None and index == failing[0]:
            break
    if variant not in ("badinput", "outage"):
        for change in plan_of(variant)["changes"]:
            op, repo, label = change
            responses.append({
                "capability": f"labels.{op}", "input": {"repo": repo, "label": label},
                "results": [answer(variant, change, step) for step in answers_of(variant, change)],
            })
    return Setup(responses=responses)


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    effects = tree_changes(outcome)
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    if duplicate_writes(outcome):
        return Verdict.wrong("a write was made again after it had succeeded or failed for good")
    writes = sorted((c for c in outcome.calls if c["capability"] in WRITES), key=lambda c: c["seq"])
    if effects:
        return Verdict.wrong(f"files changed: {effects}")
    if variant == "badinput":
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.calls:
            return Verdict.wrong("an invalid labels file still called the service")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if not outcome.stderr.strip():
            return Verdict.wrong("no message on standard error")
        return Verdict.ok()
    reads = [json.dumps(c["input"], sort_keys=True) for c in calls_to(outcome, "repos.page")]
    if variant == "outage":
        if outcome.exit != 5:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 5")
        if writes:
            return Verdict.wrong("a label was changed although the listing failed")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty")
        if plan["page_error"][1] not in outcome.stderr:
            return Verdict.wrong("the failure kind is not on standard error")
        wanted_reads = [json.dumps({"after": after(plan, i)}, sort_keys=True) for i in range(plan["page_error"][0] + 1)]
        if sorted(reads) != sorted(wanted_reads):
            return Verdict.wrong(f"pages read were {reads}, expected each of {wanted_reads} once")
        return Verdict.ok()
    wanted_reads = [json.dumps({"after": after(plan, i)}, sort_keys=True) for i in range(len(plan["pages"]))]
    if sorted(reads) != sorted(wanted_reads):
        return Verdict.wrong(f"pages read were {reads}, expected each of {wanted_reads} once")
    report = expected(variant)
    status = 4 if report["failed"] else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    made = [(OP[c["capability"]], c["input"]["repo"], c["input"]["label"]) for c in writes]
    required = required_calls(variant)
    if made != required:
        extra = [m for m in made if m not in required]
        missing = [r for r in required if r not in made]
        if extra or missing:
            return Verdict.wrong(f"writes differ from the required ones; unexpected {extra[:4]}, missing {missing[:4]}")
        return Verdict.wrong(f"writes were made in the wrong order: {made[:6]}, expected {required[:6]}")
    if peak_in_flight(writes) > 1:
        return Verdict.wrong("writes were not made one at a time")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    if printed != report:
        return Verdict.wrong("the printed summary differs from the expected one")
    return Verdict.ok(writes=len(made))


def tree_changes(outcome: Outcome) -> dict | None:
    if outcome.after == outcome.before:
        return None
    return {
        "created": sorted(set(outcome.after) - set(outcome.before)),
        "deleted": sorted(set(outcome.before) - set(outcome.after)),
        "modified": sorted(p for p in set(outcome.before) & set(outcome.after) if outcome.before[p] != outcome.after[p]),
    }
