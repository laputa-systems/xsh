import json
import random
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from statistics import mean

import evaluate
import manifest
import trial

ROUNDS = 4000
SEED = 7
TOKEN_FIELDS = ("input", "cache_read", "cache_write", "output", "reasoning")
CATEGORIES = (
    "syntax/binding", "missing/misunderstood API", "external-data/schema boundary", "result/optional/error handling",
    "process/argv/path", "stream/concurrency", "cleanup/partial effect", "task logic", "compiler/runtime defect",
    "harness/provider",
)


@dataclass(slots=True)
class Tokens:
    known: dict[str, int] = field(default_factory=lambda: dict.fromkeys(TOKEN_FIELDS, 0))
    unknown: Counter = field(default_factory=Counter)
    cost: float = 0.0
    cost_unknown: int = 0
    cost_from_provider: set = field(default_factory=set)

    def add(self, usage: dict) -> None:
        for name in TOKEN_FIELDS:
            value = usage.get(name)
            if value is None:
                self.unknown[name] += 1
            else:
                self.known[name] += int(value)
        if usage.get("cost_estimate") is None:
            self.cost_unknown += 1
        else:
            self.cost += float(usage["cost_estimate"])
        self.cost_from_provider.add(usage.get("cost_from_provider"))

    @property
    def total(self) -> int:
        return self.known["input"] + self.known["cache_read"] + self.known["cache_write"] + self.known["output"]


@dataclass(slots=True)
class Cell:
    task: str
    track: str
    condition: str
    sample: int
    state: str
    statuses: list[str]
    first: bool
    final: bool
    tokens: Tokens
    model_calls: int
    checks: int
    runs: int
    model_seconds: float
    program_seconds: float
    authoring_seconds: float
    prompt_input: int | None
    interruptions: int
    thinking: set[str]
    duplicate_writes: int
    rejected_inputs: int
    attempts: list[dict]


def final_commands(directory: Path, record: trial.TrialRecord) -> list[str]:
    if not record.attempts or record.attempts[-1].code_file is None:
        return []
    return evaluate.external_commands(record.arm, (directory / record.attempts[-1].code_file).read_text())


def load_cells(out: Path) -> tuple[dict, list[Cell], list[dict]]:
    loaded = manifest.load(out)
    cells, missing = [], []
    for item in loaded["schedule"]:
        record = trial.load(trial.trial_directory(out, item["task"], item["condition"], item["sample"]) / "trial.json")
        if record is None or record.state == "running":
            missing.append({**item, "state": "missing" if record is None else "incomplete"})
            continue
        if record.schema != trial.TRIAL_SCHEMA:
            raise ValueError(f"{record.cell}: experimental cells cannot enter a historical report")
        cell = cell_of(record)
        if cell.attempts:
            cell.attempts[-1]["commands"] = final_commands(
                trial.trial_directory(out, item["task"], item["condition"], item["sample"]), record,
            )
        cells.append(cell)
    return loaded, cells, missing


def cell_of(record: trial.TrialRecord) -> Cell:
    tokens = Tokens()
    checks = runs = interruptions = duplicates = rejected = 0
    model_seconds = program_seconds = 0.0
    thinking: set[str] = set()
    attempts = []
    for attempt in record.attempts:
        reply = attempt.reply
        tokens.add(reply["usage"])
        model_seconds += reply["wall_seconds"]
        interruptions += len(attempt.interruptions)
        if reply.get("thinking_level"):
            thinking.add(reply["thinking_level"])
        evaluation = attempt.evaluation or {}
        if evaluation.get("check"):
            checks += 1
            program_seconds += evaluation.get("check_seconds", 0.0)
        for variant in evaluation.get("variants", []):
            runs += 1
            program_seconds += variant["execution"]["seconds"]
            duplicates += sum(1 for c in variant["calls"] if c.get("outcome") == "duplicate-write")
            rejected += sum(1 for c in variant["calls"] if c.get("outcome") in ("rejected-input", "unknown-operation"))
        attempts.append({
            "index": attempt.index, "status": attempt.status, "detail": attempt.detail,
            "codes": evaluation.get("diagnostic_codes", []), "commands": evaluation.get("commands", []),
        })
    statuses = [a.status for a in record.attempts]
    first_usage = record.attempts[0].reply["usage"] if record.attempts else {}
    return Cell(
        record.task, record.track, record.condition, record.sample, record.state, statuses,
        bool(statuses) and statuses[0] == "correct", bool(statuses) and statuses[-1] == "correct", tokens,
        len(record.attempts), checks, runs, model_seconds, program_seconds,
        (record.finished or record.started) - record.started, first_usage.get("input"), interruptions, thinking,
        duplicates, rejected, attempts,
    )


