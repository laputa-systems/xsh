use bench.codemode.harness_xsh.config
use bench.codemode.harness_xsh.luna
use bench.codemode.harness_xsh.pyrandom

pure route() -> luna.Route {
  luna.Route(provider: "openai", model: "gpt-6-luna", reasoning: "medium")
}

pure reply() -> Result[Any, Error] {
  let wanted = json.encode(route())?
  json.decode(
    "{\"usage\":{\"input\":100,\"output\":10,\"cache_read\":0,\"cache_write\":0,\"reasoning\":0,\"cost_estimate\":0.5},"
      + "\"wall_seconds\":2.0,\"provider\":\"openai\",\"model\":\"gpt-6-luna\",\"thinking_level\":\"medium\",\"content_kinds\":[\"text\"],"
      + "\"attestation\":{\"source\":\"provider-response\",\"synthetic\":false,\"status\":\"attested\",\"requested\":" + wanted
      + ",\"reported_actual\":" + wanted + "}}",
  )
}

pure attempt(index: Int, status: Str) -> Result[luna.Attempt, Error] {
  let evaluation: Any = json.decode("{\"diagnostic_codes\":[],\"commands\":[],\"variants\":[]}")?
  let sections: Any = json.decode("{}")?
  Ok(luna.Attempt(
    index:, prompt_file: "p", prompt_chars: 1, prompt_sections: sections, reply_file: "r", reply: reply()?, interruptions: [],
    extraction: "tag", code_file: null, evaluation:, status:, detail: "", feedback: null, started: 1.0, finished: 2.0,
  ))
}

pure record(task: Str, condition: Str, statuses: List[Str]) -> Result[luna.TrialRecord, Error] {
  let track: luna.Track = .Native
  let state: luna.RecordState = .Done
  let attempts = [attempt(index, statuses[index])? for index in range(statuses.len())]
  Ok(luna.TrialRecord(
    schema: "codemode-luna-trial/1", cell: f"{task}/{condition}/0", task:, task_digest: f"digest-{task}", track:, condition:,
    arm: if condition == "ts" { "ts" } else { "xsh" }, context_digest: f"pin-{condition}", sample: 0, model: "openai/gpt-6-luna",
    thinking_requested: "medium", state:, attempts:, started: 10.0, finished: 25.0,
  ))
}

pure first_executed_of(statuses: List[Str]) -> Result[Bool, Error] {
  Ok(luna.first_executed(luna.cell_of(record("t1", "xsh-luna", statuses)?)?))
}

pure the_cells() -> Result[List[luna.Cell], Error] {
  Ok([
    luna.cell_of(record("t1", "xsh-luna", ["rejected", "correct"])?)?,
    luna.cell_of(record("t1", "ts", ["correct"])?)?,
    luna.cell_of(record("t2", "xsh-luna", ["rejected", "wrong", "correct"])?)?,
    luna.cell_of(record("t2", "ts", ["correct"])?)?,
  ])
}

test the_first_program_that_ran_decides_and_a_static_rejection_before_it_is_free {
  assert first_executed_of(["rejected", "correct"])?
  assert first_executed_of(["rejected", "rejected", "correct"])?
  assert first_executed_of(["correct"])?
  assert !first_executed_of(["rejected", "wrong", "correct"])?
  assert !first_executed_of(["rejected", "failed", "correct"])?
  assert !first_executed_of(["wrong"])?
  assert !first_executed_of(["rejected", "rejected", "rejected"])?
  # A reply with no program is the author's miss, not the checker's.
  assert !first_executed_of(["no-answer", "correct"])?
  assert !first_executed_of(["rejected", "no-answer", "correct"])?
}

test first_shot_does_not_forgive_a_static_rejection_but_first_executed_does {
  let cell = luna.cell_of(record("t1", "xsh-luna", ["rejected", "correct"])?)?
  assert !cell.first and cell.final and luna.first_executed(cell)
}

test first_executed_rows_report_each_condition_and_the_difference {
  let draws = pyrandom.random_floats(7, 4000 * 2)?
  let rows = luna.first_executed_rows(the_cells()?, ["xsh-luna", "ts"], "xsh-luna", "ts", null, draws)?
  assert rows == [
    "| Condition | Trials | First-executed correct [95% CI] | Trials rejected on every attempt |",
    "|---|---|---|---|",
    "| xsh-luna | 2 | 50.0% [0.0, 100.0] | 0 |",
    "| ts | 2 | 100.0% [100.0, 100.0] | 0 |",
    "",
    "| Comparison | Matched tasks | First-executed difference [95% CI] |",
    "|---|---|---|",
    "| xsh-luna − ts | 2 | -50.0% [-100.0, 0.0] |",
  ]
}

