import argparse
import json
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import contexts
import evaluate
import guidecheck
import manifest
import model
import prompts
import report
import session
import smoke
import tasks
import trial
from config import RUNS, XSH_IMAGE

ARMS = ("xsh", "ts")


def references(args: argparse.Namespace) -> int:
    manifest.verify_toolchain()
    manifest.verify_images()
    out = RUNS / "qualification" / time.strftime("%Y%m%dT%H%M%S")
    good = True
    rows = []
    for task in tasks.load(args.split, args.task):
        try:
            prompts.xsh_api_facts(task.data["xsh_api"])
        except RuntimeError as missing:
            good = False
            print(f"{task.id:28} xsh_api selectors do not all resolve: {missing}", flush=True)
        for arm in args.arm or ARMS:
            started = time.perf_counter()
            result = evaluate.evaluate(arm, task, task.reference(arm), out / task.id / f"reference-{arm}")
            seconds = time.perf_counter() - started
            ok = result.status == "correct"
            good &= ok
            rows.append({"task": task.id, "arm": arm, "status": result.status, "detail": result.detail,
                         "variants": len(result.variants), "seconds": round(seconds, 1)})
            print(f"{task.id:28} {arm:3} {result.status:8} variants {len(result.variants)} {seconds:6.1f}s "
                  f"{result.detail or ''}{(' ' + (result.feedback or '')[:400]) if not ok else ''}", flush=True)
    (out / "references.json").write_text(json.dumps(rows, indent=2))
    print(f"records: {out}")
    return 0 if good else 1


def judges(args: argparse.Namespace) -> int:
    manifest.verify_toolchain()
    out = RUNS / "qualification" / time.strftime("%Y%m%dT%H%M%S") / "wrong"
    good = True
    rows = []
    for task in tasks.load(args.split, args.task):
        programs = task.wrong_programs()
        if not programs:
            print(f"{task.id:28} has no wrong programs")
            good = False
        for name, arm, code in programs:
            result = evaluate.evaluate(arm, task, code, out / task.id / f"{arm}-{name}")
            rejected_by_judge = result.status == "wrong"
            good &= rejected_by_judge
            rows.append({"task": task.id, "program": name, "arm": arm, "status": result.status, "detail": result.detail})
            mark = "rejected" if rejected_by_judge else "NOT REJECTED BY THE JUDGE"
            print(f"{task.id:28} {arm:3} {name:28} {result.status:8} {mark}: {result.detail[:300]}", flush=True)
    out.mkdir(parents=True, exist_ok=True)
    (out / "judges.json").write_text(json.dumps(rows, indent=2))
    print(f"records: {out}")
    return 0 if good else 1


def show_prompt(args: argparse.Namespace) -> int:
    task = tasks.load(args.split, [args.task[0]])[0]
    print(prompts.initial_prompt(task, prompts.CONDITIONS[args.condition]), end="")
    return 0


def run_cells(args: argparse.Namespace) -> int:
    out = Path(args.out).resolve()
    if args.resume:
        loaded = manifest.load(out)
    else:
        selected = tasks.load(args.split, args.task)
        loaded = manifest.create(out, args.phase, selected, args.condition, args.samples, args.seed, args.jobs, args.split)
    manifest.verify_toolchain()
    manifest.verify_images()
    by_id = {t.id: t for t in tasks.load(loaded["split"], sorted(loaded["tasks"]))}
    for task_id, digest in loaded["tasks"].items():
        if by_id[task_id].digest() != digest:
            raise RuntimeError(f"{task_id} changed since the manifest was written")
    pending = []
    for cell in loaded["schedule"]:
        if args.limit is not None and len(pending) >= args.limit:
            break
        if args.resume and args.task and cell["task"] not in args.task:
            continue
        if args.resume and args.only_sample is not None and cell["sample"] != args.only_sample:
            continue
        record = trial.load(trial.trial_directory(out, cell["task"], cell["condition"], cell["sample"]) / "trial.json")
        if record is not None and record.state == "done":
            continue
        if record is not None and record.state == "infra-error" and not args.retry_infra:
            continue
        if record is not None and record.state == "infra-error":
            directory = trial.trial_directory(out, cell["task"], cell["condition"], cell["sample"])
            kept = out / "discarded" / cell["task"] / f"{directory.name}-infra-{int(time.time())}"
            kept.parent.mkdir(parents=True, exist_ok=True)
            directory.rename(kept)
        pending.append(cell)
    manifest.log_event(out, {"event": "start", "pending": len(pending), "jobs": args.jobs, "resume": args.resume,
                             "retry_infra": args.retry_infra, "harness": manifest.harness_revision()})
    backoff = model.Backoff()
    stopped = None

    def one(cell: dict) -> str:
        condition = prompts.CONDITIONS[cell["condition"]]
        expected = loaded["contexts"][cell["condition"]]
        record = trial.run_trial(
            by_id[cell["task"]], condition, cell["sample"], out, backoff, None if expected is None else expected["sha256"],
        )
        statuses = [a.status for a in record.attempts]
        return f"{cell['order']:3} {cell['cell']:44} {record.state:11} {statuses}"

    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futures = [pool.submit(one, cell) for cell in pending]
        for future in futures:
            try:
                print(future.result(), flush=True)
            except model.ProviderUnavailable as unavailable:
                stopped = str(unavailable)
                print(f"provider unavailable: {unavailable}", flush=True)
                for other in futures:
                    other.cancel()
    manifest.log_event(out, {"event": "stop", "provider_stop": stopped, "backoff": backoff.log})
    return 3 if stopped else 0