def bootstrap(tasks: list[str], statistic, rounds: int = ROUNDS) -> tuple[float, float] | None:
    if not tasks:
        return None
    rng = random.Random(SEED)
    values = []
    for _ in range(rounds):
        sample = rng.choices(tasks, k=len(tasks))
        value = statistic(sample)
        if value is not None:
            values.append(value)
    if not values:
        return None
    values.sort()
    return values[int(len(values) * 0.025)], values[min(int(len(values) * 0.975), len(values) - 1)]


def rate(cells: list[Cell], tasks: list[str], key: str) -> float | None:
    per_task = [mean(getattr(c, key) for c in cells if c.task == t) for t in tasks if any(c.task == t for c in cells)]
    return mean(per_task) if per_task else None


def per_solved(cells: list[Cell], tasks: list[str], *, strict: bool = False) -> float | None:
    chosen = [c for t in tasks for c in cells if c.task == t]
    if strict and any(c.tokens.unknown[k] for k in ("input", "cache_read", "cache_write", "output") for c in chosen):
        return None
    solved = sum(c.final for c in chosen)
    return sum(c.tokens.total for c in chosen) / solved if solved else None


def pct(value: float | None) -> str:
    return "n/a" if value is None else f"{100 * value:.1f}%"


def interval(bounds: tuple[float, float] | None, scale: float = 100.0, unit: str = "%") -> str:
    if bounds is None:
        return "n/a"
    low, high = bounds
    if unit == "%":
        return f"[{scale * low:.1f}, {scale * high:.1f}]"
    return f"[{low:,.0f}, {high:,.0f}]"


