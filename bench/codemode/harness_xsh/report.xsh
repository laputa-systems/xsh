##! The report and taxonomy-draft commands for the pilot route's saved trials and sessions: the tables of
##! a code mode report, with the failure taxonomy and the pre-registered held-out test.

use evaluate
use luna
use manifest
use plan
use pyjson
use pynum
use pyrandom
use pytext
use session
use trial

const ROUNDS = 4000
const SEED = 7
const TS_CONDITION = "ts"
const XSH_SELECTED = "xsh-selected"
const XSH_BASELINE = "xsh-baseline"

## What a failed program was classified as by hand, or suggested from its diagnostic code.
export enum Category: Str {
  SyntaxBinding = "syntax/binding",
  MissingApi = "missing/misunderstood API",
  ExternalData = "external-data/schema boundary",
  ResultHandling = "result/optional/error handling",
  ProcessPath = "process/argv/path",
  StreamConcurrency = "stream/concurrency",
  PartialEffect = "cleanup/partial effect",
  TaskLogic = "task logic",
  CompilerDefect = "compiler/runtime defect",
  HarnessProvider = "harness/provider",
}

const CATEGORIES: List[Category] = [
  .SyntaxBinding, .MissingApi, .ExternalData, .ResultHandling, .ProcessPath,
  .StreamConcurrency, .PartialEffect, .TaskLogic, .CompilerDefect, .HarnessProvider,
]

type Pair = {candidate: Str, baseline: Str}

const PAIRS = [
  Pair(candidate: "xsh-candidate", baseline: "xsh-baseline"),
  Pair(candidate: "xsh-revised", baseline: "xsh-baseline"),
  Pair(candidate: "xsh-revised", baseline: "xsh-candidate"),
  Pair(candidate: "xsh-selected", baseline: "xsh-baseline"),
  Pair(candidate: "ts", baseline: "xsh-baseline"),
  Pair(candidate: "ts", baseline: "xsh-candidate"),
  Pair(candidate: "ts", baseline: "xsh-selected"),
]

type Absent = {cell: Str, state: Str}

type Found = {out: Path, loaded: manifest.Manifest, cells: List[luna.Cell], absent: List[Absent]}

type Entry = {condition: Str, category: Str}

type Taxonomy = {attempts: List[Entry]}

type Guard = {loss_at_most: Float}

type Rule = {targets: List[Map[Any]], guard: Guard}

type Thresholds = {selected_guide_beats_current_docs: Rule}

type Tree = {created: List[Str], deleted: List[Str], modified: List[Str]}

type Effects = {tree: Tree, service_calls: Int}

type Spent = {input: Int, output: Int}

type Held = {
  cell: Str,
  condition: Str,
  verdict: Str,
  turns: List[Any],
  stopped_by: Str,
  tools: session.Counts,
  doc_bytes: Int,
  usage: Spent,
  model_seconds: Float,
  tool_seconds: Float,
  session_effects: Effects,
}

type Tally = {key: Str, condition: Str, code: Str, seen: Int, fixed: Int}

pure failed_cell(cell: luna.Cell) -> Bool {
  let provider_failure: luna.Program = .ProviderFailure
  let provider = cell.statuses |> any { |status| status == provider_failure }
  cell.state == .InfraError or provider
}

pure listed(statuses: List[luna.Program]) -> Str {
  "[" + [f"'{status}'" for status in statuses].join(", ") + "]"
}

proc final_commands(directory: Path, record: luna.TrialRecord) [fs, error] -> Result[List[Str], Error] {
  return Ok([]) when record.attempts.is_empty()
  guard let code_file = record.attempts[-1].code_file else {
    return Ok([])
  }
  Ok(evaluate.external_commands(record.arm, fp"{directory}/{code_file}".read_text()?))
}

