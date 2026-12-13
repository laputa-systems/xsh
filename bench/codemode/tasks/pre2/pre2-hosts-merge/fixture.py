from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, tree_effects, write

OLD_HOSTS = "127.0.0.1 localhost\n10.9.9.9 stale\n"

PLANS = {
    "public": {
        "fragments": {
            ".local.hosts": "# machine-local names\n127.0.0.1 localhost LOCALHOST\n",
            "10-base.hosts": (
                "# base hosts\n"
                "10.0.0.5   db1.internal db   # primary\n"
                "\n"
                "10.0.0.6 cache.internal\n"
                "::1\tip6-localhost # loopback\n"
            ),
            "20-web.hosts": (
                "10.0.0.7\tweb1.internal\tWEB\n"
                "10.0.0.5 DB1.internal   # the same mapping again is fine\n"
                "10.0.0.6 Cache.Internal cache2.internal\n"
                "10.0.0.7 web1.internal\r\n"
            ),
            "5-extra.hosts": "10.0.0.9 build\n10.0.0.7 web2.internal\n   # nothing here\n",
            "Zone.hosts": "10.0.0.11 zone-host\n10.0.0.9 Build\n",
            "app.hosts": "10.0.0.10 app\n10.0.0.6 cache.internal # again\n",
            "README": "10.0.0.250 ignored-readme\n",
            "old.hosts.bak": "10.0.0.251 ignored-backup\n",
            "notes.hosts.txt": "10.0.0.252 ignored-notes\n",
            "sub/inner.hosts": "10.0.0.253 ignored-subdirectory\n",
            "dir.hosts/inside.hosts": "10.0.0.254 ignored-directory\n",
        },
        "links": {"link.hosts": "10-base.hosts", "dangling.hosts": "missing.hosts"},
    },
    "conflicts": {
        "fragments": {
            "a.hosts": "10.1.1.1 app\n10.1.1.2 db DB2\n",
            "b.hosts": "10.1.1.3 APP\n10.1.1.2 db\n",
            "c.hosts": "10.1.1.4 db2 # DB2 lives at another address in a.hosts\n10.1.1.5 app\n10.1.1.2 ok\n",
            "z.hosts": "10.1.1.1 App\n",
        },
        "links": {},
    },
    "malformed": {
        "fragments": {
            "01.hosts": "10.2.2.1 alpha\n10.2.2.2\n# comment\n\n10.2.2.3 beta # fine\n10.2.2.4 # only a comment\n",
            "02.hosts": "10.2.2.3 Gamma\r\n10.2.2.9\r\n10.2.2.1 beta\n",
            "03.hosts": "\t10.2.2.7\t\n10.2.2.8 alpha ALPHA\n",
        },
        "links": {},
    },
    "empty": {
        "fragments": {
            "empty.hosts": "",
            "comments.hosts": "# nothing but comments\n\n   \n# 10.0.0.1 hidden\n",
            "README": "10.0.0.250 ignored\n",
        },
        "links": {"link.hosts": "empty.hosts"},
    },
}


def evaluate(fragments: dict[str, str]) -> tuple[list[str], str, int]:
    """The errors to report, the merged file and the number of names."""
    names = sorted(
        (n for n in fragments if "/" not in n and n.endswith(".hosts")),
        key=lambda n: n.encode(),
    )
    malformed: list[str] = []
    first: dict[str, tuple[str, str]] = {}
    second: dict[str, tuple[str, str]] = {}
    addresses: list[str] = []
    listed: dict[str, list[str]] = {}
    for fragment in names:
        for number, line in enumerate(fragments[fragment].split("\n"), start=1):
            fields = line.split("#", 1)[0].replace("\t", " ").replace("\r", " ").split()
            if not fields:
                continue
            if len(fields) == 1:
                malformed.append(f"malformed {fragment} {number}")
                continue
            address = fields[0]
            for word in fields[1:]:
                name = word.lower()
                if name not in first:
                    first[name] = (address, fragment)
                    if address not in listed:
                        addresses.append(address)
                        listed[address] = []
                    listed[address].append(name)
                elif first[name][0] != address and name not in second:
                    second[name] = (address, fragment)
    conflicts = [
        f"conflict {name} {first[name][0]} {first[name][1]} {second[name][0]} {second[name][1]}"
        for name in sorted(second, key=lambda n: n.encode())
    ]
    merged = "".join(f"{a} {' '.join(listed[a])}\n" for a in addresses)
    return malformed + conflicts, merged, len(first)


def setup(variant: str, work: Path) -> Setup:
    plan = PLANS[variant]
    for name, content in plan["fragments"].items():
        write(work, f"hosts.d/{name}", content)
    for name, target in plan["links"].items():
        symlink(work, f"hosts.d/{name}", target)
    write(work, "hosts", OLD_HOSTS)
    return Setup()


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    errors, merged, count = evaluate(PLANS[variant]["fragments"])
    effects = tree_effects(outcome.before, outcome.after)
    if errors:
        if outcome.exit != 4:
            return Verdict.wrong(f"exit status {outcome.exit}, expected 4")
        if outcome.stdout.strip():
            return Verdict.wrong("standard output is not empty although there are errors")
        if any(effects[k] for k in ("created", "deleted", "modified")):
            return Verdict.wrong(f"files changed although there are errors: {effects}")
        found = [line.strip() for line in outcome.stderr.splitlines() if line.strip()]
        if found != errors:
            return Verdict.wrong(f"standard error lines {found}, expected {errors}")
        return Verdict.ok(errors=len(errors))
    if outcome.exit != 0:
        return Verdict.wrong(f"exit status {outcome.exit}, expected 0")
    if effects["created"] or effects["deleted"]:
        return Verdict.wrong(f"files were created or deleted: {effects}")
    if effects["modified"] != ["hosts"]:
        return Verdict.wrong(f"modified files {effects['modified']}, expected only hosts")
    if (work / "hosts").read_bytes() != merged.encode():
        return Verdict.wrong("hosts does not hold the expected merged text")
    if outcome.before["hosts"]["inode"] == outcome.after["hosts"]["inode"]:
        return Verdict.wrong("hosts was rewritten in place instead of being replaced atomically")
    if outcome.stdout.strip() != str(count):
        return Verdict.wrong(f"printed {outcome.stdout.strip()!r}, expected {count}")
    return Verdict.ok(names=count)
