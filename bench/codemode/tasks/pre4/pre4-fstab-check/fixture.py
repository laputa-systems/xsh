from pathlib import Path

from fixtures import Outcome, Setup, Verdict, write

PLANS = {
    "public": {
        "fstab": (
            "# /etc/fstab\n"
            "/dev/sda1 / ext4 defaults 0 1\n"
            "/dev/sda2\t/home\text4\trw,noatime\t0\t2\n"
            "\n"
            "/dev/sdb1 /mnt/data xfs rw,nodev,nosuid 0 0\n"
        ),
        "required": (
            "# required mounts\n"
            "/ defaults\n"
            "/home rw noatime\n"
            "/mnt/data nodev\n"
        ),
    },
    "missing": {
        "fstab": (
            "/dev/sda1 / ext4 defaults 0 1\n"
            "/dev/sda2 /home ext4 rw 0 2\n"
        ),
        "required": "/zeta rw\n/srv ext4\n/home rw\n",
    },
    "option": {
        "fstab": (
            "/dev/sda1 / ext4 defaults 0 1\n"
            "/dev/sda2 /home ext4 rw,noatime 0 2\n"
            "/dev/sdb1 /mnt/data xfs nodev,rw 0 0\n"
        ),
        "required": "/mnt/data nosuid nodev\n /home ro zzz noatime \t\n",
    },
    "duplicate": {
        "fstab": (
            "# header comment\n"
            "  \t# indented comment\n"
            "\t \n"
            "/dev/sda1 / ext4 defaults 0 1\n"
            " \t/dev/sda2 /zeta ext4 rw,nodev 0 0 \t\n"
            "/dev/sda3 /alpha ext4 rw 0 0\n"
            "bad line\n"
            "/dev/sda4 /zeta ext4 rw 0 0\n"
            "/dev/sda5 /alpha ext4 rw,nodev 0 0\n"
        ),
        "required": "/zzz rw\n/alpha nodev\n/zeta nodev\n/mmm ext4\n",
    },
    "malformed": {
        "fstab": (
            "  \t# indented comment\n"
            "\t   \n"
            "/dev/sda1 / ext4 defaults 0 1\n"
            "bad line here\n"
            "/dev/sdb1 /boot ext4 rw,,ro 0 2\n"
            "/dev/sdc1 rel ext4 rw 0 0\n"
            "/dev/sdd1 /var ext4 rw 0\n"
        ),
        "required": "",
    },
    "empty": {
        "fstab": "",
        "required": "/var rw\n",
    },
}


def parse_fstab(text: str) -> tuple[list[int], list[dict]]:
    malformed: list[int] = []
    entries: list[dict] = []
    for number, line in enumerate(text.split("\n"), start=1):
        trimmed = line.strip(" \t")
        if not trimmed or trimmed.startswith("#"):
            continue
        fields = trimmed.split()
        bad = len(fields) != 6 or not fields[1].startswith("/")
        options: list[str] = []
        if not bad:
            options = fields[3].split(",")
            if any(option == "" for option in options):
                bad = True
        if bad:
            malformed.append(number)
            continue
        entries.append({"line": number, "mount": fields[1], "options": set(options)})
    return malformed, entries


def expected(variant: str) -> list[str]:
    plan = PLANS[variant]
    malformed, entries = parse_fstab(plan["fstab"])
    lines = [f"malformed {number}" for number in sorted(malformed)]
    counts: dict[str, int] = {}
    for entry in entries:
        counts[entry["mount"]] = counts.get(entry["mount"], 0) + 1
    duplicates = sorted((mount for mount, count in counts.items() if count > 1), key=lambda name: name.encode())
    lines.extend(f"duplicate {mount}" for mount in duplicates)
    requirements: list[tuple[str, list[str]]] = []
    for line in plan["required"].split("\n"):
        trimmed = line.strip(" \t")
        if not trimmed or trimmed.startswith("#"):
            continue
        fields = trimmed.split()
        requirements.append((fields[0], fields[1:]))
    requirements.sort(key=lambda item: item[0].encode())
    for mount, options in requirements:
        first = next((entry for entry in entries if entry["mount"] == mount), None)
        if first is None:
            lines.append(f"missing {mount}")
            continue
        for option in options:
            if option not in first["options"]:
                lines.append(f"wrong-option {mount} {option}")
    return lines


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    write(work, "fstab", plan["fstab"])
    write(work, "required", plan["required"])
    return Setup(argv=[])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    if outcome.after != outcome.before:
        return Verdict.wrong("files changed")
    if outcome.stderr != "":
        return Verdict.wrong("standard error was not empty")
    lines = expected(variant)
    status = 4 if lines else 0
    if outcome.exit != status:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {status}")
    wanted = "".join(line + "\n" for line in lines)
    if outcome.stdout != wanted:
        return Verdict.wrong("standard output differs from the expected lines")
    return Verdict.ok(findings=len(lines))