def context(args: argparse.Namespace) -> int:
    built = contexts.build_baseline()
    path = contexts.baseline_path()
    if args.write:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(built)
    frozen = path.read_text() if path.exists() else None
    if frozen != built:
        print(f"{path} differs from the baseline the selection rule builds; rebuild with --write")
        return 1
    print(f"baseline {path.name}: sha256 {contexts.digest(built)}, {len(built.encode())} bytes")
    for name in prompts.AUTHORED_GUIDES:
        other = path.parent / name
        if other.exists():
            text = other.read_text()
            print(f"{name}: sha256 {contexts.digest(text)}, {len(text.encode())} bytes")
    selected = path.parent / "selected.md"
    published = contexts.agent_context_path()
    selected_text = selected.read_text()
    recorded = json.loads(contexts.held_manifest_path().read_text())["contexts"]["xsh-selected"]
    if recorded != {"file": selected.name, "sha256": contexts.digest(selected_text), "bytes": len(selected_text.encode())}:
        print("selected.md differs from the held-out manifest")
        return 1
    published_text = contexts.published_body(published.read_text())
    if published_text == selected_text:
        print("docs/agent-context.md matches the frozen selected context")
    else:
        print("docs/agent-context.md differs from the frozen selected context; run cargo dev docs check to validate it")
    return 0


def measure_contexts(args: argparse.Namespace) -> int:
    out = RUNS / "measure" / time.strftime("%Y%m%dT%H%M%S")
    out.mkdir(parents=True)
    instruction = "Reply with only the word OK."
    rows = []
    texts = {"none": ""}
    for name in args.context:
        texts[name] = (contexts.baseline_path().parent / name).read_text()
    measured = {}
    for name, text in texts.items():
        prompt = f"{text.rstrip()}\n\n{instruction}\n" if text else instruction + "\n"
        reply = model.ask(prompt, out, out / f"{name}.events.jsonl")
        measured[name] = reply.usage.input
        rows.append({"context": name, "bytes": len(text.encode()), "input": reply.usage.input,
                     "cache_read": reply.usage.cache_read, "error": reply.error})
    for row in rows:
        base = measured["none"]
        row["context_tokens"] = None if row["input"] is None or base is None else row["input"] - base
        print(f"{row['context']:14} {row['bytes']:7} bytes  input {row['input']}  context tokens {row['context_tokens']}")
    (out / "measure.json").write_text(json.dumps(rows, indent=2))
    print(f"records: {out}")
    return 0


def isolation(args: argparse.Namespace) -> int:
    manifest.verify_toolchain()
    probes = Path(__file__).resolve().parent.parent / "probes"
    out = RUNS / "qualification" / time.strftime("%Y%m%dT%H%M%S") / "isolation"
    task = tasks.load("dev", [args.task])[0]
    for arm, name in (("xsh", "isolation.xsh"), ("ts", "isolation.mts")):
        result = evaluate.evaluate(arm, task, (probes / name).read_text(), out / arm)
        public = result.variants[0] if result.variants else None
        print(f"## {arm} probe in the {task.id} boundary (check: {result.check['exit'] if result.check else None})")
        print(public.execution["stdout"] if public else result.feedback)
    print(f"records: {out}")
    return 0


