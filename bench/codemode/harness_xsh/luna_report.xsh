#!/usr/bin/env -S xsh --
##! luna-report in XSH: prints the report of a Luna run directory.
##! Usage: xsh bench/codemode/harness-xsh/luna_report.xsh -- --out RUN [--first-executed]
##! --first-executed adds a section that scores the first program that actually ran, so a static rejection (a checker
##! failure that never ran) before it is repaired for free; without the flag the output is unchanged.
##! Exits 2 when the plan cannot be read or the run is not complete enough to decide.

use config
use luna

const PLAN_SCHEMA = "codemode-luna-plan/1"

type Options = {out: Str?, first_executed: Bool}

type PlanFile = {
  schema: Str,
  requested: luna.Route,
  required_evidence: Str,
  budget: luna.Budget,
  contexts: Map[luna.ContextPin],
  tasks: Map[Str],
  schedule: List[luna.Item],
}

type Design = {max_excluded_fraction: Any}

type Sensitivity = {measure: Str, exclude_tasks: List[Str]}

type Analysis = {primary: Map[Any], secondary: List[Map[Any]], sensitivity: Sensitivity}

type RegistrationFile = {design: Design, analysis: Analysis}

type Stored = {plan: luna.Plan, preregistration: Str?}

proc read_plan(out: Path) -> Result[Stored, Error] {
  let text = fp"{out}/luna-plan.json".read_text()?
  let raw = json.decode(text)?
  let stored = raw.require(PlanFile)?
  guard stored.schema == PLAN_SCHEMA else {
    fail f"{out}/luna-plan.json is not a {PLAN_SCHEMA} plan"
  }
  let conditions = json.declared_keys(text, path: ["contexts"])?
  guard conditions.len() == 2 and "ts" in conditions else {
    fail "a Luna plan compares one XSH condition with ts"
  }
  let named = json.get(raw, ["route"], null)
  let route: config.AuthorRoute = if named == null { .Luna } else { named.require(Str)?.require()? }
  let digest = json.get(raw, ["preregistration"], null)
  let preregistration: Str? = if digest == null { null } else { digest.require(Str)? }
  Ok(Stored(
    plan: luna.Plan(
      route:,
      requested: stored.requested,
      required_evidence: stored.required_evidence,
      budget: stored.budget,
      contexts: stored.contexts,
      tasks: stored.tasks,
      schedule: stored.schedule,
      conditions:,
    ),
    preregistration:,
  ))
}

proc measure_of(entry: Map[Any]) -> Result[luna.Measure, Error] {
  Ok(luna.Measure(
    entry.get("measure")?.require()?,
    entry.get("key")?.require()?,
    luna.number(entry.get("margin")?)?,
  ))
}

proc read_registration(digest: Str) -> Result[luna.Registration, Error] {
  let bench = process.script_path()?.resolve()?.parent().parent()
  let candidates = [
    entry.path
    for entry in fs.children(bench)?
    if entry.kind == "file" and entry.name.starts_with("preregistration") and entry.name.ends_with(".json")
  ]
  let matching = [candidate for candidate in candidates if hash.sha256(candidate)?.hex() == digest]
  guard matching.len() == 1 else {
    fail f"no preregistration under {bench} has the plan's digest {digest}"
  }
  let registered = json.read(matching[0])?.require(RegistrationFile)?
  let analysis = registered.analysis
  Ok(luna.Registration(
    max_excluded_fraction: luna.number(registered.design.max_excluded_fraction)?,
    primary: measure_of(analysis.primary)?,
    secondary: [measure_of(entry)? for entry in analysis.secondary if "margin" in entry],
    sensitivity_measure: analysis.sensitivity.measure,
    sensitivity_excluded: analysis.sensitivity.exclude_tasks,
  ))
}

proc read_records(out: Path, schedule: List[luna.Item]) -> Result[List[luna.Found], Error] {
  let found: List[luna.Found] = collect {
    for item in schedule {
      let trial = fp"{out}/trials/{item.task}/{item.condition}-{item.sample}/trial.json"
      let record: luna.TrialRecord? = if trial.exists() and trial.resolve()?.is_file() {
        json.read(trial)?.require_exact(luna.TrialRecord)?
      } else {
        null
      }
      yield luna.Found(item:, record:)
    }
  }
  Ok(found)
}

proc main(...argv: List[Str]) [fs, io, process, error] {
  let options: Options = cli.parse(argv, {out: {form: "--out RUN"}, first_executed: {form: "--first-executed", default: false}})?
  let directory = options.out
  if directory == null {
    eprint "usage: luna_report.xsh -- --out RUN"
    exit 2
  }
  let out = fp"{directory}"
  let stored = read_plan(out) ?? { |error|
    eprint f"Luna report blocked: {error.message}"
    exit 2
  }
  let digest = stored.preregistration
  let registration: luna.Registration? = if digest == null { null } else { read_registration(digest)? }
  let rendered = luna.render(stored.plan, read_records(out, stored.plan.schedule)?, registration, options.first_executed)?
  io.write_stdout(rendered.text)
  exit 2 unless rendered.complete
}
