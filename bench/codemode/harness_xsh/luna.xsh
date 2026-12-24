##! Scores a Luna run, as luna-report prints it: only complete attested pairs count,
##! rates average samples within a task and then tasks, and intervals bootstrap over tasks.

use config
use pynum
use pyrandom

const ROUNDS = 4000
const SEED = 7
const TS_CONDITION = "ts"
const LUNA_TRIAL_SCHEMA = "codemode-luna-trial/1"
const TOKEN_FIELDS = ["input", "cache_read", "cache_write", "output", "reasoning"]
const SOLVE_TOKEN_FIELDS = ["input", "cache_read", "cache_write", "output"]

## A task's track.
export enum Track: Str { Shared = "shared", Native = "native" }

## The language a condition writes.
export enum Arm: Str { Xsh = "xsh", Ts = "ts" }

## A trial record's lifecycle state.
export enum RecordState: Str { Running = "running", Done = "done", InfraError = "infra-error", Unscored = "unscored" }

## How a program or its attempt ended: a Luna cell scores only the first five.
export enum Program: Str {
  Correct = "correct",
  Wrong = "wrong",
  Failed = "failed",
  Rejected = "rejected",
  NoAnswer = "no-answer",
  InfraFailure = "infra-error",
  ProviderFailure = "provider-error",
}

## The cell measure a registered comparison reads.
export enum Key: Str { First = "first", Final = "final", FirstExecuted = "first_executed", TokensRatio = "tokens_ratio" }

## The route a plan requested.
export type Route = {provider: Str, model: Str, reasoning: Str}

## A context the plan pins by digest.
export type ContextPin = {file: Str, sha256: Str}

## The plan's per-cell program budget.
export type Budget = {programs: Int}

## One scheduled cell.
export type Item = {cell: Str, task: Str, condition: Str, sample: Int}

## The fields of luna-plan.json the report reads; `conditions` keeps the plan's context order and `route` is
## the author route, Luna for a plan that names none.
export type Plan = {
  route: config.AuthorRoute,
  requested: Route,
  required_evidence: Str,
  budget: Budget,
  contexts: Map[ContextPin],
  tasks: Map[Str],
  schedule: List[Item],
  conditions: List[Str],
}

## One attempt of trial.json, every field required as trial.Attempt requires it.
export type Attempt = {
  index: Int,
  prompt_file: Str,
  prompt_chars: Int,
  prompt_sections: Any,
  reply_file: Str,
  reply: Any,
  interruptions: List[Any],
  extraction: Str,
  code_file: Str?,
  evaluation: Any,
  status: Str,
  detail: Str,
  feedback: Str?,
  started: Any,
  finished: Any,
}

## trial.json as trial.TrialRecord reads it.
export type TrialRecord = {
  schema: Str,
  cell: Str,
  task: Str,
  task_digest: Str,
  track: Track,
  condition: Str,
  arm: Str,
  context_digest: Str?,
  sample: Int,
  model: Str,
  thinking_requested: Str,
  state: RecordState,
  attempts: List[Attempt],
  started: Any,
  finished: Any,
}

## Whether a scheduled cell scores, and why not: UnscoredAttempt carries the status its last attempt recorded.
export enum CellState {
  Attested,
  Missing,
  RecordMismatch,
  Incomplete,
  Synthetic,
  Ended(RecordState),
  UnscoredAttempt(Str),
  AttestationUnavailable,
  AttestationMismatch,
  AuthorBoundaryError,
  BudgetMismatch,
  Unmatched,
}

## How a condition's reply content may be shaped.
export enum ContentKind: Str { Text = "text", Thinking = "thinking" }

## A scheduled cell with the record found for it, if any.
export type Found = {item: Item, record: TrialRecord?}

## The registered measure a decision row reads.
export type Measure = {measure: Str, key: Key, margin: Float}

## The parts of a preregistration the decision reads.
export type Registration = {
  max_excluded_fraction: Float,
  primary: Measure,
  secondary: List[Measure],
  sensitivity_measure: Str,
  sensitivity_excluded: List[Str],
}

## Token usage summed over a cell's replies; unknown counts usage fields the provider left out.
export type Tokens = {
  input: Int,
  cache_read: Int,
  cache_write: Int,
  output: Int,
  reasoning: Int,
  unknown: Int,
  solve_unknown: Bool,
  cost: Float,
  cost_unknown: Int,
}

## What a cell keeps of one attempt: the diagnostic codes it was rejected with and the external commands its program starts.
export type AttemptView = {codes: List[Str], commands: List[Str]}

## A scored cell.
export type Cell = {
  task: Str,
  track: Track,
  condition: Str,
  sample: Int,
  statuses: List[Program],
  first: Bool,
  final: Bool,
  tokens: Tokens,
  model_calls: Int,
  checks: Int,
  runs: Int,
  model_seconds: Float,
  program_seconds: Float,
  authoring_seconds: Float,
  prompt_input: Int?,
  interruptions: Int,
  thinking: List[Str],
  duplicate_writes: Int,
  rejected_inputs: Int,
  state: RecordState,
  attempts: List[AttemptView],
}

## The rendered report and whether the run is complete enough to read.
export type Rendered = {text: Str, complete: Bool}

## A bootstrap interval.
export type Bounds = {low: Float, high: Float}

type Excluded = {item: Item, state: CellState, record: TrialRecord?}

## Per-task rates scaled to a common power of two, so a resampled mean is one exact division.
export type RateTable = {numerators: List[Int], exponent: Int}

