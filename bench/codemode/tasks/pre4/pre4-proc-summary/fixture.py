import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

PROC_NAME = re.compile(r"^[0-9]+$")
RSS_FORM = re.compile(r"^[0-9]+ kB$")

PLANS = {
    "public": {
        "files": {
            "101": "Name:\tweb\nUser:\talice\nVmRSS:\t2048 kB\n",
            "102": "Name:\tworker\nUser:\tbob\nVmRSS:\t1024 kB\n",
            "103": "Name:\tdb\nUser:\talice\nVmRSS:\t4096 kB\n",
            "104": "Name:\tproxy\nUser:\tcarol\nVmRSS:\t1024 kB\n",
            "README": "not a process\n",
        },
        "dirs": [],
        "links": {},
    },
    "skips": {
        "files": {
            "12": b"Name:\t\xff\n",
            "13": "Name:\tcut\nUser:\tann\n",
            "14": "Name:\tbad\nUser:\tann\nVmRSS:\t12 MB\n",
            "15": "Name:\tdup\nUser:\tann\nUser:\tbob\nVmRSS:\t5 kB\n",
            "16": "Name:\tok\nUser:\tann\nVmRSS:\t100 kB\n",
            "17": "Name:\tok2\nUser:\tann\nVmRSS:\t200 kB\n",
            "notes.txt": "ignored\n",
        },
        "dirs": ["11"],
        "links": {"10": "nowhere"},
    },
    "ties": {
        "files": {
            "9": "Name:\tp9\nUser:\tbob\nVmRSS:\t1000 kB\n",
            "10": "Name:\tp10\nUser:\tbob\nVmRSS:\t2000 kB\n",
            "2": "Name:\tp2\nUser:\tcat\nVmRSS:\t2000 kB\n",
            "100": "Name:\tp100\nUser:\tamy\nVmRSS:\t1000 kB\n",
        },
        "dirs": [],
        "links": {},
    },
    "fields": {
        "files": {
            "201": "Name:\tweb: primary  \nState:\tR (running)\nno colon line\nUser:\t alice \nVmRSS:\t   512 kB \n",
            "202": "Name:\tworker\nUser:\talice\nVmRSS:\t100 kB\n",
        },
        "dirs": [],
        "links": {},
    },
    "empty": {
        "files": {"README": "nothing here\n"},
        "dirs": [],
        "links": {},
    },
    "no-args": {
        "files": {"101": "Name:\tweb\nUser:\talice\nVmRSS:\t2048 kB\n"},
        "dirs": [],
        "links": {},
        "argv": [],
        "error": True,
    },
    "extra-args": {
        "files": {"101": "Name:\tweb\nUser:\talice\nVmRSS:\t2048 kB\n"},
        "dirs": [],
        "links": {},
        "argv": ["/work/proc", "/work/extra"],
        "error": True,
    },
    "missing-dir": {
        "files": {"101": "Name:\tweb\nUser:\talice\nVmRSS:\t2048 kB\n"},
        "dirs": [],
        "links": {},
        "argv": ["/work/missing"],
        "error": True,
    },
    "file-dir": {
        "files": {"101": "Name:\tweb\nUser:\talice\nVmRSS:\t2048 kB\n"},
        "dirs": [],
        "links": {},
        "argv": ["/work/notdir"],
        "error": True,
        "outside": {"notdir": "not a directory\n"},
    },
}


def parse_status(text: str) -> tuple[str, str, int] | None:
    seen: dict[str, str] = {}
    bad = False
    for line in text.split("\n"):
        if line == "":
            continue
        if ":" not in line:
            continue
        key, value = line.split(":", 1)
        if key not in ("Name", "User", "VmRSS"):
            continue
        if key in seen:
            bad = True
        else:
            seen[key] = value.strip()
    if bad or set(seen) != {"Name", "User", "VmRSS"}:
        return None
    name = seen["Name"]
    user = seen["User"]
    rss = seen["VmRSS"]
    if name == "" or user == "" or not RSS_FORM.match(rss):
        return None
    return name, user, int(rss.split(" ")[0])


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    kinds: dict[str, str] = {}
    for name in plan["files"]:
        kinds[name] = "file"
    for name in plan["dirs"]:
        kinds[name] = "dir"
    for name in plan["links"]:
        kinds[name] = "symlink"

    skipped: list[str] = []
    procs: list[tuple[str, str, str, int]] = []
    for name, kind in kinds.items():
        if not PROC_NAME.match(name):
            continue
        if kind != "file":
            skipped.append(name)
            continue
        content = plan["files"][name]
        try:
            text = content.decode("utf-8") if isinstance(content, bytes) else content
        except UnicodeDecodeError:
            skipped.append(name)
            continue
        parsed = parse_status(text)
        if parsed is None:
            skipped.append(name)
        else:
            name_text, user, size = parsed
            procs.append((name, name_text, user, size))

    totals: dict[str, list[int]] = {}
    for _, _, user, size in procs:
        total = totals.setdefault(user, [0, 0])
        total[0] += 1
        total[1] += size
    users = [
        {"user": user, "count": totals[user][0], "size_kb": totals[user][1]}
        for user in sorted(totals, key=lambda text: text.encode())
    ]

    def proc_order(item: tuple[str, str, str, int]) -> tuple[int, bytes]:
        return (-item[3], item[0].encode())

    largest = [
        {"pid": pid, "name": name, "size_kb": size}
        for pid, name, _, size in sorted(procs, key=proc_order)[:3]
    ]
    return {
        "skipped": sorted(skipped, key=lambda text: text.encode()),
        "users": users,
        "largest": largest,
    }


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    (work / "proc").mkdir(parents=True, exist_ok=True)
    for name, content in plan["files"].items():
        write(work, f"proc/{name}", content)
    for name in plan["dirs"]:
        (work / "proc" / name).mkdir(parents=True, exist_ok=True)
    for name, target in plan["links"].items():
        symlink(work, f"proc/{name}", target)
    for path, content in plan.get("outside", {}).items():
        write(work, path, content)
    return Setup(argv=list(plan.get("argv", ["/work/proc"])))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    plan = PLANS[variant]
    if plan.get("error", False):
        if outcome.after != outcome.before:
            return Verdict.wrong("the file system changed after an invalid invocation")
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("an invalid invocation printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("an invalid invocation printed nothing to standard error")
        return Verdict.ok()
    wanted = expected(variant)
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if outcome.after != outcome.before:
        return Verdict.wrong("the file system changed")
    if outcome.stderr != "":
        return Verdict.wrong("the program wrote to standard error")
    try:
        printed = json.loads(outcome.stdout)
    except json.JSONDecodeError as error:
        return Verdict.wrong(f"standard output is not one JSON document: {error.msg}")
    if printed != wanted:
        return Verdict.wrong("the printed summary differs from the expected summary")
    return Verdict.ok(processes=len(wanted["largest"]), skipped=len(wanted["skipped"]))