def verify_guide(args: argparse.Namespace) -> int:
    try:
        manifest.verify_toolchain()
        manifest.image_id(XSH_IMAGE)
    except (OSError, RuntimeError) as unavailable:
        print(f"guide verification blocked: {unavailable}", file=sys.stderr)
        return 2
    results = guidecheck.verify(args.context)
    for result in results:
        print(f"{'ok  ' if result.ok else 'FAIL'} {result.name:40} {result.detail}")
    failed = sum(not r.ok for r in results)
    print(f"{len(results) - failed} of {len(results)} guide checks hold")
    return 1 if failed else 0


def run_sessions(args: argparse.Namespace) -> int:
    out = Path(args.out).resolve()
    if args.resume:
        loaded = manifest.load(out)
    else:
        selected = tasks.load(args.split, args.task)
        loaded = manifest.create(out, "sessions", selected, args.condition, args.samples, args.seed, 1, args.split)
    manifest.verify_toolchain()
    manifest.verify_images()
    by_id = {t.id: t for t in tasks.load(loaded["split"], sorted(loaded["tasks"]))}
    for task_id, digest in loaded["tasks"].items():
        if by_id[task_id].digest() != digest:
            raise RuntimeError(f"{task_id} changed since the manifest was written")
    status = 0
    backoff = model.Backoff()
    for cell in loaded["schedule"]:
        directory = session.session_directory(out, cell["task"], cell["condition"], cell["sample"])
        record_path = directory / "session.json"
        if record_path.exists():
            previous = json.loads(record_path.read_text())
            if previous["state"] == "done":
                continue
            kept = directory.with_name(f"{directory.name}.interrupted-{int(time.time())}")
            directory.rename(kept)
        elif directory.exists():
            directory.rename(directory.with_name(f"{directory.name}.incomplete-{int(time.time())}"))
        expected = loaded["contexts"][cell["condition"]]
        record = session.run_session(
            by_id[cell["task"]], prompts.CONDITIONS[cell["condition"]], cell["sample"], out,
            None if expected is None else expected["sha256"], backoff,
        )
        print(f"{cell['cell']:44} {record.state:11} {record.verdict:9} turns {len(record.turns)} tools {record.tools} "
              f"{record.elapsed_seconds:.0f}s stopped by {record.stopped_by}{' ERROR ' + record.error if record.error else ''}",
              flush=True)
        status |= 3 if record.state == "interrupted" else 0
    return status


def failures(args: argparse.Namespace) -> int:
    out = Path(args.out).resolve()
    for path in sorted(out.glob("trials/*/*/trial.json")):
        record = trial.load(path)
        if record is None:
            continue
        for attempt in record.attempts:
            if attempt.status == "correct" or (args.condition and record.condition not in args.condition):
                continue
            print(f"## {record.task}/{record.condition}/{record.sample}/{attempt.index} {attempt.status}")
            print(f"detail: {attempt.detail}")
            if attempt.feedback:
                print("feedback:")
                print(attempt.feedback)
            if attempt.code_file:
                print(f"```\n{(path.parent / attempt.code_file).read_text()}```")
            print()
    return 0


SUGGESTED = {
    "check.redundant-parens": "syntax/binding", "check.named-arg": "syntax/binding",
    "check.bare-print-ident": "syntax/binding", "parse.expected-ident": "syntax/binding",
    "check.standard-module-shadow": "syntax/binding", "check.return-outside-callable": "syntax/binding",
    "check.module-member": "missing/misunderstood API", "check.unknown-method": "missing/misunderstood API",
    "check.unknown-module-api": "missing/misunderstood API", "check.unresolved-name": "missing/misunderstood API",
    "check.try-result": "result/optional/error handling", "check.result-fallback": "result/optional/error handling",
    "check.type-mismatch": "result/optional/error handling",
}