## Per-task tokens and solved counts; a task is unknown when strict scoring found a usage field missing.
export type TokenTable = {tokens: List[Int], solved: List[Int], unknown: List[Bool]}

## What a bootstrap resamples tasks for.
export enum Statistic {
  Rate(RateTable),
  Difference(RateTable, RateTable),
  PerSolved(TokenTable),
  TokenRatio(TokenTable, TokenTable),
  Reduction(TokenTable, TokenTable),
}

## float(value) of a decoded JSON number.
export pure number(value: Any) -> Result[Float, Error] {
  if let Ok(decimal) = value.require(Float) {
    Ok(decimal)
  } else {
    Ok(value.require(Int)?.float())
  }
}

pure truncated(value: Any) -> Result[Int, Error] {
  if let Ok(whole) = value.require(Int) {
    Ok(whole)
  } else {
    let decimal = value.require(Float)?
    if decimal >= 0.0 { decimal.floor() } else { Ok(-(-decimal).floor()?) }
  }
}

pure truthy(value: Any) -> Bool {
  guard value != null else {
    return false
  }
  if let Ok(flag) = value.require(Bool) {
    return flag
  }
  if let Ok(whole) = value.require(Int) {
    return whole != 0
  }
  if let Ok(decimal) = value.require(Float) {
    return decimal != 0.0
  }
  if let Ok(text) = value.require(Str) {
    return !text.is_empty()
  }
  if let Ok(items) = value.require(List[Any]) {
    return !items.is_empty()
  }
  if let Ok(fields) = value.require(Map[Any]) {
    return !fields.is_empty()
  }
  true
}

pure field(value: Any, key: Str) -> Any {
  json.get(value, [key], null)
}

pure object(value: Any) -> Result[Map[Any], Error] {
  value.require()
}

pure is_text(value: Any, expected: Str) -> Bool {
  if let Ok(text) = value.require(Str) {
    text == expected
  } else {
    false
  }
}

pure is_flag(value: Any, expected: Bool) -> Bool {
  if let Ok(flag) = value.require(Bool) {
    flag == expected
  } else {
    false
  }
}

pure is_route(value: Any, expected: Route) -> Bool {
  if let Ok(route) = value.require_exact(Route) {
    route == expected
  } else {
    false
  }
}

type ReportedRoute = {provider: Str, model: Str, reasoning: Str?}

pure is_unreported_reasoning(value: Any, expected: Route) -> Bool {
  if let Ok(route) = value.require_exact(ReportedRoute) {
    route.provider == expected.provider and route.model == expected.model and route.reasoning == null
  } else {
    false
  }
}

pure arm_of(condition: Str) -> Arm {
  if condition == TS_CONDITION { .Ts } else { .Xsh }
}

pure arm_matches(text: Str, expected: Arm) -> Bool {
  if let Ok(arm) = text.require(Arm) {
    arm == expected
  } else {
    false
  }
}

pure state_name(state: RecordState) -> Str {
  match state {
    Running => "running"
    Done => "done"
    InfraError => "infra-error"
    Unscored => "unscored"
  }
}

pure state_text(state: CellState) -> Str {
  match state {
    Attested => "attested"
    Missing => "missing"
    RecordMismatch => "record-mismatch"
    Incomplete => "incomplete"
    Synthetic => "synthetic"
    Ended(lifecycle) => state_name(lifecycle)
    UnscoredAttempt(status) => status
    AttestationUnavailable => "attestation-unavailable"
    AttestationMismatch => "attestation-mismatch"
    AuthorBoundaryError => "author-boundary-error"
    BudgetMismatch => "budget-mismatch"
    Unmatched => "unmatched"
  }
}

pure short(status: Program) -> Str {
  match status {
    Correct => "✓"
    Wrong => "W"
    Failed => "F"
    Rejected => "R"
    NoAnswer => "∅"
    InfraFailure => "I"
    ProviderFailure => "P"
  }
}

## Usage summed over every reply of a record.
export pure tokens_of(record: TrialRecord) -> Result[Tokens, Error] {
  let usages = [object(field(attempt.reply, "usage"))? for attempt in record.attempts]
  var known: Map[Int] = {}
  var missing: Map[Int] = {}
  for name in TOKEN_FIELDS {
    var sum = 0
    var absent = 0
    for usage in usages {
      let value = usage.get(name) ?? null
      if value == null {
        absent += 1
      } else {
        sum += truncated(value)?
      }
    }
    known[name] = sum
    missing[name] = absent
  }
  var cost = 0.0
  var cost_unknown = 0
  for usage in usages {
    let estimate = usage.get("cost_estimate") ?? null
    if estimate == null {
      cost_unknown += 1
    } else {
      cost += number(estimate)?
    }
  }
  Ok(Tokens(
    input: known.get("input")?,
    cache_read: known.get("cache_read")?,
    cache_write: known.get("cache_write")?,
    output: known.get("output")?,
    reasoning: known.get("reasoning")?,
    unknown: [missing.get(name)? for name in TOKEN_FIELDS] |> sum(),
    solve_unknown: [missing.get(name)? for name in SOLVE_TOKEN_FIELDS] |> any { . > 0 },
    cost:,
    cost_unknown:,
  ))
}

## Uncached input + cache read + cache write + output; reasoning is inside output.
export pure total(tokens: Tokens) -> Int {
  tokens.input + tokens.cache_read + tokens.cache_write + tokens.output
}

