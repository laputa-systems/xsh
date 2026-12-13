"""Re-judges every recorded program of a Luna run with the Python harness, for comparison with the XSH judge.

Usage: CODEMODE_TOOLCHAIN=DIR python3 python_rejudge.py RUN OUT [JOBS]

Writes OUT/trials/TASK/CONDITION-SAMPLE/judged.json in the layout rejudge.xsh reads with --judged.
"""
import hashlib
import json
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "harness"))

import evaluate  # noqa: E402
import tasks  # noqa: E402
from config import TASKS, TOOLCHAIN  # noqa: E402


def task_of(task_id: str) -> tasks.Task:
    found = [d for d in TASKS.iterdir() if (d / task_id / "task.json").is_file()]
    if len(found) != 1:
        raise ValueError(f"no single task directory for {task_id}")
    return tasks.load(found[0].name, [task_id])[0]


def judge_cell(run: Path, out: Path, item: dict) -> str:
    cell = Path("trials") / item["task"] / f"{item['condition']}-{item['sample']}"
    target = out / cell
    judged = target / "judged.json"
    if judged.exists():
        return item["cell"]
    record = json.loads((run / cell / "trial.json").read_text())
    task = task_of(record["task"])
    attempts = []
    for attempt in record["attempts"]:
        evaluation = None
        if attempt["code_file"] is not None:
            code = (run / cell / attempt["code_file"]).read_text().rstrip("\n")
            found = evaluate.evaluate(record["arm"], task, code, target / f"attempt-{attempt['index']}")
            evaluation = found.to_json()
        attempts.append({"index": attempt["index"], "evaluation": evaluation})
    judged.write_text(json.dumps({"cell": record["cell"], "attempts": attempts}, indent=2))
    return item["cell"]


def main() -> int:
    run, out = Path(sys.argv[1]), Path(sys.argv[2])
    jobs = int(sys.argv[3]) if len(sys.argv) > 3 else 4
    plan = json.loads((run / "luna-plan.json").read_text())
    for name, expected in plan["toolchain_expected"].items():
        digest = hashlib.sha256((TOOLCHAIN / name).read_bytes()).hexdigest()
        if digest != expected:
            print(f"{TOOLCHAIN / name} has SHA-256 {digest}; the plan pins {expected}", file=sys.stderr)
            return 2
    with ThreadPoolExecutor(jobs) as pool:
        for cell in pool.map(lambda item: judge_cell(run, out, item), plan["schedule"]):
            print(cell, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