def taxonomy_draft(args: argparse.Namespace) -> int:
    out = Path(args.out).resolve()
    entries = []
    for path in sorted(out.glob("trials/*/*/trial.json")):
        record = trial.load(path)
        if record is None:
            continue
        for attempt in record.attempts:
            if attempt.status == "correct":
                continue
            codes = (attempt.evaluation or {}).get("diagnostic_codes", [])
            if attempt.status in ("infra-error", "provider-error"):
                category = "harness/provider"
            elif codes:
                category = SUGGESTED.get(codes[0], "")
            else:
                category = ""
            entries.append({
                "cell": record.cell, "attempt": attempt.index, "condition": record.condition, "task": record.task,
                "status": attempt.status, "codes": codes, "category": category, "note": "",
            })
    print(json.dumps({"run": out.name, "attempts": entries}, indent=2))
    return 0


def render_report(args: argparse.Namespace) -> int:
    print(report.render([Path(p).resolve() for p in args.runs], args.taxonomy, args.thresholds), end="")
    return 0


MAX_EXCLUDED_IN_A_ROW = 3
LUNA_MAX_JOBS = 8


def luna_tasks(split: str, only: list[str] | None) -> list[tasks.Task]:
    if split == "dev":
        return tasks.load("dev", only or list(manifest.LUNA_DEV_TASKS))
    if split == "explore":
        found = [t for name in manifest.EXPLORE_SPLITS for t in tasks.load(name)]
        unknown = sorted(set(only or []) - {t.id for t in found})
        if unknown:
            raise ValueError(f"no explore task named {', '.join(unknown)}")
        return [t for t in found if not only or t.id in only]
    return tasks.load(split, only)


def stored_plan(out: Path) -> tuple[dict, dict]:
    plan = json.loads((out / "luna-plan.json").read_text())
    xsh = next(name for name in plan["contexts"] if name != "ts")
    expected = manifest.luna_plan(
        luna_tasks(plan["split"], list(plan["tasks"])), plan["split"], samples=plan["samples"], jobs=plan["jobs"],
        xsh=xsh,
    )
    return plan, expected


def plan_luna(args: argparse.Namespace) -> int:
    out = Path(args.out)
    plan = manifest.luna_plan(
        luna_tasks(args.split, args.task), args.split, samples=args.samples, jobs=args.jobs, xsh=args.xsh,
    )
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        print(f"{out} is not empty; use a fresh Luna output directory", file=sys.stderr)
        return 2
    path = out / "luna-plan.json"
    with path.open("x") as sink:
        json.dump(plan, sink, indent=2)
        sink.write("\n")
    print(f"{len(plan['schedule'])} planned cells at {path}; provider availability unverified")
    return 0


def report_luna(args: argparse.Namespace) -> int:
    out = Path(args.out)
    try:
        plan, expected = stored_plan(out)
    except (OSError, ValueError, KeyError, TypeError) as invalid:
        print(f"Luna report blocked: {invalid}", file=sys.stderr)
        return 2
    if plan != expected:
        print("Luna report blocked: the plan differs from the registered route, task, context, or budget", file=sys.stderr)
        return 2
    registration = manifest.preregistration(plan["split"]) if plan["split"] in manifest.PREREGISTERED_SPLITS else None
    rendered, complete = report.render_luna(out, plan, registration)
    print(rendered, end="")
    return 0 if complete else 2


def smoke_luna(args: argparse.Namespace) -> int:
    manifest.verify_toolchain()
    manifest.verify_images()
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        print(f"{out} is not empty; use a fresh smoke directory", file=sys.stderr)
        return 2
    plan = manifest.luna_plan(luna_tasks(args.split, None), args.split)
    selected = luna_tasks(args.split, args.task)
    (out / "smoke-plan.json").write_text(json.dumps(plan, indent=2) + "\n")
    rows = []
    xsh = next(name for name in plan["contexts"] if name != "ts")
    for case in smoke.cases(selected, xsh):
        row = smoke.run_case(case, out, plan)
        rows.append(row)
        smoke.write(out, rows)
        mark = "ok  " if row["passed"] else "FAIL"
        print(f"{mark} {row['task']:20} {row['condition']:12} {row['case']:28} "
              f"{'/'.join(row['observed']) or '-':18} {'' if row['passed'] else row['detail'][:200]}", flush=True)
    failed = sum(not row["passed"] for row in rows)
    print(f"{len(rows) - failed} of {len(rows)} smoke controls hold; records: {out} (synthetic, never scored)")
    return 0 if failed == 0 else 1