pure outcome_in(call: Any, outcomes: List[Str]) -> Bool {
  let outcome = field(call, "outcome")
  outcomes |> any { |name| is_text(outcome, name) }
}

pure scores(status: Str) -> Bool {
  if let Ok(found) = status.require(Program) { found != InfraFailure and found != ProviderFailure } else { false }
}

pure strings_of(value: Any) -> List[Str] {
  if let Ok(items) = value.require(List[Str]) { items } else { [] }
}

## report.cell_of for a record whose attempts all scored.
export pure cell_of(record: TrialRecord) -> Result[Cell, Error] {
  let tokens = tokens_of(record)?
  var checks = 0
  var runs = 0
  var interruptions = 0
  var duplicates = 0
  var rejected = 0
  var model_seconds = 0.0
  var program_seconds = 0.0
  var thinking = []
  var views: List[AttemptView] = []
  for attempt in record.attempts {
    let reply = attempt.reply
    model_seconds += number(field(reply, "wall_seconds"))?
    interruptions += attempt.interruptions.len()
    let level = field(reply, "thinking_level")
    if truthy(level) {
      let name = level.require(Str)?
      thinking += [name] when name not in thinking
    }
    let evaluation: Map[Any] = if truthy(attempt.evaluation) { object(attempt.evaluation)? } else { {} }
    views += [AttemptView(codes: strings_of(evaluation.get("diagnostic_codes") ?? null), commands: strings_of(evaluation.get("commands") ?? null))]
    if truthy(evaluation.get("check") ?? null) {
      checks += 1
      if "check_seconds" in evaluation {
        program_seconds += number(evaluation.get("check_seconds")?)?
      }
    }
    let variants = if "variants" in evaluation { evaluation.get("variants")?.require(List[Any])? } else { [] }
    for variant in variants {
      runs += 1
      program_seconds += number(field(field(variant, "execution"), "seconds"))?
      let calls = field(variant, "calls").require(List[Any])?
      duplicates += calls |> where { |call| outcome_in(call, ["duplicate-write"]) } |> count()
      rejected += calls |> where { |call| outcome_in(call, ["rejected-input", "unknown-operation"]) } |> count()
    }
  }
  let statuses = [attempt.status.require(Program)? for attempt in record.attempts]
  let started = number(record.started)?
  let finished = if truthy(record.finished) { number(record.finished)? } else { started }
  var prompt_input = null
  if !record.attempts.is_empty() {
    let first_input = field(field(record.attempts[0].reply, "usage"), "input")
    if first_input != null {
      prompt_input = first_input.require(Int)?
    }
  }
  Ok(Cell(
    task: record.task,
    track: record.track,
    condition: record.condition,
    sample: record.sample,
    statuses:,
    first: !statuses.is_empty() and statuses[0] == .Correct,
    final: !statuses.is_empty() and statuses[-1] == .Correct,
    tokens:,
    model_calls: record.attempts.len(),
    checks:,
    runs:,
    model_seconds:,
    program_seconds:,
    authoring_seconds: finished - started,
    prompt_input:,
    interruptions:,
    thinking:,
    duplicate_writes: duplicates,
    rejected_inputs: rejected,
    state: record.state,
    attempts: views,
  ))
}

## report.luna_cell_state: "attested", or why the cell cannot score.
export pure cell_state(record: TrialRecord, item: Item, plan: Plan) -> Result[CellState, Error] {
  let wanted = plan.requested
  let task_digest = plan.tasks.get(item.task)?
  let context_digest = plan.contexts.get(item.condition)?.sha256
  let same_identity = record.schema == LUNA_TRIAL_SCHEMA
    and record.cell == item.cell
    and record.task == item.task
    and record.condition == item.condition
    and record.sample == item.sample
    and record.model == f"{wanted.provider}/{wanted.model}"
    and record.thinking_requested == wanted.reasoning
    and record.task_digest == task_digest
    and record.context_digest == context_digest
    and arm_matches(record.arm, arm_of(item.condition))
  return Ok(RecordMismatch) unless same_identity
  return Ok(Incomplete) when record.attempts.is_empty() or record.state == .Running
  for attempt in record.attempts {
    if is_flag(field(field(attempt.reply, "attestation"), "synthetic"), true) {
      return Ok(Synthetic)
    }
  }
  if record.state != .Done {
    return Ok(if record.state == .Unscored { UnscoredAttempt(record.attempts[-1].status) } else { Ended(record.state) })
  }
  for attempt in record.attempts {
    let reply = object(attempt.reply)?
    let evidence = object(reply.get("attestation") ?? json.decode("{}")?)?
    let actual = evidence.get("reported_actual") ?? null
    let reasoning_reported = plan.route == .Luna
    let reported_matches = is_text(reply.get("provider") ?? null, wanted.provider)
      and is_text(reply.get("model") ?? null, wanted.model)
      and (if reasoning_reported { is_text(reply.get("thinking_level") ?? null, wanted.reasoning) } else { (reply.get("thinking_level") ?? null) == null })
    if !is_text(evidence.get("source") ?? null, plan.required_evidence) or !is_flag(evidence.get("synthetic") ?? null, false) {
      return Ok(AttestationUnavailable)
    }
    if !is_text(evidence.get("status") ?? null, "attested")
      or !is_route(evidence.get("requested") ?? null, wanted)
      or !(if reasoning_reported { is_route(actual, wanted) } else { is_unreported_reasoning(actual, wanted) })
      or !reported_matches {
      return Ok(AttestationMismatch)
    }
    let kinds = (reply.get("content_kinds") ?? json.decode("[]")?).require(List[Str])?
    if kinds |> any { |kind| kind.require(ContentKind) is Err(_) } {
      return Ok(AuthorBoundaryError)
    }
    return Ok(Incomplete) unless scores(attempt.status)
  }
  return Ok(BudgetMismatch) when record.attempts.len() > plan.budget.programs
  Ok(Attested)
}