proc load_cells(out: Path) [fs, error] -> Result[Found, Error] {
  let loaded = manifest.load(out)?
  var cells: List[luna.Cell] = []
  var absent: List[Absent] = []
  for item in loaded.schedule {
    let directory = trial.trial_directory(out, item.task, item.condition, item.sample)
    let record = trial.load(fp"{directory}/trial.json")?
    guard let found = record else {
      absent += [Absent(cell: item.cell, state: "missing")]
      continue
    }
    if found.state == .Running {
      absent += [Absent(cell: item.cell, state: "incomplete")]
      continue
    }
    guard found.schema == trial.TRIAL_SCHEMA else {
      fail f"{found.cell}: experimental cells cannot enter a historical report"
    }
    var cell = luna.cell_of(found)?
    if !cell.attempts.is_empty() {
      let last = cell.attempts.len() - 1
      let views = [
        if index == last { luna.AttemptView(codes: cell.attempts[index].codes, commands: final_commands(directory, found)?) } else { cell.attempts[index] }
        for index in range(cell.attempts.len())
      ]
      cell.attempts = views
    }
    cells += [cell]
  }
  Ok(Found(out:, loaded:, cells:, absent:))
}

pure ordered_conditions(cells: List[luna.Cell]) -> List[Str] {
  let names = cells |> map .condition |> unique-by . |> sort()
  let others = names |> where { |name| name != TS_CONDITION }
  let scripted = names |> where { |name| name == TS_CONDITION }
  [@others, @scripted]
}

proc diagnostics_rows(cells: List[luna.Cell]) [error] -> Result[List[Str], Error] {
  var tallies: Map[Tally] = {}
  var keys = []
  for cell in cells {
    for index in range(cell.attempts.len() - 1) {
      let before = cell.attempts[index]
      let after = cell.attempts[index + 1]
      var distinct = []
      for code in before.codes {
        distinct += [code] when code not in distinct
      }
      for code in distinct {
        let key = f"{cell.condition}\u{0}{code}"
        if key not in tallies {
          keys += [key]
          tallies[key] = Tally(key:, condition: cell.condition, code:, seen: 0, fixed: 0)
        }
        let tally = tallies.get(key)?
        tallies[key] = Tally(
          key:, condition: tally.condition, code:, seen: tally.seen + 1, fixed: tally.fixed + (if code in after.codes { 0 } else { 1 }),
        )
      }
    }
  }
  return Ok(["No repaired program carried a diagnostic code."]) when keys.is_empty()
  let ranked = [tallies.get(key)? for key in keys] |> sort-by { |tally| f"{1000000 - tally.seen:>7}{tally.key}" }
  Ok([
    "| Condition | Diagnostic | Seen before a repair | Gone in the next program |",
    "|---|---|---|---|",
    @[f"| {tally.condition} | `{tally.code}` | {tally.seen} | {tally.fixed} |" for tally in ranked],
  ])
}

pure command_rows(cells: List[luna.Cell], conditions: List[Str]) -> List[Str] {
  var rows = ["| Condition | Final programs that start external commands | Commands (programs using them) |", "|---|---|---|"]
  for condition in conditions {
    let mine = cells |> where { |cell| cell.condition == condition and !cell.attempts.is_empty() }
    var users = 0
    var counts: Map[Int] = {}
    let names = collect {
      for cell in mine {
        let commands = cell.attempts[-1].commands
        users += if commands.is_empty() { 0 } else { 1 }
        for name in commands |> unique-by . {
          if name not in counts {
            yield name
            counts[name] = 0
          }
          counts[name] = (counts.get(name) ?? 0) + 1
        }
      }
    }
    let ranked = names |> sort-by { |name| f"{1000000 - (counts.get(name) ?? 0):>7}{name}" }
    let top = if ranked.is_empty() { "none" } else { [f"`{name}` {counts.get(name) ?? 0}" for name in ranked].join(", ") }
    rows += [f"| {condition} | {users}/{mine.len()} | {top} |"]
  }
  rows
}

pure taxonomy_rows(attempts: List[Entry], conditions: List[Str]) -> List[Str] {
  var rows = ["| Category | " + conditions.join(" | ") + " |", "|---|" + ["---|" for _ in conditions].join("")]
  for category in CATEGORIES {
    let counts = [
      attempts |> where { |entry| entry.condition == condition and entry.category == f"{category}" } |> count()
      for condition in conditions
    ]
    rows += [f"| {category} | " + [f"{count}" for count in counts].join(" | ") + " |"]
  }
  rows
}