# A locked Secure Enclave identity makes vault get wait for the owner; pi then
# reports no key on every author call instead of failing the run once.
VAULT_UNLOCK_S = 20


def vault_key_readable() -> bool:
    try:
        read = subprocess.run(["vault", "get", "CODEX_API_KEY"], stdout=subprocess.DEVNULL,
                              stderr=subprocess.DEVNULL, timeout=VAULT_UNLOCK_S, check=False)
    except subprocess.TimeoutExpired:
        return False
    return read.returncode == 0


def run_luna(args: argparse.Namespace) -> int:
    out = Path(args.out)
    if args.resume:
        try:
            plan, expected = stored_plan(out)
        except (OSError, ValueError, KeyError, TypeError) as invalid:
            print(f"Luna trials blocked: {invalid}", file=sys.stderr)
            return 2
        if plan != expected:
            print("Luna trials blocked: the plan differs from the registered route, task, context, or budget",
                  file=sys.stderr)
            return 2
    else:
        if out.exists() and any(out.iterdir()):
            print(f"{out} is not empty; use a fresh Luna output directory", file=sys.stderr)
            return 2
        plan = manifest.luna_plan(
            luna_tasks(args.split, None if args.split in manifest.PREREGISTERED_SPLITS else args.task), args.split,
            samples=args.samples, jobs=args.jobs, xsh=args.xsh,
        )
        out.mkdir(parents=True, exist_ok=True)
        (out / "luna-plan.json").write_text(json.dumps(plan, indent=2) + "\n")
    keyed = subprocess.run(["vault", "ls"], capture_output=True, text=True, check=False)
    if keyed.returncode != 0 or "CODEX_API_KEY" not in keyed.stdout.split():
        print("Luna trials blocked: the vault holds no CODEX_API_KEY entry; run vault set CODEX_API_KEY first",
              file=sys.stderr)
        return 2
    if not vault_key_readable():
        print(f"Luna trials blocked: vault get CODEX_API_KEY did not answer within {VAULT_UNLOCK_S} s; "
              "the vault identity is locked, so unlock it (vault get CODEX_API_KEY) and rerun", file=sys.stderr)
        return 2
    manifest.verify_toolchain()
    manifest.verify_images()
    agent_dir = model.luna_agent_dir(out / "luna-agent")
    by_id = {t.id: t for t in luna_tasks(plan["split"], sorted(plan["tasks"]))}
    for task_id, digest in plan["tasks"].items():
        if by_id[task_id].digest() != digest:
            raise RuntimeError(f"{task_id} changed since the plan was written")
    rerun_unscored = plan["split"] in (*manifest.PREREGISTERED_SPLITS, "explore")

    def set_aside(item: dict, directory: Path, reason: str) -> None:
        kept = out / "discarded" / item["task"] / f"{directory.name}-{reason}-{int(time.time())}"
        kept.parent.mkdir(parents=True, exist_ok=True)
        directory.rename(kept)

    def rerun_spent(item: dict, directory: Path) -> bool:
        return any((out / "discarded" / item["task"]).glob(f"{directory.name}-unscored-*"))

    pending = []
    for item in plan["schedule"]:
        if args.task is not None and item["task"] not in args.task:
            continue
        directory = trial.trial_directory(out, item["task"], item["condition"], item["sample"])
        record = trial.load(directory / "trial.json")
        if args.retry_infra and record is not None and record.state == "infra-error":
            set_aside(item, directory, "infra")
            record = None
        if record is not None and record.state == "done":
            continue
        if rerun_unscored and record is not None and record.state == "unscored":
            if rerun_spent(item, directory):
                continue
            set_aside(item, directory, "unscored")
        pending.append(item)
        if args.limit is not None and len(pending) >= args.limit:
            break
    provider, model_id, effort = model.LUNA_ROUTE
    budget = plan["budget"]
    print(f"Luna Medium live run in {out}: requested {provider}/{model_id} at {effort}; at most "
          f"{budget['programs']} programs, {budget['output_tokens_per_call']} output tokens and "
          f"{budget['author_seconds_per_call']} s per author call. Every author call is billable; "
          "only complete attested pairs score in luna-report.", flush=True)
    backoff = model.Backoff()

    def author(prompt: str, room: Path, events_path: Path) -> tuple[model.Reply, str]:
        return model.ask_luna_with_backoff(prompt, room, events_path, backoff, agent_dir)

    def run_cell(item: dict) -> trial.TrialRecord:
        return trial.run_trial(
            by_id[item["task"]], prompts.luna_condition(item["condition"]), item["sample"], out, backoff,
            plan["contexts"][item["condition"]]["sha256"], luna_author=author, synthetic=False,
        )

    manifest.log_event(out, {"event": "luna-start", "tasks": sorted(plan["tasks"]), "pending": len(pending)})
    lock = threading.Lock()
    stopped = threading.Event()
    state = {"code": 0, "excluded_in_a_row": 0}

    def stop(code: int, event: dict, message: str) -> None:
        state["code"] = code
        stopped.set()
        manifest.log_event(out, event)
        print(message, flush=True)

    def work(item: dict) -> None:
        if stopped.is_set():
            return
        directory = trial.trial_directory(out, item["task"], item["condition"], item["sample"])
        try:
            record = run_cell(item)
            if rerun_unscored and record.state == "unscored" and not rerun_spent(item, directory):
                with lock:
                    print(f"{item['order']:3} {item['cell']:44} unscored    rerun once: "
                          f"{record.attempts[-1].status if record.attempts else '-'}", flush=True)
                set_aside(item, directory, "unscored")
                record = run_cell(item)
        except model.ProviderUnavailable as unavailable:
            with lock:
                stop(3, {"event": "luna-stop", "provider_stop": str(unavailable), "backoff": backoff.log},
                     f"provider unavailable: {unavailable}")
            return
        with lock:
            print(f"{item['order']:3} {item['cell']:44} {record.state:11} {[a.status for a in record.attempts]}",
                  flush=True)
            if rerun_unscored and record.state == "unscored":
                state["excluded_in_a_row"] += 1
                manifest.log_event(out, {"event": "luna-exclude", "cell": item["cell"],
                                         "status": record.attempts[-1].status if record.attempts else None})
                if state["excluded_in_a_row"] >= MAX_EXCLUDED_IN_A_ROW:
                    stop(3, {"event": "luna-stop", "cell": item["cell"], "state": "excluded-in-a-row"},
                         f"stopping: {state['excluded_in_a_row']} cells in a row stayed unscored after their rerun; "
                         "fix the cause before resuming")
                return
            state["excluded_in_a_row"] = 0
            if record.state != "done":
                stop(3, {"event": "luna-stop", "cell": item["cell"], "state": record.state, "backoff": backoff.log},
                     f"stopping: {item['cell']} ended {record.state}; fix the cause, remove its trial directory to "
                     "retry the cell, then resume")

    with ThreadPoolExecutor(max_workers=plan["jobs"]) as pool:
        list(pool.map(work, pending))
    if state["code"]:
        return state["code"]
    print(f"all {len(pending)} Luna cells done; score them with luna-report --out {out}", flush=True)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="XSH code mode authoring experiment")
    sub = parser.add_subparsers(dest="command", required=True)

    def task_options(p: argparse.ArgumentParser) -> None:
        p.add_argument("--split", choices=tasks.SPLITS, default="dev")
        p.add_argument("--task", action="append")

    p = sub.add_parser("references", help="qualify reference solutions on every variant")
    task_options(p)
    p.add_argument("--arm", action="append", choices=ARMS)
    p.set_defaults(func=references)

    p = sub.add_parser("judges", help="show each judge rejects the task's plausible wrong programs")
    task_options(p)
    p.set_defaults(func=judges)

    p = sub.add_parser("prompt", help="print a condition's initial prompt for one task")
    task_options(p)
    p.add_argument("--condition", choices=sorted(prompts.CONDITIONS), required=True)
    p.set_defaults(func=show_prompt)

    p = sub.add_parser("trials", help="run or resume a matrix of scored trials")
    task_options(p)
    p.add_argument("--out", required=True)
    p.add_argument("--phase", default="dev")
    p.add_argument("--condition", action="append", choices=sorted(prompts.CONDITIONS))
    p.add_argument("--samples", type=int, default=2)
    p.add_argument("--seed", type=int, default=20261121)
    p.add_argument("--jobs", type=int, default=2)
    p.add_argument("--limit", type=int)
    p.add_argument("--resume", action="store_true")
    p.add_argument("--retry-infra", action="store_true")
    p.add_argument("--only-sample", type=int, help="with --resume, run only this sample's pending cells")
    p.set_defaults(func=run_cells)

    p = sub.add_parser("context", help="build or verify the frozen baseline context and print context digests")
    p.add_argument("--write", action="store_true")
    p.set_defaults(func=context)

    p = sub.add_parser("measure-contexts", help="measure each context's input tokens with one unscored call")
    p.add_argument("context", nargs="+")
    p.set_defaults(func=measure_contexts)

    p = sub.add_parser("isolation", help="run the isolation probes inside a task's program boundary")
    p.add_argument("--task", default="dev-audit-errors")
    p.set_defaults(func=isolation)

    p = sub.add_parser("verify-guide", help="check every statement and example of a guide against the frozen toolchain")
    p.add_argument("context", choices=prompts.AUTHORED_GUIDES)
    p.set_defaults(func=verify_guide)

    def luna_options(p: argparse.ArgumentParser, *, subset: bool) -> None:
        p.add_argument("--out", required=True)
        p.add_argument("--split", choices=manifest.LUNA_SPLITS, default="dev")
        p.add_argument("--samples", type=int, default=1, help="samples per arm; explore split only")
        p.add_argument("--jobs", type=int, default=1, help="concurrent cells")
        p.add_argument("--xsh", choices=prompts.EXPLORE_XSH, default="xsh-luna", help="XSH guide; explore split only")
        if subset:
            p.add_argument("--task", action="append")

    p = sub.add_parser("luna-plan", help="write an offline Luna Medium plan: development tasks or the preregistered pre split")
    luna_options(p, subset=True)
    p.set_defaults(func=plan_luna)

    p = sub.add_parser("luna-report", help="report only complete, attested Luna comparison pairs")
    p.add_argument("--out", required=True)
    p.set_defaults(func=report_luna)

    p = sub.add_parser("luna-smoke", help="non-billable smoke: replayed programs through the real boundary")
    luna_options(p, subset=True)
    p.set_defaults(func=smoke_luna)

    p = sub.add_parser("luna-trials", help="run Luna Medium cells against the live provider (billable)")
    luna_options(p, subset=True)
    p.add_argument("--limit", type=int)
    p.add_argument("--resume", action="store_true")
    p.add_argument("--retry-infra", action="store_true")
    p.set_defaults(func=run_luna)

    p = sub.add_parser("sessions", help="run or resume tool-enabled agent sessions (XSH conditions)")
    task_options(p)
    p.add_argument("--out", required=True)
    p.add_argument("--condition", action="append", choices=sorted(c for c in prompts.CONDITIONS if c != "ts"))
    p.add_argument("--samples", type=int, default=1)
    p.add_argument("--seed", type=int, default=20261121)
    p.add_argument("--resume", action="store_true")
    p.set_defaults(func=run_sessions)

    p = sub.add_parser("failures", help="print every attempt that was not correct, for classification")
    p.add_argument("out")
    p.add_argument("--condition", action="append")
    p.set_defaults(func=failures)

    p = sub.add_parser("taxonomy-draft", help="draft a failure taxonomy with categories suggested from diagnostic codes")
    p.add_argument("out")
    p.set_defaults(func=taxonomy_draft)

    p = sub.add_parser("report", help="report saved trials")
    p.add_argument("runs", nargs="+")
    p.add_argument("--taxonomy", type=Path, action="append")
    p.add_argument("--thresholds", type=Path, help="judge xsh-selected against xsh-baseline by this file")
    p.set_defaults(func=render_report)

    args = parser.parse_args()
    if args.command.startswith("luna-") and args.command != "luna-report":
        if args.split != "explore" and (args.samples, args.xsh) != (1, "xsh-luna"):
            parser.error("--samples and --xsh apply only to --split explore; the other splits fix theirs in the plan")
        if not 1 <= args.jobs <= LUNA_MAX_JOBS or args.samples < 1:
            parser.error(f"--jobs must be 1 to {LUNA_MAX_JOBS} and --samples at least 1")
    if args.command in ("trials", "sessions") and not args.resume and not args.condition:
        parser.error(f"{args.command} needs --condition unless it resumes")
    if args.command == "trials" and args.jobs > 2:
        parser.error("keep model concurrency at 2 or below on the shared host")
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