pure resample(draws: List[Float], size: Int, round: Int) -> Result[List[Int], Error] {
  let scale = size.float()
  Ok([(draws[round * size + offset] * scale).floor()? for offset in range(size)])
}

pure rate_of(table: RateTable, sample: List[Int]) -> Result[Float?, Error] {
  return Ok(null) when sample.is_empty()
  let numerator = [table.numerators[index] for index in sample] |> sum()
  Ok(pynum.scaled_mean(numerator, sample.len(), table.exponent)?)
}

pure per_solved_of(table: TokenTable, sample: List[Int]) -> Float? {
  return null when sample |> any { |index| table.unknown[index] }
  let solved = [table.solved[index] for index in sample] |> sum()
  return null when solved == 0
  let tokens = [table.tokens[index] for index in sample] |> sum()
  tokens.float() / solved.float()
}

## The value of a statistic over the tasks a sample picks; null when it is undefined there.
export pure evaluate(statistic: Statistic, sample: List[Int]) -> Result[Float?, Error] {
  match statistic {
    Rate(table) => rate_of(table, sample)
    Difference(candidate, baseline) => {
      let x = rate_of(candidate, sample)?
      let y = rate_of(baseline, sample)?
      Ok(if x == null or y == null { null } else { x - y })
    }
    PerSolved(table) => Ok(per_solved_of(table, sample))
    TokenRatio(candidate, baseline) => {
      let x = per_solved_of(candidate, sample)
      let y = per_solved_of(baseline, sample)
      Ok(if x == null or y == null or y == 0.0 { null } else { x / y })
    }
    Reduction(candidate, baseline) => {
      let x = per_solved_of(candidate, sample)
      let y = per_solved_of(baseline, sample)
      Ok(if x == null or y == null or y == 0.0 { null } else { 1.0 - x / y })
    }
  }
}

# Select without sorting every draw. Each bucket keeps the input order, including equal
# values: the previous stable sort preserved the sign of each zero at its original tie rank.
pure select_rank(values: List[Float], rank: Int) -> Float {
  var rest = values
  var wanted = rank
  while rest.len() > 1 {
    let pivot = rest[rest.len() / 2]
    var lower = []
    var equal = []
    var higher = []
    for value in rest {
      if value < pivot {
        lower += [value]
      } else if value > pivot {
        higher += [value]
      } else {
        equal += [value]
      }
    }
    let upper = rest.len() - higher.len()
    if wanted < lower.len() {
      rest = lower
    } else if wanted >= upper {
      rest = higher
      wanted -= upper
    } else {
      return equal[wanted - lower.len()]
    }
  }
  rest[0]
}

## report.bootstrap: the 95% percentile interval of a statistic over resampled tasks.
export pure bootstrap(size: Int, statistic: Statistic, draws: List[Float]) -> Result[Bounds?, Error] {
  return Ok(null) when size == 0
  let values: List[Float] = collect {
    for round in range(ROUNDS) {
      let value = evaluate(statistic, resample(draws, size, round)?)?
      yield value when value != null
    }
  }
  bounds_of(values)
}

pure bounds_of(values: List[Float]) -> Result[Bounds?, Error] {
  return Ok(null) when values.is_empty()
  let count = values.len()
  let low = (count.float() * 0.025).floor()?
  let high = (count.float() * 0.975).floor()?
  Ok(Bounds(low: select_rank(values, low), high: select_rank(values, high)))
}

type RowBounds = {first: Bounds?, final: Bounds?, tokens: Bounds?}
type RowScores = {first: List[Float], final: List[Float], tokens: List[Float]}

# The row's measures use identical draws. Share each round's task indexes,
# but keep the order and undefined-sample filtering for every measure. Keep
# only one window of indexes live, independent of the number of rounds.
pure row_bounds(size: Int, first: Statistic, final: Statistic, tokens: Statistic?, draws: List[Float]) -> Result[RowBounds, Error] {
  const window = 128
  let groups = collect {
    for chunk in range((ROUNDS + window - 1) / window) {
      let start = chunk * window
      let count = if ROUNDS - start < window { ROUNDS - start } else { window }
      let samples = [resample(draws, size, start + offset)? for offset in range(count)]
      yield RowScores(
        first: score_samples(first, samples)?,
        final: score_samples(final, samples)?,
        tokens: if let stat = tokens { score_samples(stat, samples)? } else { [] },
      )
    }
  }
  let first_values = collect { for group in groups { yield @group.first } }
  let final_values = collect { for group in groups { yield @group.final } }
  let token_values = collect { for group in groups { yield @group.tokens } }
  Ok(RowBounds(first: bounds_of(first_values)?, final: bounds_of(final_values)?, tokens: bounds_of(token_values)?))
}

pure score_samples(stat: Statistic, samples: List[List[Int]]) -> Result[List[Float], Error] {
  Ok(collect {
    for sample in samples {
      let value = evaluate(stat, sample)?
      yield value when value != null
    }
  })
}

