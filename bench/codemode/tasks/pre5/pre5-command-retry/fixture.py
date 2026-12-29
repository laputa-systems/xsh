import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write


ARGS = ("region west; canary", "", "release *")
MARKERS = tuple(f"started-{n}.stamp" for n in range(1, 4))
BINARY_LABEL = "ready"

# Each row is (log label, exit status); None means the shell never exits on its own.
# A blank label produces no output.
PLANS = {
    "public": ("4", " \t+10\t ", [("prepare", 7), ("", 9), ("ready", 0), ("extra", 0)]),
    "timeout": ("020", "08", [
        ("waiting", None), ("still-waiting", None),
        *((f"retry-{n}", 6) for n in range(3, 21)),
    ]),
    "empty": ("0", "0", []),
    "malformed-count": ("2１", "2", [("unexpected", 0)]),
    "count-too-high": ("21", "2", [("unexpected", 0)]),
    "malformed-limit": ("2", "２", [("unexpected", 0)]),
    "limit-too-high": ("2", "11", [("unexpected", 0)]),
    "missing-command": ("2", "2", None),
}


def script_for(rows: list[tuple[str, int | None]], markers: tuple[str, ...]) -> str:
    lines = [
        '[ "$#" -eq 3 ] && [ -z "$2" ] && [ "$3" = \'release *\' ] || exit 96',
        'case "$RETRY_ATTEMPT" in',
    ]
    for number, (label, code) in enumerate(rows, 1):
        lines.append(f"{number})")
        if number <= len(markers):
            lines.append(f"printf 'started\\n' > {markers[number - 1]}")
        if number > 1 and rows[number - 2][0]:
            prior = rows[number - 2][0]
            lines.extend([
                "last=",
                f'while IFS= read -r line; do last=$line; done < attempt-{number - 1}.log',
                f'[ "$last" = "end {prior}" ] || exit 97',
            ])
        if label:
            lines.extend([
                f"printf 'begin %s: %s\\n' '{label}' \"$1\"",
                f"printf 'diagnostic %s\\n' '{label}' >&2",
                f"printf 'end %s\\n' '{label}'",
            ])
            if label == BINARY_LABEL:
                lines.append(r"printf '\377tail'")
        lines.append("while :; do :; done" if code is None else f"exit {code}")
        lines.append(";;")
    lines.extend(["*) : > unexpected-run; exit 98 ;;", "esac"])
    return "\n".join(lines)


def setup(variant: str, work: Path) -> Setup:
    count, seconds, rows = PLANS[variant]
    write(work, "notes.txt", "Keep these notes.\n")
    argv = [count, seconds]
    if rows is not None:
        markers = MARKERS if variant == "timeout" else ()
        argv.extend(["/bin/sh", "-c", script_for(rows, markers), "retry-check", *ARGS])
    return Setup(argv=argv)


def expected(variant: str) -> tuple[int, dict, dict[str, bytes]]:
    count, seconds, rows = PLANS[variant]
    seconds = seconds.strip(" \t").removeprefix("+")
    if (
        rows is None
        or re.fullmatch(r"[0-9]+", count) is None
        or re.fullmatch(r"[0-9]+", seconds) is None
        or not 0 <= int(count) <= 20
        or not 0 <= int(seconds) <= 10
    ):
        return 2, {}, {}

    attempts = []
    files = {}
    status = 4
    markers = MARKERS if variant == "timeout" else ()
    for number, (label, code) in enumerate(rows[:int(count)], 1):
        log = f"attempt-{number}.log"
        files[log] = (
            f"begin {label}: {ARGS[0]}\ndiagnostic {label}\nend {label}\n".encode()
            if label else b""
        )
        if label == BINARY_LABEL:
            files[log] += b"\xfftail"
        if number <= len(markers):
            files[markers[number - 1]] = b"started\n"
        result = "timeout" if code is None else "ok" if code == 0 else "failed"
        attempts.append({"attempt": number, "log": log, "result": result, "code": code})
        if code == 0:
            status = 0
            break
    return status, {"attempts": attempts}, files


def same_json(actual: object, wanted: object) -> bool:
    if isinstance(wanted, dict):
        return (
            isinstance(actual, dict)
            and actual.keys() == wanted.keys()
            and all(same_json(actual[key], value) for key, value in wanted.items())
        )
    if isinstance(wanted, list):
        return (
            isinstance(actual, list)
            and len(actual) == len(wanted)
            and all(same_json(a, b) for a, b in zip(actual, wanted))
        )
    if type(wanted) is int:
        return type(actual) in (int, float) and actual == wanted
    return type(actual) is type(wanted) and actual == wanted


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    status, summary, files = expected(variant)
    if outcome.timed_out:
        return Verdict.wrong("the retry program did not finish")
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    if status == 2:
        if outcome.stdout != "" or outcome.stderr == "":
            return Verdict.wrong("usage errors need empty stdout and a diagnostic on stderr")
    else:
        if outcome.stderr != "":
            return Verdict.wrong("a valid invocation wrote to stderr")
        try:
            actual = json.loads(outcome.stdout)
        except (ValueError, RecursionError):
            return Verdict.wrong("stdout is not one JSON document")
        if not same_json(actual, summary):
            return Verdict.wrong("the attempt summary differs from the expected records")

    for path, info in outcome.before.items():
        if outcome.after.get(path) != info:
            return Verdict.wrong(f"pre-existing path changed: {path}")
    if set(outcome.after) - set(outcome.before) != set(files):
        return Verdict.wrong("the set of new paths does not match the expected logs and markers")
    for name, content in files.items():
        if outcome.after[name]["kind"] != "file":
            return Verdict.wrong(f"{name} is not a regular file")
        if (work / name).read_bytes() != content:
            return Verdict.wrong(f"{name} has incorrect output bytes")

    if variant == "timeout":
        limit = int(PLANS[variant][1])
        # Use only differences, with whole-second slack for the share and scheduler.
        for attempt, (first, second) in enumerate(zip(MARKERS, MARKERS[1:]), 1):
            elapsed_ns = outcome.after[second]["mtime_ns"] - outcome.after[first]["mtime_ns"]
            if not (limit - 2) * 10**9 <= elapsed_ns <= (limit + 4) * 10**9:
                return Verdict.wrong(f"attempt {attempt} did not get its own {limit}-second limit")
    return Verdict.ok()