proc held_sessions(runs: List[Path]) [fs, error] -> Result[List[Held], Error] {
  var records: List[Held] = []
  for out in runs {
    let root = fp"{out}/sessions"
    continue unless root.exists()
    var files: Map[Path] = {}
    let keys = collect {
      for task in fs.children(root)? {
        continue unless task.kind == "dir"
        for cell in fs.children(task.path)? {
          continue unless cell.kind == "dir"
          let file = fp"{cell.path}/session.json"
          continue unless file.exists()
          let key = f"{task.name}\u{0}{cell.name}"
          yield key
          files[key] = file
        }
      }
    }
    for key in keys |> sort() {
      records += [json.read(files.get(key)?)?.require(Held)?]
    }
  }
  Ok(records)
}

pure session_rows(records: List[Held]) -> Result[List[Str], Error] {
  return Ok([]) when records.is_empty()
  var rows = [
    "## Sessions",
    "",
    "Reported separately from the static trials. Tokens are summed over the session's model turns; "
      + "`xsht api` bytes are the reference text the session's queries returned.",
    "",
    "| Session | Verdict | Turns | Stopped by | api | edit | check | run | api bytes | Input | Output | Model s | Tool s | Effects on the public fixture |",
    "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|",
  ]
  for record in records {
    let tree = record.session_effects.tree
    let changed = tree.created.len() + tree.deleted.len() + tree.modified.len()
    let tools = record.tools
    rows += [
      f"| {record.cell} | {record.verdict} | {record.turns.len()} | {record.stopped_by} | {tools.api} | {tools.edit} "
        + f"| {tools.check} | {tools.run} | {pynum.grouped_int(record.doc_bytes)} | {pynum.grouped_int(record.usage.input)} "
        + f"| {pynum.grouped_int(record.usage.output)} | {record.model_seconds.format(precision: 0)} | {record.tool_seconds.format(precision: 0)} "
        + f"| {changed} paths, {record.session_effects.service_calls} service calls |",
    ]
  }
  let names = records |> map .condition |> unique-by . |> sort()
  rows += [
    "",
    "| Condition | Sessions | Correct | Mean turns | Mean api queries | Mean checks | Mean runs | Mean tokens |",
    "|---|---|---|---|---|---|---|---|",
  ]
  for name in names {
    let mine = records |> where .condition == name
    let correct = mine |> where { |record| record.verdict == "correct" } |> count()
    let turns = pynum.int_mean(mine |> map { |record| record.turns.len() })?
    let api = pynum.int_mean(mine |> map { |record| record.tools.api })?
    let check = pynum.int_mean(mine |> map { |record| record.tools.check })?
    let executed = pynum.int_mean(mine |> map { |record| record.tools.run })?
    let tokens = pynum.int_mean(mine |> map { |record| record.usage.input + record.usage.output })?
    rows += [
      f"| {name} | {mine.len()} | {correct} | {turns.format(precision: 1)} | {api.format(precision: 1)} | {check.format(precision: 1)} "
        + f"| {executed.format(precision: 1)} | {pynum.grouped(tokens, 0)} |",
    ]
  }
  Ok([@rows, ""])
}

pure signed(value: Float) -> Str {
  let text = value.format(precision: 1)
  if text.starts_with("-") { text } else { "+" + text }
}

pure shown(value: Float?, bounds: luna.Bounds?) -> Str {
  guard let found = value else {
    return "undefined"
  }
  guard let limits = bounds else {
    return signed(100.0 * found) + " points"
  }
  signed(100.0 * found) + " [" + signed(100.0 * limits.low) + ", " + signed(100.0 * limits.high) + "]"
}

pure matched_tasks(a: List[luna.Cell], b: List[luna.Cell]) -> List[Str] {
  let theirs = luna.tasks_of(b)
  luna.tasks_of(a) |> where { |task| task in theirs }
}

pure target_of(targets: List[Map[Any]], word: Str, key: Str) -> Result[Float, Error] {
  for target in targets {
    if word in target.get("measure")?.require(Str)? {
      return Ok(luna.number(target.get(key)?)?)
    }
  }
  fail f"thresholds.json has no target about {word}"
}