## The indexes of every task.
export pure all_of(size: Int) -> List[Int] {
  [index for index in range(size)]
}

## The tasks of the cells, sorted.
export pure tasks_of(cells: List[Cell]) -> List[Str] {
  cells |> map .task |> unique-by . |> sort()
}

pure ran(status: Program) -> Bool {
  status != Rejected
}

## Whether the first attempt the checker accepted was correct; a cell it rejected throughout is not.
export pure first_executed(cell: Cell) -> Bool {
  let executed = cell.statuses |> where(ran)
  !executed.is_empty() and executed[0] == .Correct
}

## The per-task rates of one key.
export pure rate_table(cells: List[Cell], tasks: List[Str], key: Key) -> Result[RateTable, Error] {
  let rates: List[Float] = collect {
    for task in tasks {
      let mine = cells |> where .task == task
      let hits = mine |> where { |cell| if key == First { cell.first } else if key == FirstExecuted { first_executed(cell) } else { cell.final } } |> count()
      yield pynum.ratio(hits, mine.len())?
    }
  }
  let scaled = pynum.common_scale(rates)?
  Ok(RateTable(scaled.numerators, scaled.exponent))
}

## The token table of the cells' tasks; strict scoring makes a task unknown when any cell lacks a usage field.
export pure token_table(cells: List[Cell], tasks: List[Str], strict: Bool) -> TokenTable {
  var tokens = []
  var solved = []
  var unknown = []
  for task in tasks {
    let mine = cells |> where .task == task
    tokens += [mine |> map { |cell| total(cell.tokens) } |> sum()]
    solved += [mine |> where .final |> count()]
    let lacking = mine |> any { |cell| cell.tokens.solve_unknown }
    unknown += [strict and lacking]
  }
  TokenTable(tokens:, solved:, unknown:)
}

## report.pct.
export pure pct(value: Float?) -> Str {
  if value == null { "n/a" } else { (100.0 * value).format(precision: 1) + "%" }
}

## report.interval for a rate.
export pure interval(bounds: Bounds?) -> Str {
  if bounds == null { "n/a" } else { f"[{(100.0 * bounds.low).format(precision: 1)}, {(100.0 * bounds.high).format(precision: 1)}]" }
}

pure token_interval(bounds: Bounds?) -> Str {
  if bounds == null { "n/a" } else { f"[{pynum.grouped(bounds.low, 0)}, {pynum.grouped(bounds.high, 0)}]" }
}

pure in_track(cell: Cell, track: Track?) -> Bool {
  track == null or cell.track == track
}

pure count_status(cells: List[Cell], status: Program) -> Int {
  cells |> map { |cell| cell.statuses |> where . == status |> count() } |> sum()
}

## report.condition_rows.
export pure condition_rows(cells: List[Cell], conditions: List[Str], track: Track?, strict: Bool, draws: List[Float]) -> Result[List[Str], Error] {
  var rows = [
    "| Condition | Trials | First-attempt correct [95% CI] | Correct within 3 [95% CI] | Tokens per solved task [95% CI] "
      + "| Est. cost per solved (pi, not provider) | Mean authoring s/trial | Static rejections | Runtime failures "
      + "| Completed but wrong | Mean programs/trial |",
    "|---|---|---|---|---|---|---|---|---|---|---|",
  ]
  for condition in conditions {
    let mine = cells |> where { |cell| cell.condition == condition and in_track(cell, track) }
    continue when mine.is_empty()
    let tasks = tasks_of(mine)
    let size = tasks.len()
    let firsts = Rate(rate_table(mine, tasks, .First)?)
    let finals = Rate(rate_table(mine, tasks, .Final)?)
    let solves = PerSolved(token_table(mine, tasks, strict))
    let tokens = evaluate(solves, all_of(size))?
    let bounds = row_bounds(size, firsts, finals, if strict and tokens == null { null } else { solves }, draws)?
    let solved = mine |> where .final |> count()
    let cost = pynum.fsum(mine |> map { |cell| cell.tokens.cost })
    var cost_text = if solved > 0 { "$" + (cost / solved.float()).format(precision: 4) } else { "undefined (none solved)" }
    let costless = mine |> any { |cell| cell.tokens.cost_unknown > 0 }
    if strict and costless {
      cost_text = "unknown"
    }
    let rejected = count_status(mine, .Rejected)
    let failed = count_status(mine, .Failed)
    let wrong = count_status(mine, .Wrong)
    let programs = count_status(mine, .Correct) + wrong + failed + rejected
    let authoring = pynum.mean(mine |> map .authoring_seconds)?
    let programs_per_trial = pynum.int_mean(mine |> map { |cell| cell.statuses.len() })?
    let tokens_text = if tokens == null { "undefined" } else { pynum.grouped(tokens, 0) }
    rows += [
      f"| {condition} | {mine.len()} | {pct(evaluate(firsts, all_of(size))?)} {interval(bounds.first)} "
        + f"| {pct(evaluate(finals, all_of(size))?)} {interval(bounds.final)} "
        + f"| {tokens_text} {token_interval(bounds.tokens)} "
        + f"| {cost_text} | {authoring.format(precision: 0)} "
        + f"| {rejected}/{programs} | {failed}/{programs} | {wrong}/{programs} "
        + f"| {programs_per_trial.format(precision: 2)} |",
    ]
  }
  Ok(rows)
}

pure matched(cells: List[Cell], candidate: Str, baseline: Str) -> List[Str] {
  let theirs = tasks_of(cells |> where .condition == baseline)
  tasks_of(cells |> where .condition == candidate) |> where { |task| task in theirs }
}