def condition_rows(cells: list[Cell], conditions: list[str], track: str | None, *, strict: bool = False) -> list[str]:
    rows = [
        "| Condition | Trials | First-attempt correct [95% CI] | Correct within 3 [95% CI] | Tokens per solved task [95% CI] "
        "| Est. cost per solved (pi, not provider) | Mean authoring s/trial | Static rejections | Runtime failures "
        "| Completed but wrong | Mean programs/trial |",
        "|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for condition in conditions:
        mine = [c for c in cells if c.condition == condition and (track is None or c.track == track)]
        if not mine:
            continue
        tasks = sorted({c.task for c in mine})
        first = rate(mine, tasks, "first")
        final = rate(mine, tasks, "final")
        first_ci = bootstrap(tasks, lambda s: rate(mine, s, "first"))
        final_ci = bootstrap(tasks, lambda s: rate(mine, s, "final"))
        tokens = per_solved(mine, tasks, strict=strict)
        tokens_ci = None if strict and tokens is None else bootstrap(tasks, lambda s: per_solved(mine, s, strict=strict))
        solved = sum(c.final for c in mine)
        cost = sum(c.tokens.cost for c in mine)
        cost_text = f"${cost / solved:.4f}" if solved else "undefined (none solved)"
        if strict and any(c.tokens.cost_unknown for c in mine):
            cost_text = "unknown"
        statuses = Counter(s for c in mine for s in c.statuses)
        programs = sum(statuses[s] for s in ("correct", "wrong", "failed", "rejected"))
        rows.append(
            f"| {condition} | {len(mine)} | {pct(first)} {interval(first_ci)} | {pct(final)} {interval(final_ci)} "
            f"| {'undefined' if tokens is None else f'{tokens:,.0f}'} {interval(tokens_ci, unit='tokens')} "
            f"| {cost_text} | {mean(c.authoring_seconds for c in mine):.0f} "
            f"| {statuses['rejected']}/{programs} | {statuses['failed']}/{programs} | {statuses['wrong']}/{programs} "
            f"| {mean(len(c.statuses) for c in mine):.2f} |"
        )
    return rows


def paired_rows(cells: list[Cell], pairs: list[tuple[str, str]], track: str | None, *, strict: bool = False) -> list[str]:
    rows = [
        "| Comparison | Matched tasks | First-attempt difference [95% CI] | Final difference [95% CI] "
        "| Tokens per solved, ratio |",
        "|---|---|---|---|---|",
    ]
    for candidate, baseline in pairs:
        mine = [c for c in cells if track is None or c.track == track]
        a = [c for c in mine if c.condition == candidate]
        b = [c for c in mine if c.condition == baseline]
        tasks = sorted({c.task for c in a} & {c.task for c in b})
        if not tasks:
            continue

        def diff(sample: list[str], key: str) -> float | None:
            x, y = rate(a, sample, key), rate(b, sample, key)
            return None if x is None or y is None else x - y

        def ratio(sample: list[str]) -> float | None:
            x, y = per_solved(a, sample, strict=strict), per_solved(b, sample, strict=strict)
            return None if x is None or not y else x / y

        first, final, r = diff(tasks, "first"), diff(tasks, "final"), ratio(tasks)
        ratio_ci = None if strict and r is None else bootstrap(tasks, ratio)
        ratio_text = "undefined" if r is None else f"{r:.2f} [{ratio_ci[0]:.2f}, {ratio_ci[1]:.2f}]" if ratio_ci else f"{r:.2f}"
        rows.append(
            f"| {candidate} − {baseline} | {len(tasks)} | {pct(first)} {interval(bootstrap(tasks, lambda s: diff(s, 'first')))} "
            f"| {pct(final)} {interval(bootstrap(tasks, lambda s: diff(s, 'final')))} | {ratio_text} |"
        )
    return rows


def task_rows(cells: list[Cell], conditions: list[str]) -> list[str]:
    rows = ["| Task | Track | " + " | ".join(conditions) + " |", "|---|---|" + "---|" * len(conditions)]
    for task in sorted({c.task for c in cells}):
        track = next(c.track for c in cells if c.task == task)
        parts = []
        for condition in conditions:
            mine = sorted((c for c in cells if c.task == task and c.condition == condition), key=lambda c: c.sample)
            if not mine:
                parts.append("—")
                continue
            parts.append(" ".join("/".join(short(s) for s in c.statuses) or "∅" for c in mine))
        rows.append(f"| {task} | {track} | " + " | ".join(parts) + " |")
    return rows


def short(status: str) -> str:
    return {"correct": "✓", "wrong": "W", "failed": "F", "rejected": "R", "no-answer": "∅", "infra-error": "I",
            "provider-error": "P"}.get(status, status)


def accounting_rows(cells: list[Cell], conditions: list[str]) -> list[str]:
    rows = [
        "| Condition | Model calls | Checks | Program runs | Uncached input | Cache read | Cache write | Output "
        "| of which reasoning | Unknown usage fields | Mean first-prompt input | Model s | Program s | Provider interruptions "
        "| Duplicate writes | Rejected service inputs | Reported thinking |",
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for condition in conditions:
        mine = [c for c in cells if c.condition == condition]
        if not mine:
            continue
        known = {f: sum(c.tokens.known[f] for c in mine) for f in TOKEN_FIELDS}
        unknown = sum(sum(c.tokens.unknown.values()) for c in mine)
        prompts = [c.prompt_input for c in mine if c.prompt_input is not None]
        thinking = sorted({t for c in mine for t in c.thinking})
        rows.append(
            f"| {condition} | {sum(c.model_calls for c in mine)} | {sum(c.checks for c in mine)} | {sum(c.runs for c in mine)} "
            f"| {known['input']:,} | {known['cache_read']:,} | {known['cache_write']:,} | {known['output']:,} "
            f"| {known['reasoning']:,} | {unknown} | {mean(prompts) if prompts else 0:,.0f} | {sum(c.model_seconds for c in mine):,.0f} "
            f"| {sum(c.program_seconds for c in mine):,.0f} | {sum(c.interruptions for c in mine)} "
            f"| {sum(c.duplicate_writes for c in mine)} | {sum(c.rejected_inputs for c in mine)} | {', '.join(thinking)} |"
        )
    return rows


def diagnostics_rows(cells: list[Cell]) -> list[str]:
    seen: Counter = Counter()
    fixed: Counter = Counter()
    for cell in cells:
        for before, after in zip(cell.attempts, cell.attempts[1:]):
            for code in set(before["codes"]):
                key = (cell.condition, code)
                seen[key] += 1
                fixed[key] += code not in after["codes"]
    rows = ["| Condition | Diagnostic | Seen before a repair | Gone in the next program |", "|---|---|---|---|"]
    ranked = sorted(seen.items(), key=lambda kv: (-kv[1], kv[0]))
    rows += [f"| {c} | `{code}` | {n} | {fixed[(c, code)]} |" for (c, code), n in ranked]
    return rows if seen else ["No repaired program carried a diagnostic code."]


def repair_rows(cells: list[Cell], conditions: list[str]) -> list[str]:
    rows = ["| Condition | Trials repaired | Correct after repair | Rejections then correct | Failures then correct |",
            "|---|---|---|---|---|"]
    for condition in conditions:
        mine = [c for c in cells if c.condition == condition and len(c.statuses) > 1]
        rows.append(
            f"| {condition} | {len(mine)} | {sum(c.final for c in mine)} "
            f"| {sum(c.final for c in mine if c.statuses[0] == 'rejected')} "
            f"| {sum(c.final for c in mine if c.statuses[0] == 'failed')} |"
        )
    return rows


def command_rows(cells: list[Cell], conditions: list[str]) -> list[str]:
    rows = ["| Condition | Final programs that start external commands | Commands (programs using them) |", "|---|---|---|"]
    for condition in conditions:
        mine = [c for c in cells if c.condition == condition and c.attempts]
        used: Counter = Counter()
        users = 0
        for cell in mine:
            commands = cell.attempts[-1]["commands"]
            users += bool(commands)
            used.update(set(commands))
        shown = ", ".join(f"`{name}` {n}" for name, n in sorted(used.items(), key=lambda kv: (-kv[1], kv[0]))) or "none"
        rows.append(f"| {condition} | {users}/{len(mine)} | {shown} |")
    return rows


def taxonomy_rows(taxonomy: dict, conditions: list[str]) -> list[str]:
    counts: Counter = Counter()
    for entry in taxonomy.get("attempts", []):
        counts[(entry["condition"], entry["category"])] += 1
    rows = ["| Category | " + " | ".join(conditions) + " |", "|---|" + "---|" * len(conditions)]
    for category in CATEGORIES:
        rows.append(f"| {category} | " + " | ".join(str(counts[(c, category)]) for c in conditions) + " |")
    return rows


def session_rows(runs: list[Path]) -> list[str]:
    records = [json.loads(p.read_text()) for out in runs for p in sorted(out.glob("sessions/*/*/session.json"))]
    if not records:
        return []
    rows = [
        "## Sessions", "",
        "Reported separately from the static trials. Tokens are summed over the session's model turns; "
        "`xsht api` bytes are the reference text the session's queries returned.", "",
        "| Session | Verdict | Turns | Stopped by | api | edit | check | run | api bytes | Input | Output | Model s | Tool s | Effects on the public fixture |",
        "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|",
    ]
    for r in records:
        tree = r["session_effects"]["tree"]
        changed = sum(len(tree[k]) for k in ("created", "deleted", "modified"))
        tools = r["tools"]
        rows.append(
            f"| {r['cell']} | {r['verdict']} | {len(r['turns'])} | {r['stopped_by']} | {tools['api']} | {tools['edit']} "
            f"| {tools['check']} | {tools['run']} | {r['doc_bytes']:,} | {r['usage']['input']:,} | {r['usage']['output']:,} "
            f"| {r['model_seconds']:.0f} | {r['tool_seconds']:.0f} | {changed} paths, {r['session_effects']['service_calls']} service calls |"
        )
    by_condition: dict[str, list[dict]] = defaultdict(list)
    for r in records:
        by_condition[r["condition"]].append(r)
    rows += ["", "| Condition | Sessions | Correct | Mean turns | Mean api queries | Mean checks | Mean runs | Mean tokens |",
             "|---|---|---|---|---|---|---|---|"]
    for condition, mine in sorted(by_condition.items()):
        rows.append(
            f"| {condition} | {len(mine)} | {sum(r['verdict'] == 'correct' for r in mine)} "
            f"| {mean(len(r['turns']) for r in mine):.1f} | {mean(r['tools']['api'] for r in mine):.1f} "
            f"| {mean(r['tools']['check'] for r in mine):.1f} | {mean(r['tools']['run'] for r in mine):.1f} "
            f"| {mean(r['usage']['input'] + r['usage']['output'] for r in mine):,.0f} |"
        )
    return rows + [""]


def threshold_rows(cells: list[Cell], thresholds: dict) -> list[str]:
    rule = thresholds["selected_guide_beats_current_docs"]
    a = [c for c in cells if c.condition == "xsh-selected"]
    b = [c for c in cells if c.condition == "xsh-baseline"]
    tasks = sorted({c.task for c in a} & {c.task for c in b})
    if not tasks:
        return ["No matched xsh-selected and xsh-baseline trials."]

    def diff(sample: list[str], key: str) -> float | None:
        x, y = rate(a, sample, key), rate(b, sample, key)
        return None if x is None or y is None else x - y

    def reduction(sample: list[str]) -> float | None:
        x, y = per_solved(a, sample), per_solved(b, sample)
        return None if x is None or y is None else 1 - x / y

    first, final, cut = diff(tasks, "first"), diff(tasks, "final"), reduction(tasks)
    first_ci = bootstrap(tasks, lambda s: diff(s, "first"))
    final_ci = bootstrap(tasks, lambda s: diff(s, "final"))
    cut_ci = bootstrap(tasks, reduction)
    first_target = next(t["improvement_at_least"] for t in rule["targets"] if "first" in t["measure"])
    token_target = next(t["reduction_at_least"] for t in rule["targets"] if "tokens" in t["measure"])
    guard = rule["guard"]["loss_at_most"]
    first_ok = first is not None and first >= first_target
    token_ok = cut is not None and cut >= token_target
    guard_ok = final is not None and final >= -guard
    verdict = "PASSES" if (first_ok or token_ok) and guard_ok else "DOES NOT PASS"

    def show(value: float | None, bounds: tuple[float, float] | None) -> str:
        if value is None:
            return "undefined"
        text = f"{100 * value:+.1f} points" if bounds is None else f"{100 * value:+.1f} [{100 * bounds[0]:+.1f}, {100 * bounds[1]:+.1f}]"
        return text

    return [
        "| Pre-registered test (thresholds.json) | Value, selected − current docs [95% CI] | Threshold | Met |",
        "|---|---|---|---|",
        f"| First-attempt correct | {show(first, first_ci)} points | ≥ +{100 * first_target:.0f} | {'yes' if first_ok else 'no'} |",
        f"| Reduction in tokens per solved task | {show(cut, cut_ci)} % | ≥ {100 * token_target:.0f}% | {'yes' if token_ok else 'no'} |",
        f"| Correct within 3 programs (guard) | {show(final, final_ci)} points | ≥ −{100 * guard:.0f} | {'yes' if guard_ok else 'no'} |",
        "",
        f"Point estimates over {len(tasks)} matched tasks: the selected guide {verdict} the pre-registered test. "
        "An interval that spans the threshold makes the result a pilot indication, not a conclusion.",
    ]


def luna_cell_state(record: trial.TrialRecord, item: dict, plan: dict) -> str:
    name, task_id = item["condition"], item["task"]
    wanted = plan["requested"]
    expected_model = f"{wanted['provider']}/{wanted['model']}"
    actual_identity = (
        record.schema, record.cell, record.task, record.condition, record.sample, record.model,
        record.thinking_requested, record.task_digest, record.context_digest, record.arm,
    )
    if actual_identity != (
        trial.LUNA_TRIAL_SCHEMA, item["cell"], task_id, name, item["sample"], expected_model, wanted["reasoning"],
        plan["tasks"][task_id], plan["contexts"][name]["sha256"], "ts" if name == "ts" else "xsh",
    ):
        return "record-mismatch"
    if not record.attempts or record.state == "running":
        return "incomplete"
    if any(a.reply.get("attestation", {}).get("synthetic") is True for a in record.attempts):
        return "synthetic"
    if record.state != "done":
        return record.attempts[-1].status if record.state == "unscored" else record.state
    for attempt in record.attempts:
        evidence = attempt.reply.get("attestation", {})
        reported = {key: attempt.reply.get(field) for key, field in (
            ("provider", "provider"), ("model", "model"), ("reasoning", "thinking_level"),
        )}
        if evidence.get("source") != plan["required_evidence"] or evidence.get("synthetic") is not False:
            return "attestation-unavailable"
        if (evidence.get("status") != "attested" or evidence.get("requested") != wanted
                or evidence.get("reported_actual") != wanted or reported != wanted):
            return "attestation-mismatch"
        if set(attempt.reply.get("content_kinds", [])) - {"text", "thinking"}:
            return "author-boundary-error"
        if attempt.status not in ("correct", "wrong", "failed", "rejected", "no-answer"):
            return "incomplete"
    if len(record.attempts) > plan["budget"]["programs"]:
        return "budget-mismatch"
    return "attested"


def margin_reading(bounds: tuple[float, float] | None, margin: float, *, ratio: bool = False) -> str:
    if bounds is None:
        return "undefined"
    low, high = bounds
    if ratio:
        return "comparable" if high < margin else "not established"
    if low > -margin:
        return "comparable"
    return "worse" if high < -margin else "inconclusive"


def decision_rows(cells: list[Cell], xsh: str, registration: dict, excluded_pairs: int, planned_pairs: int) -> list[str]:
    limit = registration["design"]["max_excluded_fraction"]
    rows = [f"Excluded pairs: {excluded_pairs} of {planned_pairs}; the registered limit is {pct(limit)} of pairs.", ""]
    if excluded_pairs > limit * planned_pairs:
        return [*rows, "The run is invalid: more pairs were excluded than the preregistration allows. No comparison is read."]
    a = [c for c in cells if c.condition == xsh]
    b = [c for c in cells if c.condition == "ts"]
    tasks = sorted({c.task for c in a} & {c.task for c in b})

    def diff(key: str):
        def statistic(sample: list[str]) -> float | None:
            x, y = rate(a, sample, key), rate(b, sample, key)
            return None if x is None or y is None else x - y
        return statistic

    def ratio(sample: list[str]) -> float | None:
        x, y = per_solved(a, sample, strict=True), per_solved(b, sample, strict=True)
        return None if x is None or not y else x / y

    analysis = registration["analysis"]
    measures = [analysis["primary"], *(m for m in analysis["secondary"] if "margin" in m)]
    rows += ["| Measure | Estimate [95% CI] | Margin | Reading |", "|---|---|---|---|"]
    for measure in measures:
        key, margin = measure["key"], measure["margin"]
        if key == "tokens_ratio":
            value, bounds = ratio(tasks), bootstrap(tasks, ratio)
            estimate = "undefined" if value is None or bounds is None else f"{value:.2f} [{bounds[0]:.2f}, {bounds[1]:.2f}]"
            reading = margin_reading(bounds, margin, ratio=True)
            shown = f"{margin:.2f}x"
        else:
            value, bounds = diff(key)(tasks), bootstrap(tasks, diff(key))
            estimate = f"{pct(value)} {interval(bounds)}"
            reading = margin_reading(bounds, margin)
            shown = f"-{pct(margin)}"
        role = "primary" if measure is analysis["primary"] else "secondary"
        rows.append(f"| {measure['measure']} ({role}) | {estimate} | {shown} | {reading} |")
    sensitivity = analysis["sensitivity"]
    kept = [t for t in tasks if t not in sensitivity["exclude_tasks"]]
    primary = diff(analysis["primary"]["key"])
    bounds = bootstrap(kept, primary)
    rows.append(f"| {sensitivity['measure']} (sensitivity, {len(kept)} tasks) | {pct(primary(kept))} {interval(bounds)} "
                f"| -{pct(analysis['primary']['margin'])} | {margin_reading(bounds, analysis['primary']['margin'])} |")
    return rows


def render_luna(out: Path, plan: dict, registration: dict | None = None) -> tuple[str, bool]:
    preregistered = plan["split"] in manifest.PREREGISTERED_SPLITS
    title = "# Luna Medium preregistered report" if preregistered else "# Luna Medium static development report"
    lines = [title, "",
             "Requested OpenAI `gpt-6-luna` at `medium`. Only complete pairs with provider-reported evidence are scored.", ""]
    pairs = defaultdict(list)
    excluded = []
    for item in plan["schedule"]:
        path = trial.trial_directory(out, item["task"], item["condition"], item["sample"]) / "trial.json"
        record = trial.load(path)
        state = "missing" if record is None else luna_cell_state(record, item, plan)
        if state == "attested":
            pairs[item["task"], item["sample"]].append((item, record))
        else:
            excluded.append((item, state, record))
    cells = []
    for pair in pairs.values():
        if {item["condition"] for item, _ in pair} == set(plan["contexts"]):
            cells.extend(cell_of(record) for _, record in pair)
        else:
            excluded.extend((item, "unmatched", record) for item, record in pair)
    planned_pairs = len(plan["schedule"]) // 2
    lines += [f"{len(cells) // 2} complete pairs of {planned_pairs} planned.", ""]
    for item, state, record in excluded:
        usage = "" if record is None else f" ({cell_of(record).tokens.total:,} known tokens)"
        lines.append(f"- {item['cell']}: {state}{usage}")
    missing = any(state == "missing" for _, state, _ in excluded)
    if not cells:
        return "\n".join([*lines, "", "No scored language results.", ""]), False
    conditions = list(plan["contexts"])
    xsh = next(c for c in conditions if c != "ts")
    complete = len(cells) == len(plan["schedule"])
    if preregistered:
        if registration is None:
            raise ValueError("a preregistered report needs its registration")
        excluded_pairs = planned_pairs - len(cells) // 2
        lines += ["", "## Preregistered decision", "",
                  *decision_rows(cells, xsh, registration, excluded_pairs, planned_pairs), ""]
        if missing:
            lines += ["Cells are still missing: the decision is provisional until every cell has run.", ""]
        complete = not missing and excluded_pairs <= registration["design"]["max_excluded_fraction"] * planned_pairs
    lines += ["", "First-shot correctness is primary. Rates and intervals resample matched tasks.", ""]
    for track, title in ((None, "All tasks"), ("shared", "Shared capabilities"), ("native", "Native scripting")):
        lines += [f"## {title}", "", *condition_rows(cells, conditions, track, strict=True), "",
                  *paired_rows(cells, [(xsh, "ts")], track, strict=True), ""]
    lines += ["## Per task", "", *task_rows(cells, conditions), "", "## Repairs", "",
              *repair_rows(cells, conditions), "", "## Accounting", "", *accounting_rows(cells, conditions), "",
              "Tokens per solve include failed cells in complete pairs. Missing token fields make that estimate unavailable.", ""]
    return "\n".join(lines), complete


def render(runs: list[Path], taxonomy_paths: list[Path] | None, thresholds_path: Path | None = None) -> str:
    cells: list[Cell] = []
    missing: list[dict] = []
    manifests = []
    for out in runs:
        if not (out / "manifest.json").exists() or not list(out.glob("trials/*/*/trial.json")):
            continue
        loaded, found, absent = load_cells(out)
        manifests.append((out, loaded))
        cells += found
        missing += absent
    conditions = sorted({c.condition for c in cells}, key=lambda c: (c == "ts", c))
    lines = ["# Code mode report", ""]
    sessions = session_rows(runs)
    if not cells:
        return "\n".join(lines + (sessions or ["No trial or session records."])) + "\n"
    for out, loaded in manifests:
        lines.append(
            f"- `{out.name}`: phase {loaded['phase']}, split {loaded['split']}, model `{loaded['model']}`, thinking requested "
            f"`{loaded['thinking_requested']}`, pi {loaded['pi_version']}, {len(loaded['schedule'])} planned cells, "
            f"seed {loaded['seed']}, created {loaded['created']}"
        )
    lines += ["", f"Recorded cells: {len(cells)}. Missing or incomplete cells: {len(missing)}.", ""]
    if missing:
        lines += [f"- {m['cell']}: {m['state']}" for m in missing] + [""]
    discarded = [cell_of(r) for out in runs for p in sorted(out.glob("discarded/*/*/trial.json")) if (r := trial.load(p))]
    if discarded:
        tokens = sum(c.tokens.total for c in discarded)
        lines += [f"Discarded after an infrastructure failure and rerun: {len(discarded)} trials, "
                  f"{sum(c.model_calls for c in discarded)} model calls, {tokens:,} tokens (not in the tables below).", ""]
    infra = [c for c in cells if c.state == "infra-error" or "provider-error" in c.statuses]
    if infra:
        lines += ["Infrastructure or provider failures (kept in the counts as not correct):", ""]
        lines += [f"- {c.task}/{c.condition}/{c.sample}: {c.statuses}" for c in infra] + [""]
    pairs = [(a, b) for a, b in (
        ("xsh-candidate", "xsh-baseline"), ("xsh-revised", "xsh-baseline"), ("xsh-revised", "xsh-candidate"),
        ("xsh-selected", "xsh-baseline"), ("ts", "xsh-baseline"), ("ts", "xsh-candidate"), ("ts", "xsh-selected"),
    ) if a in conditions and b in conditions]
    for track, title in ((None, "All tasks"), ("shared", "Shared-capability track"), ("native", "Native track")):
        lines += [f"## {title}", "", *condition_rows(cells, conditions, track), "", *paired_rows(cells, pairs, track), ""]
    lines += [
        "Rates average samples within each task, then tasks; intervals bootstrap over tasks. Tokens per solved task "
        "divide every recorded token of the condition's trials, failed ones included, by its solved trials; "
        "uncached input + cache read + cache write + output (reasoning is inside output). Cost is pi's estimate "
        "(`totalFromProvider: false`), not a provider-reported cost.", "",
        "## Per task", "", "Each cell lists the attempts of each sample: ✓ correct, W completed but wrong, F runtime "
        "failure, R rejected by the checker, ∅ no answer, P provider error, I infrastructure error.", "",
        *task_rows(cells, conditions), "",
        "## Accounting", "", *accounting_rows(cells, conditions), "",
        "## Repairs", "", *repair_rows(cells, conditions), "", *diagnostics_rows(cells), "",
        "## External commands", "", "Literal command heads in each trial's last program (`run CMD` in XSH, "
        "`spawn`/`execFile` with a literal program in TypeScript).", "", *command_rows(cells, conditions), "",
    ]
    if thresholds_path is not None:
        lines += ["## Pre-registered held-out test", "", *threshold_rows(cells, json.loads(thresholds_path.read_text())), ""]
    lines += sessions
    if taxonomy_paths:
        taxonomy = {"attempts": [e for p in taxonomy_paths for e in json.loads(p.read_text())["attempts"]]}
        lines += ["## Failure taxonomy", "", "Every program that was not correct, classified by hand "
                  "(`results/*-taxonomy.json` holds each one with a note).", "", *taxonomy_rows(taxonomy, conditions), ""]
    return "\n".join(lines)