pure yes_no(ok: Bool) -> Str {
  if ok { "yes" } else { "no" }
}

pure threshold_rows(cells: List[luna.Cell], thresholds: Thresholds) -> Result[List[Str], Error] {
  let rule = thresholds.selected_guide_beats_current_docs
  let a = cells |> where { |cell| cell.condition == XSH_SELECTED }
  let b = cells |> where { |cell| cell.condition == XSH_BASELINE }
  let tasks = matched_tasks(a, b)
  return Ok(["No matched xsh-selected and xsh-baseline trials."]) when tasks.is_empty()
  let size = tasks.len()
  let draws = pyrandom.random_floats(SEED, ROUNDS * size)?
  let first: luna.Statistic = .Difference(luna.rate_table(a, tasks, .First)?, luna.rate_table(b, tasks, .First)?)
  let final: luna.Statistic = .Difference(luna.rate_table(a, tasks, .Final)?, luna.rate_table(b, tasks, .Final)?)
  let cut: luna.Statistic = .Reduction(luna.token_table(a, tasks, false), luna.token_table(b, tasks, false))
  let everyone = luna.all_of(size)
  let first_value = luna.evaluate(first, everyone)?
  let final_value = luna.evaluate(final, everyone)?
  let cut_value = luna.evaluate(cut, everyone)?
  let first_ci = luna.bootstrap(size, first, draws)?
  let final_ci = luna.bootstrap(size, final, draws)?
  let cut_ci = luna.bootstrap(size, cut, draws)?
  let first_target = target_of(rule.targets, "first", "improvement_at_least")?
  let token_target = target_of(rule.targets, "tokens", "reduction_at_least")?
  let guard_loss = rule.guard.loss_at_most
  let first_ok = if let value = first_value { value >= first_target } else { false }
  let token_ok = if let value = cut_value { value >= token_target } else { false }
  let guard_ok = if let value = final_value { value >= -guard_loss } else { false }
  let verdict = if (first_ok or token_ok) and guard_ok { "PASSES" } else { "DOES NOT PASS" }
  Ok([
    "| Pre-registered test (thresholds.json) | Value, selected − current docs [95% CI] | Threshold | Met |",
    "|---|---|---|---|",
    f"| First-attempt correct | {shown(first_value, first_ci)} points | ≥ +{(100.0 * first_target).format(precision: 0)} | {yes_no(first_ok)} |",
    f"| Reduction in tokens per solved task | {shown(cut_value, cut_ci)} % | ≥ {(100.0 * token_target).format(precision: 0)}% | {yes_no(token_ok)} |",
    f"| Correct within 3 programs (guard) | {shown(final_value, final_ci)} points | ≥ −{(100.0 * guard_loss).format(precision: 0)} | {yes_no(guard_ok)} |",
    "",
    f"Point estimates over {size} matched tasks: the selected guide {verdict} the pre-registered test. "
      + "An interval that spans the threshold makes the result a pilot indication, not a conclusion.",
  ])
}

pure paired_table(cells: List[luna.Cell], conditions: List[Str], track: luna.Track?, draws: List[Float]) -> Result[List[Str], Error] {
  var rows = luna.paired_header()
  for pair in PAIRS {
    continue unless pair.candidate in conditions and pair.baseline in conditions
    rows += luna.paired_rows(cells, pair.candidate, pair.baseline, track, false, draws)?[2..]
  }
  Ok(rows)
}

proc has_trials(out: Path) [fs, error] -> Result[Bool, Error] {
  let root = fp"{out}/trials"
  guard root.exists() else {
    return Ok(false)
  }
  for task in fs.children(root)? {
    continue unless task.kind == "dir"
    for cell in fs.children(task.path)? {
      return Ok(true) when cell.kind == "dir" and fp"{cell.path}/trial.json".exists()
    }
  }
  Ok(false)
}

