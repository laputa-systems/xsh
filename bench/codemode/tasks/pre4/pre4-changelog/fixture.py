import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

SECTIONS = ["Breaking Changes", "Features", "Fixes", "Performance", "Documentation", "Other"]
TYPE_SECTION = {
    "feat": "Features",
    "fix": "Fixes",
    "perf": "Performance",
    "docs": "Documentation",
    "refactor": "Other",
    "chore": "Other",
    "test": "Other",
    "build": "Other",
    "ci": "Other",
    "style": "Other",
    "revert": "Other",
}
SCOPED_BANG = re.compile(r"^([a-z]+)\(([A-Za-z0-9_./-]+)\)!: (.+)$")
SCOPED = re.compile(r"^([a-z]+)\(([A-Za-z0-9_./-]+)\): (.+)$")
PLAIN_BANG = re.compile(r"^([a-z]+)!: (.+)$")
PLAIN = re.compile(r"^([a-z]+): (.+)$")

PLANS = {
    "public": {
        "commits": (
            "feat(parser): support quoted keys\n"
            "fix: handle empty input\n"
            "docs(api): document the merge rules\n"
            "perf: avoid copying the buffer\n"
            "chore: bump dev dependencies\n"
            "feat!: drop legacy option\n"
        ),
        "argv": [],
    },
    "breaking": {
        "commits": (
            "feat(api)!: add v2 endpoint\n"
            "feat!: drop legacy option\n"
            "fix!: remove old flag\n"
            "feat(core): add cache\n"
        ),
        "argv": [],
    },
    "scopes": {
        "commits": (
            "\t\n"
            "  fix(api/v2.1): handle 404  \n"
            "feat(core_utils): add retry\n"
            "fix(game-net): fix score\n"
            "feat: first feature\n"
            "feat(zeta): zeta feature\n"
            "feat(alpha): alpha feature\n"
            "feat(Core2): mixed case scope\n"
            "chore(build): split crate\n"
            "test(build): add fixture\n"
            "refactor(core): move parser\n"
            "build: update toolchain\n"
            "ci: add lint job\n"
            "style: tidy imports\n"
            "revert: undo change\n"
        ),
        "argv": [],
    },
    "invalid": {
        "commits": (
            "Feat: uppercase type\n"
            "feat missing colon\n"
            "feat: \n"
            "feat:missing space\n"
            "feature: unknown type\n"
            "feat(): empty scope\n"
            "feat(BadScope!): bad chars\n"
            "fix: valid fix\n"
            "docs(faq): valid docs\n"
            "just some text\n"
            "perf: speed up parser\n"
            "chore: tidy\n"
        ),
        "argv": [],
    },
    "usage": {
        "commits": "feat: add thing\n",
        "argv": ["--all"],
    },
    "empty": {
        "commits": " \t\n\n\t \n",
        "argv": [],
    },
    "all-invalid": {
        "commits": (
            "feature: unknown type\n"
            "feat:missing space\n"
        ),
        "argv": [],
    },
}


def parse_subject(subject: str) -> tuple[str, str | None, bool, str] | None:
    for pattern, scoped, breaking in (
        (SCOPED_BANG, True, True),
        (SCOPED, True, False),
        (PLAIN_BANG, False, True),
        (PLAIN, False, False),
    ):
        found = pattern.fullmatch(subject)
        if found is None:
            continue
        kind = found.group(1)
        if kind not in TYPE_SECTION:
            return None
        if scoped:
            return kind, found.group(2), breaking, found.group(3)
        return kind, None, breaking, found.group(2)
    return None


def expected(variant: str) -> tuple[str, str, int]:
    commits = []
    bad = []
    for raw in PLANS[variant]["commits"].split("\n"):
        subject = raw.strip(" \t")
        if subject == "":
            continue
        parsed = parse_subject(subject)
        if parsed is None:
            bad.append(subject)
        else:
            commits.append(parsed)
    blocks = []
    for section in SECTIONS:
        lines = []
        for kind, scope, breaking, text in commits:
            chosen = "Breaking Changes" if breaking else TYPE_SECTION[kind]
            if chosen == section:
                lines.append(f"- [{scope}] {text}" if scope is not None else f"- {text}")
        if lines:
            blocks.append(f"### {section}\n" + "\n".join(lines))
    out = "\n\n".join(blocks)
    if out:
        out += "\n"
    errors = "".join(f"unparsed: {subject}\n" for subject in bad)
    return out, errors, 4 if bad else 0


def setup(variant: str, work: Path) -> Setup:
    write(work, "commits.txt", PLANS[variant]["commits"])
    return Setup(argv=list(PLANS[variant]["argv"]))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("the file system changed")
    if variant == "usage":
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("a usage error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("a usage error printed no message")
        return Verdict.ok()
    out, errors, status = expected(variant)
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if outcome.stdout != out:
        return Verdict.wrong(f"standard output differs from the expected changelog")
    if outcome.stderr != errors:
        return Verdict.wrong("standard error differs from the expected unparsed lines")
    return Verdict.ok(sections=out.count("### "))
