import hashlib
from pathlib import Path

from fixtures import Outcome, Setup, Verdict, symlink, write

BINARY = b"\x00\xffdata\n"


def as_bytes(content: str | bytes) -> bytes:
    return content if isinstance(content, bytes) else content.encode()


PLANS = {
    "public": {
        "src_files": {"app/app.js": "console.log('hi');\n"},
        "src_dirs": [],
        "src_links": {},
        "dest_files": {},
        "dest_dirs": [],
        "dest_links": {},
        "manifest": "# install the app\n\ndir bin 0755\nfile bin/app app/app.js 0644\nlink bin/current ../bin/app\n",
    },
    "existing": {
        "src_files": {"src.txt": "new contents\n"},
        "src_dirs": [],
        "src_links": {},
        "dest_files": {"old.txt": "old contents\n"},
        "dest_dirs": ["taken"],
        "dest_links": {"link": "nowhere"},
        "manifest": "file old.txt src.txt 0644\ndir taken 0755\nlink link ../other\nfile fresh.txt src.txt 0644\n",
    },
    "structure": {
        "src_files": {"src.txt": "payload\n"},
        "src_dirs": [],
        "src_links": {},
        "dest_files": {"blocker": "i am a file\n"},
        "dest_dirs": ["realdir"],
        "dest_links": {"alias": "realdir"},
        "manifest": "dir base 0755\ndir base/child 0755\nfile base/child/ok.txt src.txt 0644\nfile missing/child.txt src.txt 0644\nfile blocker/child.txt src.txt 0644\nfile ../outside.txt src.txt 0644\nfile /abs.txt src.txt 0644\nfile alias/child.txt src.txt 0644\ndir alias/sub 0755\ndir a//b 0755",
    },
    "sources": {
        "src_files": {"real.txt": "real source\n"},
        "src_dirs": ["folder"],
        "src_links": {"link.txt": "real.txt"},
        "dest_files": {},
        "dest_dirs": [],
        "dest_links": {},
        "manifest": "file a.txt real.txt 0644\nfile missing.txt absent.txt 0644\nfile dir.txt folder 0644\nfile link.txt link.txt 0644\nfile unsafe.txt ../outside.txt 0644\nfile after.txt real.txt 0644",
    },
    "perms": {
        "src_files": {"data.bin": BINARY},
        "src_dirs": [],
        "src_links": {},
        "dest_files": {},
        "dest_dirs": [],
        "dest_links": {},
        "manifest": "dir locked 0700\ndir group 0750\nfile locked/secret.txt data.bin 0600\nfile group/read.txt data.bin 0444\nfile run.sh data.bin 0750\ndir compact 755\nfile compact/entry.txt data.bin 640\nlink bin /absolute/../weird/target\n",
    },
    "empty": {
        "src_files": {},
        "src_dirs": [],
        "src_links": {},
        "dest_files": {},
        "dest_dirs": [],
        "dest_links": {},
        "manifest": "# nothing to install\n\n# still nothing\n",
    },
}


def safe_path(text: str) -> bool:
    if text == "":
        return False
    return all(part not in ("", ".", "..") for part in text.split("/"))


def parents_ok(state: dict, path: str) -> bool:
    parts = path.split("/")
    for index in range(len(parts) - 1):
        entry = state.get("/".join(parts[: index + 1]))
        if entry is None or entry[0] != "dir":
            return False
    return True