proc discarded_cells(out: Path) [fs, error] -> Result[List[luna.Cell], Error] {
  let root = fp"{out}/discarded"
  guard root.exists() else {
    return Ok([])
  }
  var files: Map[Path] = {}
  let keys = collect {
    for task in fs.children(root)? {
      continue unless task.kind == "dir"
      for cell in fs.children(task.path)? {
        continue unless cell.kind == "dir"
        let file = fp"{cell.path}/trial.json"
        continue unless file.exists()
        let key = f"{task.name}\u{0}{cell.name}"
        yield key
        files[key] = file
      }
    }
  }
  let cells: List[luna.Cell] = collect {
    for key in keys |> sort() {
      if let record = trial.load(files.get(key)?)? {
        yield luna.cell_of(record)?
      }
    }
  }
  Ok(cells)
}

## report.render: the report of the runs, with the failure taxonomy of each file and the pre-registered test when given.
export proc render(runs: List[Path], taxonomy: List[Path], thresholds: Path?) [fs, error] -> Result[Str, Error] {
  var cells: List[luna.Cell] = []
  var absent: List[Absent] = []
  let manifests: List[Found] = collect {
    for out in runs {
      continue unless fp"{out}/manifest.json".exists() and has_trials(out)
      let found = load_cells(out)?
      yield found
      cells += found.cells
      absent += found.absent
    }
  }
  let held = session_rows(held_sessions(runs)?)?
  var lines = ["# Code mode report", ""]
  if cells.is_empty() {
    let closing = if held.is_empty() { ["No trial or session records."] } else { held }
    return Ok([@lines, @closing].join("\n") + "\n")
  }
  let conditions = ordered_conditions(cells)
  for found in manifests {
    let loaded = found.loaded
    lines += [
      f"- `{found.out.name()}`: phase {loaded.phase}, split {loaded.split}, model `{loaded.model}`, thinking requested "
        + f"`{loaded.thinking_requested}`, pi {loaded.pi_version}, {loaded.schedule.len()} planned cells, "
        + f"seed {loaded.seed}, created {loaded.created}",
    ]
  }
  lines += ["", f"Recorded cells: {cells.len()}. Missing or incomplete cells: {absent.len()}.", ""]
  if !absent.is_empty() {
    lines += [@[f"- {entry.cell}: {entry.state}" for entry in absent], ""]
  }
  let discarded: List[luna.Cell] = collect {
    for out in runs {
      yield @discarded_cells(out)?
    }
  }
  if !discarded.is_empty() {
    let tokens = discarded |> map { |cell| luna.total(cell.tokens) } |> sum()
    let calls = discarded |> map .model_calls |> sum()
    lines += [
      f"Discarded after an infrastructure failure and rerun: {discarded.len()} trials, {calls} model calls, "
        + f"{pynum.grouped_int(tokens)} tokens (not in the tables below).",
      "",
    ]
  }
  let infra = cells |> where(failed_cell)
  if !infra.is_empty() {
    lines += [
      "Infrastructure or provider failures (kept in the counts as not correct):",
      "",
      @[f"- {cell.task}/{cell.condition}/{cell.sample}: {listed(cell.statuses)}" for cell in infra],
      "",
    ]
  }
  let draws = pyrandom.random_floats(SEED, ROUNDS * luna.tasks_of(cells).len())?
  let tracks: List[luna.Track?] = [null, .Shared, .Native]
  let titles = ["All tasks", "Shared-capability track", "Native track"]
  for index in range(tracks.len()) {
    let track = tracks[index]
    lines += [f"## {titles[index]}", "", @luna.condition_rows(cells, conditions, track, false, draws)?, "", @paired_table(cells, conditions, track, draws)?, ""]
  }
  lines += [
    "Rates average samples within each task, then tasks; intervals bootstrap over tasks. Tokens per solved task "
      + "divide every recorded token of the condition's trials, failed ones included, by its solved trials; "
      + "uncached input + cache read + cache write + output (reasoning is inside output). Cost is pi's estimate "
      + "(`totalFromProvider: false`), not a provider-reported cost.",
    "",
    "## Per task",
    "",
    "Each cell lists the attempts of each sample: ✓ correct, W completed but wrong, F runtime "
      + "failure, R rejected by the checker, ∅ no answer, P provider error, I infrastructure error.",
    "",
    @luna.task_rows(cells, conditions),
    "",
    "## Accounting",
    "",
    @luna.accounting_rows(cells, conditions)?,
    "",
    "## Repairs",
    "",
    @luna.repair_rows(cells, conditions),
    "",
    @diagnostics_rows(cells)?,
    "",
    "## External commands",
    "",
    "Literal command heads in each trial's last program (`run CMD` in XSH, "
      + "`spawn`/`execFile` with a literal program in TypeScript).",
    "",
    @command_rows(cells, conditions),
    "",
  ]
  if let file = thresholds {
    lines += ["## Pre-registered held-out test", "", @threshold_rows(cells, json.read(file)?.require()?)?, ""]
  }
  lines += held
  if !taxonomy.is_empty() {
    var attempts: List[Entry] = []
    for file in taxonomy {
      attempts += json.read(file)?.require(Taxonomy)?.attempts
    }
    lines += [
      "## Failure taxonomy",
      "",
      "Every program that was not correct, classified by hand "
        + "(`results/*-taxonomy.json` holds each one with a note).",
      "",
      @taxonomy_rows(attempts, conditions),
      "",
    ]
  }
  Ok(lines.join("\n"))
}

