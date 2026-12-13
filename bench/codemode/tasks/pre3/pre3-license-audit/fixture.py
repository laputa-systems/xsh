from pathlib import Path

from fixtures import Outcome, Setup, Verdict, calls_to, rejected_inputs, stdout_json, write

LOOKUP_MS = 250

# A license is a text, None for a package that declares none, or an error kind.
PLANS = {
    "public": {
        "allowed": "# approved licenses\nMIT\n  Apache-2.0  \nBSD-3-Clause\n\nISC\n",
        "pages": [["left-pad", "chalk", "zod"], ["chalk", "yargs", "tslib", "semver"], ["glob", "uuid"]],
        "licenses": {
            "left-pad": "WTFPL", "chalk": "MIT", "zod": "MIT", "yargs": "ISC", "tslib": "0BSD", "semver": None,
            "glob": "Unavailable", "uuid": "Apache-2.0",
        },
    },
    "wide": {
        "allowed": "MIT\nApache-2.0\n\t MIT OR Apache-2.0 \nBSD-2-Clause\n#GPL-3.0\n",
        "pages": [
            ["pkg-a", "Zeta", "pkg-b"], ["pkg-c", "pkg-a", "alpha"], [], ["pkg-d", "pkg-e", "Zeta", "pkg-f"],
            ["pkg-g", "pkg-h", "pkg-c", "pkg-i", "pkg-j"],
        ],
        "licenses": {
            "pkg-a": "mit", "Zeta": "MIT OR Apache-2.0", "pkg-b": "Apache 2.0", "pkg-c": "BSD-2-Clause",
            "alpha": "Apache-2.0", "pkg-d": "RateLimited", "pkg-e": "GPL-3.0", "pkg-f": "MIT", "pkg-g": None,
            "pkg-h": "Timeout", "pkg-i": "MIT", "pkg-j": "Apache-2.0 ",
        },
    },
    "clean": {
        "allowed": "MIT\nISC\n",
        "pages": [["one", "two", "three"]],
        "licenses": {"one": "MIT", "two": "ISC", "three": "MIT"},
    },
}


def distinct(variant: str) -> list[str]:
    names: list[str] = []
    for page in PLANS[variant]["pages"]:
        for name in page:
            if name not in names:
                names.append(name)
    return names


def is_failure(value: object) -> bool:
    return isinstance(value, str) and value[:1].isupper() and value.isalpha() and value in (
        "Timeout", "Unavailable", "RateLimited", "NotFound", "PermissionDenied", "Invalid", "Conflict", "Failed"
    )


def allowed(variant: str) -> set[str]:
    found = set()
    for raw in PLANS[variant]["allowed"].splitlines():
        line = raw.strip(" \t")
        if line and not line.startswith("#"):
            found.add(line)
    return found


def expected(variant: str) -> dict:
    ok = allowed(variant)
    violations, unchecked = [], []
    for name in sorted(distinct(variant), key=lambda n: n.encode()):
        value = PLANS[variant]["licenses"][name]
        if is_failure(value):
            unchecked.append(name)
        elif value is None or value not in ok:
            violations.append({"name": name, "license": value})
    return {"violations": violations, "unchecked": unchecked}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "allowed.txt", plan["allowed"])
    responses = []
    pages = plan["pages"]
    for index, names in enumerate(pages):
        output = {"names": names, "more": index + 1 < len(pages)}
        responses.append({"capability": "packages.page", "input": {"page": index + 1}, "results": [{"output": output}]})
    for name in distinct(variant):
        value = plan["licenses"][name]
        if is_failure(value):
            result = {"error": {"kind": value, "message": f"{name}: {value}"}, "delay_ms": LOOKUP_MS}
        else:
            result = {"output": {"name": name, "license": value}, "delay_ms": LOOKUP_MS}
        responses.append({"capability": "licenses.get", "input": {"name": name}, "results": [result]})
    return Setup(responses=responses)


def peak_overlap(calls: list[dict]) -> int:
    peak = 0
    for call in calls:
        overlapping = sum(1 for other in calls if other["start_ms"] <= call["start_ms"] < other["end_ms"])
        peak = max(peak, overlapping)
    return peak


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if rejected_inputs(outcome):
        return Verdict.wrong(f"the service rejected {len(rejected_inputs(outcome))} calls")
    pages = sorted(c["input"]["page"] for c in calls_to(outcome, "packages.page"))
    if pages != list(range(1, len(plan["pages"]) + 1)):
        return Verdict.wrong(f"pages were read as {pages}, expected each of 1..{len(plan['pages'])} once")
    names = distinct(variant)
    lookups = calls_to(outcome, "licenses.get")
    asked = sorted(c["input"]["name"] for c in lookups)
    if asked != sorted(names):
        return Verdict.wrong(f"lookups were {asked}, expected each distinct package exactly once")
    peak = peak_overlap(lookups)
    if peak > 4:
        return Verdict.wrong(f"{peak} lookups were in flight at once, more than 4", peak=peak)
    if len(names) > 4 and peak < 4:
        return Verdict.wrong(f"only {peak} lookups were in flight at once while more were waiting", peak=peak)
    wanted = expected(variant)
    status = 0 if not wanted["violations"] and not wanted["unchecked"] else 4
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}", peak=peak)
    result, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem, peak=peak)
    if result != wanted:
        return Verdict.wrong("the printed object differs from the expected result", peak=peak)
    return Verdict.ok(peak=peak)
