import json
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

PLANS = {
    "public": {
        "tests": "test_alpha\ntest_beta\ntest_gamma\ntest_delta\n",
        "runs": [
            '{"test": "test_alpha", "status": "pass"}\n{"test": "test_beta", "status": "fail"}\n'
            '{"test": "test_gamma", "status": "pass"}\n',
            '{"test": "test_beta", "status": "fail"}\n{"test": "test_delta", "status": "pass"}\n',
        ],
        "argv": None,
    },
    "retries": {
        "tests": "  test_a \t\n\n\ttest_b\t\n   \ntest_c\n",
        "runs": [
            '{"test": "test_a", "status": "fail", "duration_ms": 12}\n{"test": "test_b", "status": "pass"}\n'
            '{"test": "test_c", "status": "fail"}\n',
            '{"test": "test_a", "status": "pass"}\n\n   \n'
            '{"test": "test_b", "status": "fail"}\n{"test": "test_c", "status": "pass"}\n',
        ],
        "argv": None,
    },
    "missing": {
        "tests": "test_present\ntest_lost\ntest_other\n",
        "runs": [
            '{"test": "test_present", "status": "pass"}\n{"test": "test_other", "status": "pass"}\n',
        ],
        "argv": None,
    },
    "malformed": {
        "tests": "test_valid\ntest_other\n",
        "runs": [
            '{"test": "test_valid", "status": "pass"}\n{"test": "test_other", "status": "maybe"}\n',
        ],
        "argv": None,
    },
    "usage": {
        "tests": "test_one\n",
        "runs": [],
        "argv": [],
    },
    "unreadable": {
        "tests": "test_alpha\n",
        "runs": [],
        "argv": ["/work/missing.jsonl"],
    },
    "no-tests": {
        "tests": " \t\n\n",
        "runs": [""],
        "argv": None,
    },
    "malformed-json": {
        "tests": "test_valid\n",
        "runs": ['{"test": "test_valid", "status": "pass"}\nnot json\n'],
        "argv": None,
    },
    "malformed-field": {
        "tests": "test_valid\n",
        "runs": ['{"test": 123, "status": "pass"}\n'],
        "argv": None,
    },
}


def expected(variant: str) -> tuple[int, str]:
    plan = PLANS[variant]
    names: list[str] = []
    for raw in plan["tests"].split("\n"):
        name = raw.strip(" \t")
        if name != "":
            names.append(name)
    histories: dict[str, list[str]] = {}
    for text in plan["runs"]:
        for raw in text.split("\n"):
            line = raw.strip(" \t")
            if line == "":
                continue
            row = json.loads(line)
            histories.setdefault(row["test"], []).append(row["status"])
    lines = []
    sick = False
    for name in sorted(names, key=lambda value: value.encode()):
        history = histories.get(name, [])
        if not history:
            verdict = "missing"
        elif all(status == "pass" for status in history):
            verdict = "passed"
        elif all(status == "fail" for status in history):
            verdict = "failed"
        else:
            verdict = "flaky"
        lines.append(f"{name} {verdict}")
        if verdict in ("failed", "missing"):
            sick = True
    out = "".join(line + "\n" for line in lines)
    return (4 if sick else 0), out


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "tests.txt", plan["tests"])
    for index, text in enumerate(plan["runs"]):
        write(work, f"run{index + 1}.jsonl", text)
    argv = plan["argv"]
    if argv is None:
        argv = [f"/work/run{index + 1}.jsonl" for index in range(len(plan["runs"]))]
    return Setup(argv=list(argv))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("the file system changed")
    if variant in ("usage", "malformed", "unreadable", "malformed-json", "malformed-field"):
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("an input error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("an input error printed no message")
        return Verdict.ok()
    status, out = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stderr != "":
        return Verdict.wrong("something was printed to standard error")
    if outcome.stdout != out:
        return Verdict.wrong(f"printed {outcome.stdout[:160]!r}, expected {out[:160]!r}")
    return Verdict.ok(lines=len(out.splitlines()))