test a_report_with_no_scored_cells_is_the_same_with_the_flag_off_and_on {
  let item = luna.Item(cell: "t1/ts/0", task: "t1", condition: "ts", sample: 0)
  let stored = luna.Plan(
    route: config.Luna, requested: route(), required_evidence: "provider-response", budget: luna.Budget(3),
    contexts: {}, tasks: {t1: "digest-t1"}, schedule: [item], conditions: ["xsh-luna", "ts"],
  )
  let off = luna.render(stored, [luna.Found(item:, record: null)], null, false)?
  let on = luna.render(stored, [luna.Found(item:, record: null)], null, true)?
  assert off.text == on.text and !on.complete
}

test strict_confidence_bounds_decide_difference_and_ratio_margins {
  assert luna.margin_reading(null, 0.10, false) == "undefined"
  assert luna.margin_reading(luna.Bounds(low: -0.05, high: 0.02), 0.10, false) == "comparable"
  assert luna.margin_reading(luna.Bounds(low: -0.30, high: -0.12), 0.10, false) == "worse"
  assert luna.margin_reading(luna.Bounds(low: -0.10, high: 0.0), 0.10, false) == "inconclusive"
  assert luna.margin_reading(luna.Bounds(low: -0.20, high: -0.10), 0.10, false) == "inconclusive"
  assert luna.margin_reading(luna.Bounds(low: 1.1, high: 1.2), 1.25, true) == "comparable"
  assert luna.margin_reading(luna.Bounds(low: 1.1, high: 1.25), 1.25, true) == "not established"
}

test only_exclusions_above_the_limit_invalidate_a_registered_comparison {
  let registration = luna.Registration(
    max_excluded_fraction: 0.1, primary: luna.Measure("First", .First, 0.1),
    secondary: [luna.Measure("Final", .Final, 0.1), luna.Measure("Cost", .TokensRatio, 1.25)],
    sensitivity_measure: "First", sensitivity_excluded: ["t2"],
  )
  let invalid = luna.decision_rows([], "xsh-luna", registration, 8, 72, [])?
  assert "The run is invalid" in invalid[-1]
  let draws = pyrandom.random_floats(7, 4000 * 2)?
  let rows = luna.decision_rows(the_cells()?, "xsh-luna", registration, 1, 10, draws)?
  assert rows[4] == "| First (primary) | -100.0% [-100.0, -100.0] | -10.0% | worse |"
  assert rows[5] == "| Final (secondary) | 0.0% [0.0, 0.0] | -10.0% | comparable |"
  assert rows[6] == "| Cost (secondary) | 2.50 [2.00, 3.00] | 1.25x | not established |"
  assert rows[7] == "| First (sensitivity, 1 tasks) | -100.0% [-100.0, -100.0] | -10.0% | worse |"
}

test paired_interval_keeps_signed_zero_and_excludes_undefined_draws {
  let found = the_cells()?
  var a1 = found[0]
  var b1 = found[1]
  var a2 = found[2]
  var b2 = found[3]
  a1.tokens.input = 0
  a1.tokens.output = 0
  a2.tokens.input = 0
  a2.tokens.output = 0
  b1.tokens.input = -11
  b2.tokens.input = -8
  # The 97.5th-percentile rank is the first positive zero. Omitting the
  # partial final window would leave too few positive zeros to reach it.
  let draws: List[Float] = collect {
    for round in range(4000) {
      let pick = if round < 3900 { 0.0 } else { 0.5 }
      yield pick
      yield pick
    }
  }
  let signed = luna.paired_rows([a1, b1, a2, b2], "xsh-luna", "ts", null, true, draws)?
  assert signed[-1].ends_with("| 0.00 [-0.00, 0.00] |")
  b1.tokens.input = -10
  let missing = luna.paired_rows([a1, b1, a2, b2], "xsh-luna", "ts", null, true, draws)?
  assert missing[-1].ends_with("| 0.00 [0.00, 0.00] |")
  a1.tokens.solve_unknown = true
  let strict = luna.paired_rows([a1, b1, a2, b2], "xsh-luna", "ts", null, true, draws)?
  assert strict[-1].ends_with("| undefined |")
}