## The header of report.paired_rows.
export pure paired_header() -> List[Str] {
  [
    "| Comparison | Matched tasks | First-attempt difference [95% CI] | Final difference [95% CI] "
      + "| Tokens per solved, ratio |",
    "|---|---|---|---|---|",
  ]
}

## report.paired_rows for one comparison.
export pure paired_rows(cells: List[Cell], candidate: Str, baseline: Str, track: Track?, strict: Bool, draws: List[Float]) -> Result[List[Str], Error] {
  var rows = paired_header()
  let mine = cells |> where { |cell| in_track(cell, track) }
  let a = mine |> where .condition == candidate
  let b = mine |> where .condition == baseline
  let tasks = matched(mine, candidate, baseline)
  return Ok(rows) when tasks.is_empty()
  let size = tasks.len()
  let first = Difference(rate_table(a, tasks, .First)?, rate_table(b, tasks, .First)?)
  let final = Difference(rate_table(a, tasks, .Final)?, rate_table(b, tasks, .Final)?)
  let ratio = TokenRatio(token_table(a, tasks, strict), token_table(b, tasks, strict))
  let r = evaluate(ratio, all_of(size))?
  let bounds = row_bounds(size, first, final, if r == null { null } else { ratio }, draws)?
  let ratio_text = if r == null {
    "undefined"
  } else {
    let ci = bounds.tokens
    if ci == null {
      r.format(precision: 2)
    } else {
      f"{r.format(precision: 2)} [{ci.low.format(precision: 2)}, {ci.high.format(precision: 2)}]"
    }
  }
  rows += [
    f"| {candidate} − {baseline} | {size} | {pct(evaluate(first, all_of(size))?)} {interval(bounds.first)} "
      + f"| {pct(evaluate(final, all_of(size))?)} {interval(bounds.final)} | {ratio_text} |",
  ]
  Ok(rows)
}

## The first-executed table of one track: a row per condition, then the candidate minus the baseline.
export pure first_executed_rows(cells: List[Cell], conditions: List[Str], candidate: Str, baseline: Str, track: Track?, draws: List[Float]) -> Result[List[Str], Error] {
  var rows = [
    "| Condition | Trials | First-executed correct [95% CI] | Trials rejected on every attempt |",
    "|---|---|---|---|",
  ]
  for condition in conditions {
    let mine = cells |> where { |cell| cell.condition == condition and in_track(cell, track) }
    continue when mine.is_empty()
    let tasks = tasks_of(mine)
    let size = tasks.len()
    let rate = Rate(rate_table(mine, tasks, .FirstExecuted)?)
    let idle = mine |> where { |cell| !(cell.statuses |> any(ran)) } |> count()
    rows += [f"| {condition} | {mine.len()} | {pct(evaluate(rate, all_of(size))?)} {interval(bootstrap(size, rate, draws)?)} | {idle} |"]
  }
  let mine = cells |> where { |cell| in_track(cell, track) }
  let a = mine |> where .condition == candidate
  let b = mine |> where .condition == baseline
  let tasks = matched(mine, candidate, baseline)
  return Ok(rows) when tasks.is_empty()
  let size = tasks.len()
  let difference = Difference(rate_table(a, tasks, .FirstExecuted)?, rate_table(b, tasks, .FirstExecuted)?)
  rows += [
    "",
    "| Comparison | Matched tasks | First-executed difference [95% CI] |",
    "|---|---|---|",
    f"| {candidate} − {baseline} | {size} | {pct(evaluate(difference, all_of(size))?)} {interval(bootstrap(size, difference, draws)?)} |",
  ]
  Ok(rows)
}

## report.task_rows.
export pure task_rows(cells: List[Cell], conditions: List[Str]) -> List[Str] {
  var rows = ["| Task | Track | " + conditions.join(" | ") + " |", "|---|---|" + ["---|" for _ in conditions].join("")]
  for task in tasks_of(cells) {
    let mine = cells |> where .task == task
    let track = mine[0].track
    let parts: List[Str] = collect {
      for condition in conditions {
        let samples = mine |> where .condition == condition |> sort-by .sample
        if samples.is_empty() {
          yield "—"
          continue
        }

        let attempts = [if cell.statuses.is_empty() { "∅" } else { [short(s) for s in cell.statuses].join("/") } for cell in samples]
        yield attempts.join(" ")
      }
    }
    rows += [f"| {task} | {track_name(track)} | " + parts.join(" | ") + " |"]
  }
  rows
}

pure track_name(track: Track) -> Str {
  match track {
    Shared => "shared"
    Native => "native"
  }
}

## report.repair_rows.
export pure repair_rows(cells: List[Cell], conditions: List[Str]) -> List[Str] {
  var rows = [
    "| Condition | Trials repaired | Correct after repair | Rejections then correct | Failures then correct |",
    "|---|---|---|---|---|",
  ]
  for condition in conditions {
    let mine = cells |> where { |cell| cell.condition == condition and cell.statuses.len() > 1 }
    let solved = mine |> where .final
    let after_rejection = solved |> where { |cell| cell.statuses[0] == Rejected } |> count()
    let after_failure = solved |> where { |cell| cell.statuses[0] == Failed } |> count()
    rows += [f"| {condition} | {mine.len()} | {solved.len()} | {after_rejection} | {after_failure} |"]
  }
  rows
}

