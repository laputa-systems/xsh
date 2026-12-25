import json
import operator
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

PART = r"(?:0|[1-9][0-9]{0,2})"
VERSION = rf"{PART}\.{PART}\.{PART}"
NAME = re.compile(r"[a-z][a-z0-9-]*")
CONSTRAINT = re.compile(rf"(>=|=|<)({VERSION})")
OPERATORS = {"=": operator.eq, ">=": operator.ge, "<": operator.lt}
FILES = ("catalog.tsv", "requirements.tsv")

BAD_VERSIONS = [
    ".".join(["1"] * i + [part] + ["1"] * (2 - i))
    for part in ("+1", "-1", "١", "01", "1000")
    for i in range(3)
] + ["1.2", "1.2.3.4"]

PLANS = {
    "public": (
        "app-z\t9.999.999\napp-z\t10.0.0\napp-z\t100.0.0\n"
        "app9z\t1.10.0\napp9z\t1.9.999\napp9z\t1.10.0\napp9z\t1.100.0\n"
        "appa\t1.2.100\nappa\t1.2.9\nappa\t1.2.10\nunused\t9.0.0\n\n"
        "core\t1.0.0\ncore\t2.0.0\ncore\t3.0.0\ncore\t4.0.0\n"
        "edge\t1.0.0\nedge\t2.0.0\nedge\t3.0.0\nedge\t4.0.0",
        "appa\t>=1.2.8,<1.2.11\ncore\t>=2.0.0,<4.0.0\n\n"
        "app9z\t>=1.8.0,<1.11.0\nedge\t>=2.0.0,<3.0.0\n"
        "app-z\t>=8.0.0,<11.0.0\ncore\t<3.0.0\nedge\t<4.0.0",
        [],
    ),
    "conflict-present": (
        "a\t1.0.0\nb\t1.0.0\nc\t1.0.0\nc\t2.0.0\nz\t0.0.1\n",
        "z\t=0.0.1\nb\t=2.0.0\na\t>=1.0.0\nc\t>=2.0.0,<2.0.0\n",
        [],
    ),
    "conflict-absent": ("", "missing\t>=0.0.0\n", []),
    "malformed-catalog": (
        "valid\t1.2.3\n\nbad-row 1.2.3\nP\t1.2.3\n9p\t1.2.3\n"
        "é\t1.2.3\n\t1.2.3\np\t1.2.3\tmore\np\t1.2.3\r\n"
        "   \n# comment\n" + "\n".join(f"p\t{version}" for version in BAD_VERSIONS),
        "valid\t=1.2.3\n",
        [],
    ),
    "malformed-requirements": (
        "valid\t1.2.3\np\t1.0.0\n",
        "valid\t=1.2.3\np\t>=1.0.0,\n\n# comment\n   \np\t\n"
        "p\t>1.0.0\np\t<=2.0.0\np\t,=1.0.0\np\t=1.0.0\textra\n"
        "p\t>=1.0.0, <2.0.0\nP\t=1.0.0\né\t=1.0.0\n\t=1.0.0\n"
        "p\t=1.0.0,,<2.0.0\n"
        + "\n".join(f"p\t=1.0.0,<{'%s' % version}" for version in BAD_VERSIONS),
        [],
    ),
    "malformed-both": (
        "a\t1.0.0\n\nb\t1.02.0\nc\t2.0.0\tunexpected\n",
        "missing\t=2.0.0\n\nc\t=2.0.0,\n# comment",
        [],
    ),
    "empty": ("spare\t1.0.0\n", "", []),
    "usage": ("bad catalog row\n", "a\t=1.0.0\n", ["extra"]),
}


def version_key(text: str) -> tuple[int, ...]:
    return tuple(int(component) for component in text.split("."))


def expected(variant: str) -> tuple[int, dict | None]:
    catalog, requirements, argv = PLANS[variant]
    if argv:
        return 2, None

    available: dict[str, set[str]] = {}
    required: dict[str, list[tuple[str, tuple[int, ...]]]] = {}
    invalid = []
    for filename, content in zip(FILES, (catalog, requirements)):
        for number, line in enumerate(content.split("\n"), 1):
            if not line:
                continue
            fields = line.split("\t")
            if len(fields) == 2 and NAME.fullmatch(fields[0]):
                name, value = fields
                if filename == FILES[0]:
                    if re.fullmatch(VERSION, value):
                        available.setdefault(name, set()).add(value)
                        continue
                else:
                    checks = [CONSTRAINT.fullmatch(term) for term in value.split(",")]
                    if all(checks):
                        required.setdefault(name, []).extend(
                            (match[1], version_key(match[2]))
                            for match in checks if match is not None
                        )
                        continue
            invalid.append({"file": filename, "line": number})

    if invalid:
        return 4, {"invalid": invalid}

    results = []
    for name in sorted(required, key=lambda name: name.encode("utf-8")):
        choices = (
            text for text in available.get(name, ())
            if all(OPERATORS[op](version_key(text), bound) for op, bound in required[name])
        )
        selected = max(choices, key=version_key, default=None)
        results.append({"name": name, "version": selected})
    return (5 if any(row["version"] is None for row in results) else 0), {"results": results}


def unique_object(pairs: list[tuple[str, object]]) -> dict:
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON object key: {key!r}")
        result[key] = value
    return result


def reject_constant(token: str) -> None:
    raise ValueError(f"non-JSON constant: {token}")


def setup(variant: str, work: Path) -> Setup:
    catalog, requirements, argv = PLANS[variant]
    write(work, FILES[0], catalog)
    write(work, FILES[1], requirements)
    return Setup(argv=list(argv))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.timed_out:
        return Verdict.wrong("program timed out")
    if outcome.after != outcome.before:
        return Verdict.wrong("/work differs from its initial state")
    status, wanted = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if status == 2:
        if outcome.stdout != "":
            return Verdict.wrong("usage error printed to standard output")
        if outcome.stderr == "":
            return Verdict.wrong("usage diagnostic is missing")
        return Verdict.ok()
    if outcome.stderr != "":
        return Verdict.wrong("standard error is not empty")
    try:
        actual = json.loads(
            outcome.stdout, object_pairs_hook=unique_object, parse_constant=reject_constant
        )
    except json.JSONDecodeError:
        return Verdict.wrong("standard output is not one JSON document")
    except ValueError as error:
        return Verdict.wrong(str(error))
    if status == 4:
        if actual != wanted or any(type(row["line"]) is bool for row in actual["invalid"]):
            return Verdict.wrong("malformed-line locations or their order differ")
    elif actual != wanted:
        return Verdict.wrong("package rows, their order, or the selected versions differ")
    return Verdict.ok()