pure suggested(code: Str) -> Category? {
  match code {
    "check.redundant-parens" => .SyntaxBinding
    "check.named-arg" => .SyntaxBinding
    "check.bare-print-ident" => .SyntaxBinding
    "parse.expected-ident" => .SyntaxBinding
    "check.standard-module-shadow" => .SyntaxBinding
    "check.return-outside-callable" => .SyntaxBinding
    "check.module-member" => .MissingApi
    "check.unknown-method" => .MissingApi
    "check.unknown-module-api" => .MissingApi
    "check.unresolved-name" => .MissingApi
    "check.try-result" => .ResultHandling
    "check.result-fallback" => .ResultHandling
    "check.type-mismatch" => .ResultHandling
    else => null
  }
}

pure codes_of(evaluation: Any) -> List[Str] {
  if evaluation == null { [] } else { json.get(evaluation, ["diagnostic_codes"], []).require(List[Str]) ?? [] }
}

## codemode.taxonomy_draft: a failure taxonomy with every program that was not correct and a category suggested from its first
## diagnostic code.
export proc taxonomy_draft(out: Path) [fs, error] -> Result[Str, Error] {
  let root = fp"{out}/trials"
  var files: Map[Path] = {}
  let keys = collect {
    if root.exists() {
      for task in fs.children(root)? {
        continue unless task.kind == "dir"
        for cell in fs.children(task.path)? {
          continue unless cell.kind == "dir"
          let file = fp"{cell.path}/trial.json"
          continue unless file.exists()
          let key = f"{task.name}\u{0}{cell.name}"
          yield key
          files[key] = file
        }
      }
    }
  }
  let entries = collect {
    for key in keys |> sort() {
      let record = trial.load(files.get(key)?)?
      guard let found = record else {
        continue
      }
      for attempt in found.attempts {
        continue when attempt.status == "correct"
        let codes = codes_of(attempt.evaluation)
        let chosen: Category? = if attempt.status == "infra-error" or attempt.status == "provider-error" {
          .HarnessProvider
        } else if !codes.is_empty() {
          suggested(codes[0])
        } else {
          null
        }
        let category = if let named = chosen { f"{named}" } else { "" }
        yield pyjson.object([
          pyjson.Member(key: "cell", value: json.encode(found.cell)?),
          pyjson.Member(key: "attempt", value: f"{attempt.index}"),
          pyjson.Member(key: "condition", value: json.encode(found.condition)?),
          pyjson.Member(key: "task", value: json.encode(found.task)?),
          pyjson.Member(key: "status", value: json.encode(attempt.status)?),
          pyjson.Member(key: "codes", value: pyjson.array([json.encode(code)? for code in codes])),
          pyjson.Member(key: "category", value: json.encode(category)?),
          pyjson.Member(key: "note", value: "\"\""),
        ])?
      }
    }
  }
  let body = pyjson.object([
    pyjson.Member(key: "run", value: json.encode(out.name())?),
    pyjson.Member(key: "attempts", value: pyjson.array(entries)),
  ])?
  Ok(pyjson.indented(body)? + "\n")
}
