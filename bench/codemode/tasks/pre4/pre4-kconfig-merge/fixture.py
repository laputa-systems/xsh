import json
import re
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, stdout_json, write

VALID = re.compile(r"^[A-Z][A-Z0-9_]*$")

# Each normal variant gives fragment texts in argument order and the requested file's text.
PLANS = {
    "public": {
        "fragments": [
            "# kernel base\nCONFIG_SMP=y\nCONFIG_NET=m\nCONFIG_AUDIO=y\nCONFIG_DEFAULT_HOSTNAME=kernel\n",
            "CONFIG_NET=y\nCONFIG_FAIR=y\nCONFIG_CMDLINE=console=ttyS0\n",
        ],
        "requested": "CONFIG_AUDIO\nCONFIG_WIFI\nCONFIG_NET\nCONFIG_SMP\n",
        "argv": None,
    },
    "unset": {
        "fragments": [
            "CONFIG_DEBUG=y\nCONFIG_KASAN=y\nCONFIG_SMP=y\nCONFIG_EMPTY=\n",
            "# CONFIG_KASAN is not set\n# just a comment\n# CONFIG_KASAN is not set up\n",
        ],
        "requested": "CONFIG_KASAN\nCONFIG_WIFI\nCONFIG_SMP\nCONFIG_EMPTY\n",
        "argv": None,
    },
    "repeat": {
        "fragments": [
            "  CONFIG_BPF=y\t\n\n\t \nCONFIG_BPF=y\nCONFIG_TRACE=n\n",
            "CONFIG_BPF=y\nCONFIG_TRACE=y\n",
        ],
        "requested": "CONFIG_BPF\nCONFIG_TRACE\n",
        "argv": None,
    },
    "requested": {
        "fragments": [
            "CONFIG_ZRAM=y\nCONFIG_ALSA=y\nCONFIG_MEDIA=m\n",
        ],
        "requested": "  CONFIG_WLAN\t\n\n\tCONFIG_ZRAM  \nCONFIG_BT\n   \nCONFIG_WLAN \nCONFIG_MEDIA\t\nCONFIG_ETH\n",
        "argv": None,
    },
    "usage": {
        "fragments": [],
        "requested": "CONFIG_X\n",
        "argv": [],
    },
    "unreadable": {
        "fragments": [],
        "requested": "CONFIG_A\n",
        "argv": ["/work/missing.conf"],
    },
}


def parse_line(line: str) -> tuple[str, str] | None:
    if line == "":
        return None
    if line.startswith("#"):
        words = line.split(" ")
        if (
            len(words) == 5
            and words[0] == "#"
            and words[2] == "is"
            and words[3] == "not"
            and words[4] == "set"
            and VALID.fullmatch(words[1])
        ):
            return words[1], "n"
        return None
    if "=" not in line:
        return None
    name, value = line.split("=", 1)
    if not VALID.fullmatch(name):
        return None
    return name, value


def expected(variant: str) -> dict:
    plan = PLANS[variant]
    config: dict[str, str] = {}
    overridden: list[dict] = []
    for text in plan["fragments"]:
        for raw in text.split("\n"):
            found = parse_line(raw.strip(" \t"))
            if found is None:
                continue
            name, value = found
            if name in config:
                overridden.append({"key": name, "before": config[name], "after": value})
            config[name] = value
    missing: list[str] = []
    for raw in plan["requested"].split("\n"):
        name = raw.strip(" \t")
        if name == "" or name in missing:
            continue
        if name not in config:
            missing.append(name)
    return {"config": config, "overridden": overridden, "missing": missing}


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    for index, text in enumerate(plan["fragments"]):
        write(work, f"f{index + 1}.conf", text)
    write(work, "requested.txt", plan["requested"])
    argv = plan["argv"]
    if argv is None:
        argv = [f"/work/f{index + 1}.conf" for index in range(len(plan["fragments"]))]
    return Setup(argv=list(argv))


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("the file system changed")
    if variant in ("usage", "unreadable"):
        if outcome.exit != 2:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 2")
        if outcome.stdout != "":
            return Verdict.wrong("an input error printed to standard output")
        if not outcome.stderr.strip():
            return Verdict.wrong("an input error printed no message")
        return Verdict.ok()
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if outcome.stderr != "":
        return Verdict.wrong("something was printed to standard error")
    printed, problem = stdout_json(outcome)
    if problem:
        return Verdict.wrong(problem)
    wanted = expected(variant)
    if printed != wanted:
        return Verdict.wrong(f"printed {json.dumps(printed)[:200]}, expected {json.dumps(wanted)[:200]}")
    return Verdict.ok(options=len(wanted["config"]))
