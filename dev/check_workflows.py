"""Validate the GitHub workflow files and the repository commands they name.

PyYAML is not in the gate image, so the files are read by a small parser for
the block-style subset the workflows use: mappings, sequences, block scalars,
quoted and plain scalars, one-line flow sequences and comments.
"""

import glob
import re
import shlex
import sys
from pathlib import Path


class YamlError(ValueError):
    pass


_KEY = re.compile(r"""^([^\s'"\[{#&*!|>%@`-][^:]*?|-[^\s:][^:]*?):(?:\s+(.*))?$""")
_BLOCK = re.compile(r"^[|>][+-]?[0-9]?$")


def _plain(value: str) -> str:
    for marker in (" #", "\t#"):
        value = value.split(marker, 1)[0]
    return value.rstrip()


def _scalar(value: str, line: int) -> object:
    if value.startswith(("'", '"')):
        end = value.rfind(value[0])
        tail = value[end + 1:].strip()
        if end == 0 or (tail and not tail.startswith("#")):
            raise YamlError(f"line {line}: unterminated or trailing text after quoted scalar")
        return value[1:end]
    value = _plain(value)
    if value.startswith("["):
        if not value.endswith("]"):
            raise YamlError(f"line {line}: unterminated flow sequence")
        inner = value[1:-1].strip()
        return [item.strip() for item in inner.split(",")] if inner else []
    if value.startswith("{") and value.endswith("}") and ":" in value:
        raise YamlError(f"line {line}: flow mappings are outside the supported subset")
    return value


class _Reader:
    def __init__(self, text: str):
        self.lines = text.split("\n")
        self.pos = 0

    def peek(self) -> tuple[int, str] | None:
        while self.pos < len(self.lines):
            raw = self.lines[self.pos]
            stripped = raw.strip()
            if stripped == "" or stripped.startswith("#"):
                self.pos += 1
                continue
            lead = raw[: len(raw) - len(raw.lstrip())]
            if "\t" in lead:
                raise YamlError(f"line {self.pos + 1}: tab in indentation")
            return len(lead), stripped
        return None

    def node(self, indent: int) -> object:
        _, content = self.peek()
        if content == "-" or content.startswith("- "):
            return self.sequence(indent)
        return self.mapping(indent)

    def mapping(self, indent: int) -> dict:
        result: dict = {}
        while (head := self.peek()) is not None:
            here, content = head
            if here < indent:
                break
            if here > indent:
                raise YamlError(f"line {self.pos + 1}: unexpected indentation")
            if content == "-" or content.startswith("- "):
                break
            match = _KEY.match(content)
            if match is None:
                raise YamlError(f"line {self.pos + 1}: expected `key: value`")
            key, value = match.group(1), match.group(2)
            if key in result:
                raise YamlError(f"line {self.pos + 1}: duplicate key `{key}`")
            line = self.pos + 1
            self.pos += 1
            if value is None or _plain(value) == "":
                following = self.peek()
                if following is None or following[0] < indent:
                    result[key] = None
                elif following[0] > indent:
                    result[key] = self.node(following[0])
                elif following[1] == "-" or following[1].startswith("- "):
                    result[key] = self.sequence(indent)
                else:
                    result[key] = None
            elif _BLOCK.match(value):
                result[key] = self.block(indent, folded=value[0] == ">")
            else:
                result[key] = _scalar(value, line)
        return result

    def sequence(self, indent: int) -> list:
        result: list = []
        while (head := self.peek()) is not None:
            here, content = head
            if here != indent or not (content == "-" or content.startswith("- ")):
                if here > indent:
                    raise YamlError(f"line {self.pos + 1}: unexpected indentation")
                break
            rest = content[1:].lstrip()
            if rest == "":
                self.pos += 1
                following = self.peek()
                if following is None or following[0] <= indent:
                    result.append(None)
                else:
                    result.append(self.node(following[0]))
                continue
            inner = indent + (len(content) - len(rest))
            if _KEY.match(rest) and not rest.startswith(("'", '"')):
                self.lines[self.pos] = " " * inner + rest
                result.append(self.mapping(inner))
            else:
                line = self.pos + 1
                self.pos += 1
                result.append(_scalar(rest, line))
        return result

    def block(self, indent: int, folded: bool) -> str:
        body: list[str] = []
        floor = None
        while self.pos < len(self.lines):
            raw = self.lines[self.pos]
            if raw.strip() == "":
                body.append("")
                self.pos += 1
                continue
            lead = len(raw) - len(raw.lstrip())
            if lead <= indent:
                break
            floor = lead if floor is None else min(floor, lead)
            body.append(raw)
            self.pos += 1
        while body and body[-1] == "":
            body.pop()
        text = [line[floor:] if line else "" for line in body] if floor is not None else []
        return (" " if folded else "\n").join(text)


def parse(text: str) -> object:
    reader = _Reader(text)
    head = reader.peek()
    if head is None:
        raise YamlError("empty document")
    document = reader.node(head[0])
    if reader.peek() is not None:
        raise YamlError(f"line {reader.pos + 1}: content after the document")
    return document