def plan(variant: str) -> dict:
    spec = PLANS[variant]
    src: dict[str, tuple] = {}
    for path, content in spec["src_files"].items():
        src[path] = ("file", as_bytes(content))
    for path in spec["src_dirs"]:
        src[path] = ("dir",)
    for path, target in spec["src_links"].items():
        src[path] = ("symlink", target)

    state: dict[str, tuple] = {}
    for path, content in spec["dest_files"].items():
        state[path] = ("file", as_bytes(content), 0o644)
    for path in spec["dest_dirs"]:
        state[path] = ("dir", 0o755)
    for path, target in spec["dest_links"].items():
        state[path] = ("symlink", target)

    reports: list[str] = []
    changes: dict[str, tuple] = {}
    failed = False
    for raw in spec["manifest"].split("\n"):
        if raw == "" or raw.startswith("#"):
            continue
        parts = raw.split(" ")
        kind, rel = parts[0], parts[1]
        if not safe_path(rel):
            reports.append(f"refused {rel} bad-path")
            failed = True
        elif rel in state:
            reports.append(f"refused {rel} exists")
            failed = True
        elif not parents_ok(state, rel):
            reports.append(f"refused {rel} parent")
            failed = True
        elif kind == "dir":
            mode = int(parts[2], 8)
            state[rel] = ("dir", mode)
            changes[rel] = state[rel]
            reports.append(f"installed dir {rel}")
        elif kind == "file":
            source = parts[2]
            if not safe_path(source) or src.get(source, ("missing",))[0] != "file":
                reports.append(f"refused {rel} source")
                failed = True
            else:
                mode = int(parts[3], 8)
                state[rel] = ("file", src[source][1], mode)
                changes[rel] = state[rel]
                reports.append(f"installed file {rel}")
        elif kind == "link":
            state[rel] = ("symlink", parts[2])
            changes[rel] = state[rel]
            reports.append(f"installed link {rel}")

    return {
        "exit": 4 if failed else 0,
        "stdout": "".join(f"{line}\n" for line in reports),
        "state": state,
        "changes": changes,
    }


def setup(variant: str, work: Path) -> Setup:
    spec = PLANS[variant]
    (work / "src").mkdir(parents=True, exist_ok=True)
    (work / "dest").mkdir(parents=True, exist_ok=True)
    for path, content in spec["src_files"].items():
        write(work, f"src/{path}", content)
    for path in spec["src_dirs"]:
        (work / "src" / path).mkdir(parents=True, exist_ok=True)
    for path, target in spec["src_links"].items():
        symlink(work, f"src/{path}", target)
    for path, content in spec["dest_files"].items():
        write(work, f"dest/{path}", content, mode=0o644)
    for path in spec["dest_dirs"]:
        target = work / "dest" / path
        target.mkdir(parents=True, exist_ok=True)
        target.chmod(0o755)
    for path, target in spec["dest_links"].items():
        symlink(work, f"dest/{path}", target)
    write(work, "manifest.txt", spec["manifest"])
    return Setup(argv=[])


def judge(variant: str, work: Path, outcome: Outcome) -> Verdict:
    wanted = plan(variant)
    if outcome.exit != wanted["exit"]:
        return Verdict.wrong(f"exit status {outcome.exit}, expected {wanted['exit']}")
    if outcome.stdout != wanted["stdout"]:
        return Verdict.wrong("the printed report differs from the expected report")
    if outcome.stderr != "":
        return Verdict.wrong("the program wrote to standard error")

    expected_keys = set(outcome.before) | {f"dest/{path}" for path in wanted["changes"]}
    if set(outcome.after) != expected_keys:
        extra = sorted(set(outcome.after) - expected_keys)
        missing = sorted(expected_keys - set(outcome.after))
        return Verdict.wrong(f"the destination tree differs: extra {extra}, missing {missing}")

    for path, info in outcome.before.items():
        if not path.startswith("dest/"):
            if outcome.after[path] != info:
                return Verdict.wrong(f"{path} changed")
            continue
        rel = path[len("dest/"):]
        if rel not in wanted["changes"] and outcome.after[path] != info:
            return Verdict.wrong(f"dest/{rel} changed although it was refused or left alone")

    for rel, entry in wanted["changes"].items():
        info = outcome.after[f"dest/{rel}"]
        if entry[0] == "dir":
            if info.get("kind") != "dir" or info.get("mode") != entry[1]:
                return Verdict.wrong(f"dest/{rel} is not a directory with mode {octal(entry[1])}")
        elif entry[0] == "symlink":
            if info.get("kind") != "symlink" or info.get("target") != entry[1]:
                return Verdict.wrong(f"dest/{rel} is not a symbolic link to the written target")
        else:
            _, data, mode = entry
            if (
                info.get("kind") != "file"
                or info.get("mode") != mode
                or info.get("size") != len(data)
                or info.get("sha256") != hashlib.sha256(data).hexdigest()
            ):
                return Verdict.wrong(f"dest/{rel} does not hold the expected bytes and mode {octal(mode)}")
    return Verdict.ok(installed=len(wanted["changes"]))


def octal(mode: int) -> str:
    return f"{mode:04o}"