## report.accounting_rows.
export pure accounting_rows(cells: List[Cell], conditions: List[Str]) -> Result[List[Str], Error] {
  var rows = [
    "| Condition | Model calls | Checks | Program runs | Uncached input | Cache read | Cache write | Output "
      + "| of which reasoning | Unknown usage fields | Mean first-prompt input | Model s | Program s | Provider interruptions "
      + "| Duplicate writes | Rejected service inputs | Reported thinking |",
    "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|",
  ]
  for condition in conditions {
    let mine = cells |> where .condition == condition
    continue when mine.is_empty()
    let prompts: List[Int] = collect {
      for cell in mine {
        let input = cell.prompt_input
        yield input when input != null
      }
    }
    let prompt_mean = if prompts.is_empty() { 0.0 } else { pynum.int_mean(prompts)? }
    var thinking = []
    for cell in mine {
      for name in cell.thinking {
        thinking += [name] when name not in thinking
      }
    }
    let input = mine |> map { |cell| cell.tokens.input } |> sum()
    let cache_read = mine |> map { |cell| cell.tokens.cache_read } |> sum()
    let cache_write = mine |> map { |cell| cell.tokens.cache_write } |> sum()
    let output = mine |> map { |cell| cell.tokens.output } |> sum()
    let reasoning = mine |> map { |cell| cell.tokens.reasoning } |> sum()
    let unknown = mine |> map { |cell| cell.tokens.unknown } |> sum()
    rows += [
      f"| {condition} | {mine |> map .model_calls |> sum()} | {mine |> map .checks |> sum()} | {mine |> map .runs |> sum()} "
        + f"| {pynum.grouped_int(input)} | {pynum.grouped_int(cache_read)} | {pynum.grouped_int(cache_write)} | {pynum.grouped_int(output)} "
        + f"| {pynum.grouped_int(reasoning)} | {unknown} | {pynum.grouped(prompt_mean, 0)} | {pynum.grouped(pynum.fsum(mine |> map .model_seconds), 0)} "
        + f"| {pynum.grouped(pynum.fsum(mine |> map .program_seconds), 0)} | {mine |> map .interruptions |> sum()} "
        + f"| {mine |> map .duplicate_writes |> sum()} | {mine |> map .rejected_inputs |> sum()} | {(thinking |> sort()).join(", ")} |",
    ]
  }
  Ok(rows)
}

## Read the confidence bounds against the registered strict difference or ratio margin.
export pure margin_reading(bounds: Bounds?, margin: Float, ratio: Bool) -> Str {
  guard bounds != null else {
    return "undefined"
  }
  return if bounds.high < margin { "comparable" } else { "not established" } when ratio
  return "comparable" when bounds.low > -margin
  if bounds.high < -margin { "worse" } else { "inconclusive" }
}

pure difference_of(a: List[Cell], b: List[Cell], tasks: List[Str], key: Key) -> Result[Statistic, Error] {
  Ok(Difference(rate_table(a, tasks, key)?, rate_table(b, tasks, key)?))
}

## Render the registered comparisons, or reject excessive exclusions before sampling.
export pure decision_rows(
  cells: List[Cell],
  xsh: Str,
  registration: Registration,
  excluded_pairs: Int,
  planned_pairs: Int,
  draws: List[Float],
) -> Result[List[Str], Error] {
  let limit = registration.max_excluded_fraction
  var rows = [f"Excluded pairs: {excluded_pairs} of {planned_pairs}; the registered limit is {pct(limit)} of pairs.", ""]
  if excluded_pairs.float() > limit * planned_pairs.float() {
    return Ok([@rows, "The run is invalid: more pairs were excluded than the preregistration allows. No comparison is read."])
  }
  let a = cells |> where .condition == xsh
  let b = cells |> where .condition == TS_CONDITION
  let tasks = matched(cells, xsh, TS_CONDITION)
  let size = tasks.len()
  rows += ["| Measure | Estimate [95% CI] | Margin | Reading |", "|---|---|---|---|"]
  let measures = [registration.primary, @registration.secondary]
  for index in range(measures.len()) {
    let measure = measures[index]
    let role = if index == 0 { "primary" } else { "secondary" }
    if measure.key == .TokensRatio {
      let ratio = TokenRatio(token_table(a, tasks, true), token_table(b, tasks, true))
      let value = evaluate(ratio, all_of(size))?
      let bounds = bootstrap(size, ratio, draws)?
      let estimate = if value == null or bounds == null {
        "undefined"
      } else {
        f"{value.format(precision: 2)} [{bounds.low.format(precision: 2)}, {bounds.high.format(precision: 2)}]"
      }
      rows += [f"| {measure.measure} ({role}) | {estimate} | {measure.margin.format(precision: 2)}x | {margin_reading(bounds, measure.margin, true)} |"]
    } else {
      let difference = difference_of(a, b, tasks, measure.key)?
      let bounds = bootstrap(size, difference, draws)?
      let estimate = f"{pct(evaluate(difference, all_of(size))?)} {interval(bounds)}"
      rows += [f"| {measure.measure} ({role}) | {estimate} | -{pct(measure.margin)} | {margin_reading(bounds, measure.margin, false)} |"]
    }
  }
  let kept = tasks |> where { |task| task not in registration.sensitivity_excluded }
  let primary = registration.primary
  let sensitivity = difference_of(a, b, kept, primary.key)?
  let bounds = bootstrap(kept.len(), sensitivity, draws)?
  rows += [
    f"| {registration.sensitivity_measure} (sensitivity, {kept.len()} tasks) | {pct(evaluate(sensitivity, all_of(kept.len()))?)} {interval(bounds)} "
      + f"| -{pct(primary.margin)} | {margin_reading(bounds, primary.margin, false)} |",
  ]
  Ok(rows)
}