def _dev_commands(main: str) -> dict[str, set[str] | None]:
    commands: dict[str, set[str] | None] = {}
    inside = False
    for line in main.splitlines():
        if line.strip() == "commands:":
            inside = True
            continue
        if inside and line.strip() == "":
            break
        if inside:
            match = re.match(r"\s+(\S+)(?: ([a-z][a-z|-]*))?(?: |$)", line)
            if match is None:
                raise YamlError(f"dev/main.xsh help line {line!r} is not a command")
            commands[match.group(1)] = set(match.group(2).split("|")) if match.group(2) else None
    return commands


def _make_targets(makefile: str) -> set[str]:
    return set(re.findall(r"^([A-Za-z0-9_.-]+)\s*:(?!=)", makefile, flags=re.MULTILINE))


def _logical_lines(script: str) -> list[str]:
    return [line.strip() for line in script.replace("\\\n", " ").splitlines() if line.strip() and not line.strip().startswith("#")]


def _command_problems(root: Path, label: str, script: str) -> list[str]:
    problems: list[str] = []
    dev = _dev_commands((root / "dev/main.xsh").read_text())
    targets = _make_targets((root / "Makefile").read_text()) if (root / "Makefile").exists() else set()
    for line in _logical_lines(script):
        try:
            tokens = shlex.split(line)
        except ValueError:
            continue
        for index, token in enumerate(tokens):
            rest = tokens[index + 1:]
            starts = index == 0 or tokens[index - 1] in ("&&", "||", ";", "|", "then", "do")
            if token == "cargo" and rest[:1] == ["dev"]:
                name = rest[1] if len(rest) > 1 else ""
                action = rest[2] if len(rest) > 2 and not rest[2].startswith("-") else None
                if name not in dev:
                    problems.append(f"{label}: `cargo dev {name}` is not a dev command")
                elif action is not None and dev[name] is not None and action not in dev[name]:
                    problems.append(f"{label}: `cargo dev {name} {action}` is not a dev command")
            elif token == "make" and starts:
                names = [word for word in rest if not word.startswith("-") and "=" not in word]
                for name in names:
                    if name not in targets:
                        problems.append(f"{label}: `make {name}` names no Makefile target")
            elif token in ("python3", "python") and starts:
                problems += _python_problems(root, label, rest)
            elif token in ("sh", "bash") and starts and rest and not rest[0].startswith("-"):
                if "$" not in rest[0] and not (root / rest[0]).is_file():
                    problems.append(f"{label}: script {rest[0]} does not exist")
    return problems


def _python_problems(root: Path, label: str, args: list[str]) -> list[str]:
    args = [arg for arg in args if arg != "-B"]
    if args[:1] == ["-m"] and len(args) > 1:
        if args[1] != "unittest":
            return []
        problems: list[str] = []
        rest = args[2:]
        if rest[:1] == ["discover"]:
            start = rest[rest.index("-s") + 1] if "-s" in rest else "."
            pattern = rest[rest.index("-p") + 1] if "-p" in rest else "test*.py"
            if not glob.glob(str(root / start / pattern)):
                problems.append(f"{label}: unittest discovery {start}/{pattern} finds no file")
            return problems
        for name in rest:
            if name.startswith("-") or "$" in name:
                continue
            path = Path(*name.split("."))
            if not (root / path).with_suffix(".py").is_file() and not (root / path / "__init__.py").is_file():
                parts = name.split(".")
                while parts and not (root / Path(*parts)).with_suffix(".py").is_file():
                    parts.pop()
                if not parts:
                    problems.append(f"{label}: unittest module {name} does not exist")
        return problems
    if args and not args[0].startswith("-") and "$" not in args[0] and not (root / args[0]).is_file():
        return [f"{label}: script {args[0]} does not exist"]
    return []


def problems(root: Path) -> list[str]:
    found: list[str] = []
    files = sorted((root / ".github/workflows").glob("*.yml"))
    if not files:
        return [".github/workflows: no workflow file"]
    for path in files:
        label = path.relative_to(root).as_posix()
        try:
            document = parse(path.read_text())
        except YamlError as error:
            found.append(f"{label}: {error}")
            continue
        if not isinstance(document, dict) or not {"name", "on", "jobs"} <= document.keys():
            found.append(f"{label}: expected top-level name, on and jobs")
            continue
        jobs = document["jobs"]
        if not isinstance(jobs, dict) or not jobs:
            found.append(f"{label}: jobs must be a non-empty mapping")
            continue
        for job_id, job in jobs.items():
            where = f"{label} job {job_id}"
            if not isinstance(job, dict) or "runs-on" not in job or not isinstance(job.get("steps"), list):
                found.append(f"{where}: needs runs-on and a steps sequence")
                continue
            for number, step in enumerate(job["steps"], 1):
                if not isinstance(step, dict) or not ("run" in step or "uses" in step):
                    found.append(f"{where} step {number}: needs run or uses")
                elif isinstance(step.get("run"), str):
                    found += _command_problems(root, f"{where} step {number}", step["run"])
    return found


def main(argv: list[str]) -> int:
    root = Path(argv[1]) if len(argv) > 1 else Path(__file__).resolve().parent.parent
    found = problems(root)
    for line in found:
        print(line, file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
