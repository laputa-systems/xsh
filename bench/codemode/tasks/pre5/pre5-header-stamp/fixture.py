import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, write

PREFIX = {"sh": b"#", "js": b"//", "lua": b"--"}
IDENTIFIER = re.compile(rb" [A-Za-z0-9.-]+")

PLANS = {
    "public": {
        "list": "view.lua\nZ-tool.js\nhello.sh\nrefresh.lua\n say hello.sh\nready.js\nblank.lua\nreport.js",
        "sources": {
            "hello.sh": ("#!/bin/sh\n# SPDX-License-Identifier: Apache-2.0\necho hello\n", 0o751),
            " say hello.sh": ("#!/bin/sh\nprintf '%s\\n' 'hello'", 0o750),
            "ready.js": ("#!/usr/bin/env node\n// SPDX-License-Identifier: MIT\nexport {};\n", 0o640),
            "report.js": ("// SPDX-License-Identifier: MIT", 0o640),
            "refresh.lua": ("-- SPDX-License-Identifier: BSD-2-Clause\nreturn true\n", 0o644),
            "view.lua": (
                '--  SPDX-License-Identifier: MIT\nlocal label = "café"\n'
                "-- SPDX-License-Identifier: Apache-2.0",
                0o644,
            ),
            "blank.lua": ("", 0o600),
            "Z-tool.js": ("#!/usr/bin/env node", 0o755),
        },
    },
    "malformed": {
        "list": "a.sh\nb.js\nc.lua\n",
        "sources": {
            "a.sh": ("echo ready\n", 0o755),
            "b.js": (
                "#!/usr/bin/env node\n// SPDX-License-Identifier: BSD 3\nexport {};\n",
                0o755,
            ),
            "c.lua": ("return true\n", 0o644),
        },
    },
    "extra-header-space": {
        "list": "tool.sh\n",
        "sources": {"tool.sh": ("# SPDX-License-Identifier:  MIT\necho ready\n", 0o750)},
    },
    "invalid-identifier": {
        "list": "tool.lua\n",
        "sources": {"tool.lua": ("-- SPDX-License-Identifier: BSD_3\nreturn true\n", 0o644)},
    },
    "missing": {
        "list": "a.js\nb.js\nc.js\n",
        "sources": {
            "a.js": ("export {};\n", 0o644),
            "c.js": ("export const skipped = true;\n", 0o644),
        },
    },
    "empty": {"list": "", "sources": {}},
    "help-arg": {
        "argv": ["--help"],
        "list": "hello.sh\n",
        "sources": {"hello.sh": ("echo hello\n", 0o750)},
    },
    "empty-arg": {
        "argv": [""],
        "list": "hello.sh\n",
        "sources": {"hello.sh": ("echo hello\n", 0o750)},
    },
}


def expected(plan: dict) -> tuple[int, list[dict] | None, dict[str, bytes]]:
    if plan.get("argv"):
        return 2, None, {}
    rows = []
    edits = {}
    for name in sorted(plan["list"].splitlines(), key=lambda name: name.encode("utf-8")):
        status = "missing"
        if name in plan["sources"]:
            original = plan["sources"][name][0].encode("utf-8")
            marker = PREFIX[name.rsplit(".", 1)[1]] + b" SPDX-License-Identifier:"
            lines = original.splitlines(keepends=True)
            index = int(bool(lines and lines[0].startswith(b"#!")))
            inspected = lines[index].removesuffix(b"\n") if index < len(lines) else b""
            old = inspected.startswith(marker)
            if old and not IDENTIFIER.fullmatch(inspected[len(marker):]):
                status = "malformed"
            else:
                head = b"".join(lines[:index])
                if head and not head.endswith(b"\n"):
                    head += b"\n"
                tail = b"".join(lines[index + int(old):])
                new = head + marker + b" MIT\n" + tail
                if original == new:
                    status = "unchanged"
                else:
                    status = "refreshed" if old else "inserted"
                    edits[name] = new
        rows.append({"file": name, "status": status})
        if status in ("missing", "malformed"):
            return 4, rows, edits
    return 0, rows, edits


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "files.txt", plan["list"], mode=0o644)
    write(work, "unlisted.sh", "echo not listed\n", mode=0o750)
    for name, (text, mode) in plan["sources"].items():
        write(work, name, text, mode=mode)
    return Setup(argv=list(plan.get("argv", [])))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    code, rows, edits = expected(PLANS[variant])
    if outcome.timed_out:
        return Verdict.wrong("program timed out")
    if outcome.exit != code:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {code}")
    if bool(outcome.stderr) != (code != 0):
        return Verdict.wrong("standard error should be nonempty on failure and empty on success")
    if rows is None:
        if outcome.stdout != "":
            return Verdict.wrong("usage error printed to standard output")
    else:
        printed, error = stdout_json(outcome)
        if error:
            return Verdict.wrong(error)
        if printed != rows:
            return Verdict.wrong("report has the wrong files, statuses, or order")
    if outcome.before.keys() != outcome.after.keys():
        return Verdict.wrong("an entry was created or removed")
    for name, before in outcome.before.items():
        after = outcome.after[name]
        if name not in edits:
            if after != before:
                return Verdict.wrong(f"{name} changed or was rewritten but should be untouched")
        else:
            if after.get("kind") != "file":
                return Verdict.wrong(f"{name} is no longer a regular file")
            if after.get("mode") != before.get("mode"):
                return Verdict.wrong(f"{name} lost its original permission bits")
            if (work / name).read_bytes() != edits[name]:
                return Verdict.wrong(f"{name} does not contain the expected header and source bytes")
    return Verdict.ok()