## report.render_luna over the records found for every scheduled cell, in schedule order.
export pure render(plan: Plan, found: List[Found], registration: Registration?, first_executed: Bool) -> Result[Rendered, Error] {
  let preregistered = registration != null
  let wanted = plan.requested
  var lines = match plan.route {
    config.Luna => [
      if preregistered { "# Luna Medium preregistered report" } else { "# Luna Medium static development report" },
      "",
      "Requested OpenAI `gpt-6-luna` at `medium`. Only complete pairs with provider-reported evidence are scored.",
      "",
    ]
    config.MuseEmber => [
      f"# {wanted.model} {wanted.reasoning} exploratory report (route {plan.route})",
      "",
      f"Requested {wanted.provider} `{wanted.model}` at `{wanted.reasoning}` through muse exec. muse reports no reasoning effort, so the "
        + "effort is requested, not attested. Only complete pairs with provider-reported evidence are scored.",
      "",
    ]
  }
  var pair_keys = []
  var pairs: Map[List[Found]] = {}
  var excluded: List[Excluded] = []
  for entry in found {
    let record = entry.record
    let state = if record == null { Missing } else { cell_state(record, entry.item, plan)? }
    if state == Attested {
      let key = f"{entry.item.task}\u{0}{entry.item.sample}"
      if key not in pairs {
        pair_keys += [key]
        pairs[key] = []
      }
      pairs[key] = [@pairs.get(key)?, entry]
    } else {
      excluded += [Excluded(item: entry.item, state:, record:)]
    }
  }
  let cells: List[Cell] = collect {
    for key in pair_keys {
      let pair = pairs.get(key)?
      let conditions = pair |> map { |entry| entry.item.condition } |> unique-by . |> sort()
      if conditions == (plan.conditions |> sort()) {
        for entry in pair {
          let record = entry.record
          yield cell_of(record)? when record != null
        }
      } else {
        excluded += [Excluded(item: entry.item, state: Unmatched, record: entry.record) for entry in pair]
      }
    }
  }
  let planned_pairs = plan.schedule.len() / 2
  lines += [f"{cells.len() / 2} complete pairs of {planned_pairs} planned.", ""]
  for entry in excluded {
    let record = entry.record
    let usage = if record == null { "" } else { f" ({pynum.grouped_int(total(tokens_of(record)?))} known tokens)" }
    lines += [f"- {entry.item.cell}: {state_text(entry.state)}{usage}"]
  }
  let missing = excluded |> any { |entry| entry.state == Missing }
  if missing and registration == null {
    let absent = excluded |> where { |entry| entry.state == Missing } |> len()
    lines += [
      "",
      f"{absent} cells have no trial record yet: luna-trials has not reached them, or is still running or backing off. "
        + "A run is over once its events.jsonl ends with luna-finish or luna-stop; luna-trials --resume runs the rest.",
    ]
  }
  if cells.is_empty() {
    return Ok(Rendered([@lines, "", "No scored language results.", ""].join("\n"), false))
  }
  let conditions = plan.conditions
  let xsh_conditions = conditions |> where { |name| name != TS_CONDITION }
  let xsh = xsh_conditions[0]
  let draws = pyrandom.random_floats(SEED, ROUNDS * tasks_of(cells).len())?
  var complete = cells.len() == plan.schedule.len()
  if registration != null {
    let excluded_pairs = planned_pairs - cells.len() / 2
    lines += ["", "## Preregistered decision", "", @decision_rows(cells, xsh, registration, excluded_pairs, planned_pairs, draws)?, ""]
    if missing {
      lines += ["Cells are still missing: the decision is provisional until every cell has run.", ""]
    }
    complete = !missing and excluded_pairs.float() <= registration.max_excluded_fraction * planned_pairs.float()
  }
  lines += ["", "First-shot correctness is primary. Rates and intervals resample matched tasks.", ""]
  let tracks: List[Track?] = [null, .Shared, .Native]
  let titles = ["All tasks", "Shared capabilities", "Native scripting"]
  for index in range(tracks.len()) {
    let track = tracks[index]
    lines += [
      f"## {titles[index]}",
      "",
      @condition_rows(cells, conditions, track, true, draws)?,
      "",
      @paired_rows(cells, xsh, TS_CONDITION, track, true, draws)?,
      "",
    ]
  }
  if first_executed {
    lines += [
      "## First executed program",
      "",
      "A trial counts when the first program that ran was correct; static rejections before it are repaired for free.",
      "",
    ]
    for index in range(tracks.len()) {
      lines += [f"### {titles[index]}", "", @first_executed_rows(cells, conditions, xsh, TS_CONDITION, tracks[index], draws)?, ""]
    }
  }
  lines += [
    "## Per task",
    "",
    @task_rows(cells, conditions),
    "",
    "## Repairs",
    "",
    @repair_rows(cells, conditions),
    "",
    "## Accounting",
    "",
    @accounting_rows(cells, conditions)?,
    "",
    "Tokens per solve include failed cells in complete pairs. Missing token fields make that estimate unavailable.",
    "",
  ]
  Ok(Rendered(text: lines.join("\n"), complete:))
}
