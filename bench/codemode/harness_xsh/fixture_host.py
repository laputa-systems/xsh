"""Runs a task fixture's setup or judge for the XSH judge; the fixtures stay Python.

Usage:
  fixture_host.py setup TASK_DIR VARIANT WORK STDIN_PATH
  fixture_host.py judge TASK_DIR VARIANT WORK OUTCOME_PATH
"""
import importlib.util
import json
import sys
from pathlib import Path

HARNESS = Path(__file__).resolve().parent.parent / "harness"
sys.path.insert(0, str(HARNESS))

from fixtures import Outcome  # noqa: E402


def load(task_dir: Path):
    task_id = json.loads((task_dir / "task.json").read_text())["id"]
    spec = importlib.util.spec_from_file_location(f"fixture_{task_id.replace('-', '_')}", task_dir / "fixture.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def setup(task_dir: Path, variant: str, work: Path, stdin_path: Path) -> dict:
    found = load(task_dir).setup(variant, work)
    if found.stdin is not None:
        stdin_path.write_bytes(found.stdin)
    return {
        "argv": found.argv,
        "env": [[key, value] for key, value in found.env.items()],
        "stdin": None if found.stdin is None else found.stdin.decode(errors="replace"),
        "responses": found.responses,
    }


def judge(task_dir: Path, variant: str, work: Path, outcome_path: Path) -> dict:
    data = json.loads(outcome_path.read_text())
    outcome = Outcome(
        data["exit"], data["stdout"], data["stderr"], data["timed_out"], data["calls"], data["before"], data["after"],
    )
    return load(task_dir).judge(variant, work, outcome).to_json()


def main() -> int:
    command, task_dir, variant, work, extra = sys.argv[1:]
    action = setup if command == "setup" else judge if command == "judge" else None
    if action is None:
        print(f"unknown command {command}", file=sys.stderr)
        return 2
    print(json.dumps(action(Path(task_dir), variant, Path(work), Path(extra))))
    return 0


if __name__ == "__main__":
    sys.exit(main())
