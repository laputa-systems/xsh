"""Replays recorded rejected first programs with alternative checker feedback and scores the next program.

Each case is a recorded XSH trial whose first program the checker rejected. For every variant
(a directory holding each rejected program as NAME.program.txt, kept as text so lint does not
read it as source, and NAME.<variant>.txt feedback files) and sample, the author receives the trial's
recorded first prompt, its first program and that feedback in the standard repair prompt, and
the reply is judged as a second program would be.
"""
import argparse
import json
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import evaluate
import manifest
import model
import prompts
import tasks


def replay(case: dict, variant: str, sample: int, cases: Path, out: Path, backoff: model.Backoff,
           agent_dir: Path) -> dict:
    trial_dir = Path(case["dir"])
    original = (trial_dir / "prompt-0.md").read_text()
    code = (cases / f"{case['id']}.program.txt").read_text().rstrip("\n")
    feedback = (cases / f"{case['id']}.{variant}.txt").read_text().strip()
    prompt = prompts.repair_prompt(original, [(code, feedback)], "xsh")
    directory = out / variant / f"{case['id']}-{sample}"
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "prompt.md").write_text(prompt)
    with tempfile.TemporaryDirectory(prefix="sx-luna-author-") as room:
        reply, source = model.ask_luna_with_backoff(prompt, Path(room), directory / "events.jsonl", backoff, agent_dir)
    attestation = model.luna_attestation(reply, source, synthetic=False)
    (directory / "reply.md").write_text(reply.text)
    row = {"case": case["id"], "task": case["task"], "variant": variant, "sample": sample,
           "attestation": attestation["status"], "usage": reply.to_json()["usage"], "prompt_chars": len(prompt)}
    if attestation["status"] != "attested":
        return {**row, "status": "unscored", "codes": []}
    program, _ = prompts.extract(reply.text, "xsh")
    task = tasks.load(case["split"], [case["task"]])[0]
    evaluation = evaluate.evaluate("xsh", task, program, directory / "attempt")
    return {**row, "status": evaluation.status, "codes": evaluation.diagnostic_codes}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cases", required=True, help="directory with cases.json and per-case feedback files")
    parser.add_argument("--variant", action="append", required=True)
    parser.add_argument("--samples", type=int, default=2)
    parser.add_argument("--jobs", type=int, default=6)
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    manifest.verify_toolchain()
    manifest.verify_images()
    root = Path(args.cases)
    cases = json.loads((root / "cases.json").read_text())
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    agent_dir = model.luna_agent_dir(out / "luna-agent")
    backoff = model.Backoff()
    lock = threading.Lock()
    rows: list[dict] = []
    jobs = [(c, v, s) for s in range(args.samples) for c in cases for v in args.variant]

    def one(job: tuple[dict, str, int]) -> None:
        case, variant, sample = job
        row = replay(case, variant, sample, root / "cases", out, backoff, agent_dir)
        with lock:
            rows.append(row)
            (out / "rows.json").write_text(json.dumps(rows, indent=1) + "\n")
            print(f"{row['variant']:<9} {row['case']:<40} {row['status']}", flush=True)

    with ThreadPoolExecutor(args.jobs) as pool:
        list(pool.map(one, jobs))
    for variant in args.variant:
        mine = [r for r in rows if r["variant"] == variant and r["status"] != "unscored"]
        correct = sum(r["status"] == "correct" for r in mine)
        rejected = sum(r["status"] == "rejected" for r in mine)
        tokens = sum((r["usage"].get("total") or 0) for r in mine)
        print(f"{variant}: {correct}/{len(mine)} correct, {rejected} rejected again, {tokens} tokens")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
