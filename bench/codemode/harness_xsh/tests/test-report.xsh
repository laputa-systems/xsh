use bench.codemode.harness_xsh.luna
use bench.codemode.harness_xsh.pynum
use bench.codemode.harness_xsh.report

const XSH_CODE = "run docker ps\nrun git status\n"
const XSH_SHORT_CODE = "run docker ps\n"
const TS_CODE = "spawn(\"git\", [])\n"

type Entry = {task: Str, condition: Str, arm: Str, state: luna.RecordState, attempts: List[luna.Attempt], code: Str}

pure reply_json(error: Str?) -> Result[Any, Error] {
  let shown = if let reason = error { json.encode(reason)? } else { "null" }
  let down = if error == null { "false" } else { "true" }
  json.decode(
    "{\"text\":\"\",\"usage\":{\"input\":100,\"output\":10,\"cache_read\":0,\"cache_write\":0,\"reasoning\":0,\"total\":110,"
      + "\"cost_estimate\":0.5,\"cost_from_provider\":false},\"stop_reason\":\"stop\",\"error\":" + shown + ",\"provider_interruption\":" + down
      + ",\"model\":\"m\",\"provider\":\"p\",\"thinking_level\":\"medium\",\"duration_ms\":null,\"wall_seconds\":2.0,\"exit\":0,"
      + "\"content_kinds\":[\"text\"],\"events\":1}",
  )
}

pure attempt(index: Int, status: Str, codes: List[Str], feedback: Str?, code_file: Str?, error: Str?) -> Result[luna.Attempt, Error] {
  let evaluation: Any = json.decode("{\"diagnostic_codes\":" + json.encode(codes)? + ",\"commands\":[\"git\"],\"check_seconds\":1.0,\"variants\":[]}")?
  let sections: Any = json.decode("{}")?
  Ok(luna.Attempt(
    index:, prompt_file: f"prompt-{index}.md", prompt_chars: 10, prompt_sections: sections, reply_file: f"reply-{index}.md",
    reply: reply_json(error)?, interruptions: [], extraction: "tag", code_file:, evaluation:, status:, detail: "", feedback:,
    started: 1.0, finished: 2.0,
  ))
}

proc put_trial(directory: Path, entry: Entry) [fs, error] {
  directory.mkdir()
  let track: luna.Track = .Native
  let record = luna.TrialRecord(
    schema: "codemode-trial/1", cell: f"{entry.task}/{entry.condition}/0", task: entry.task, task_digest: "d", track:,
    condition: entry.condition, arm: entry.arm, context_digest: null, sample: 0, model: "m", thinking_requested: "medium",
    state: entry.state, attempts: entry.attempts, started: 10.0, finished: 25.0,
  )
  fp"{directory}/trial.json".write(json.encode(record)?)
  for each in entry.attempts {
    if let file = each.code_file {
      fp"{directory}/{file}".write(entry.code)
    }
  }
}

proc put_manifest(root: Path, tasks: List[Str], schedule: List[List[Str]]) [fs, error] {
  let planned = [
    "{\"order\":" + f"{index}" + ",\"cell\":\"" + schedule[index][0] + "/" + schedule[index][1] + "/0\",\"task\":\"" + schedule[index][0]
      + "\",\"condition\":\"" + schedule[index][1] + "\",\"sample\":0}"
    for index in range(schedule.len())
  ]
  let digests = ["\"" + name + "\":\"d\"" for name in tasks]
  let zeros = ["0" for _ in range(64)].join("")
  let pin = "{\"file\":\"x.md\",\"sha256\":\"" + zeros + "\",\"bytes\":1}"
  fp"{root}/manifest.json".write(
    "{\"schema\":\"codemode-manifest/1\",\"phase\":\"dev\",\"split\":\"dev\",\"created\":\"2026-01-02T03:04:05Z\",\"model\":\"m\","
      + "\"thinking_requested\":\"medium\",\"pi_version\":\"0.1\",\"contexts\":{\"xsh-baseline\":" + pin + ",\"xsh-selected\":" + pin
      + ",\"ts\":null},\"tasks\":{" + digests.join(",") + "},\"samples\":1,\"seed\":1,\"jobs\":1,\"schedule\":[" + planned.join(",") + "]}",
  )
}

proc single_run(root: Path) [fs, error] {
  let infra: luna.RecordState = .InfraError
  let lost = Entry(
    task: "t-one", condition: "xsh-baseline", arm: "xsh", state: infra, code: XSH_CODE,
    attempts: [
      attempt(0, "rejected", ["check.type-mismatch", "check.unknown-method"], "bad", "code-0.xsh", null)?,
      attempt(1, "provider-error", [], null, null, "down")?,
    ],
  )
  put_trial(fp"{root}/trials/t-one/xsh-baseline-0", lost)
  put_trial(fp"{root}/discarded/t-one/xsh-baseline-0-infra-9", lost)
  put_manifest(root, ["t-one"], [["t-one", "xsh-baseline"], ["t-one", "xsh-selected"]])
}

proc second_run(root: Path) [fs, error] {
  let done: luna.RecordState = .Done
  let running: luna.RecordState = .Running
  let infra: luna.RecordState = .InfraError
  let repaired = Entry(
    task: "t-one", condition: "xsh-baseline", arm: "xsh", state: done, code: XSH_SHORT_CODE,
    attempts: [
      attempt(0, "rejected", ["check.type-mismatch", "check.unknown-method"], "bad", "code-0.xsh", null)?,
      attempt(1, "rejected", ["check.type-mismatch"], "bad", "code-1.xsh", null)?,
      attempt(2, "correct", [], null, "code-2.xsh", null)?,
    ],
  )
  let selected = Entry(task: "t-one", condition: "xsh-selected", arm: "xsh", state: done, code: XSH_SHORT_CODE, attempts: [attempt(0, "correct", [], null, "code-0.xsh", null)?])
  let down = Entry(task: "t-one", condition: "ts", arm: "ts", state: infra, code: TS_CODE, attempts: [attempt(0, "provider-error", [], null, null, "down")?])
  let unfinished = Entry(task: "t-two", condition: "xsh-baseline", arm: "xsh", state: running, code: XSH_SHORT_CODE, attempts: [attempt(0, "wrong", [], null, "code-0.xsh", null)?])
  let broken = Entry(task: "t-two", condition: "ts", arm: "ts", state: done, code: TS_CODE, attempts: [attempt(0, "failed", [], "oops", "code-0.mts", null)?])
  put_trial(fp"{root}/trials/t-one/xsh-baseline-0", repaired)
  put_trial(fp"{root}/trials/t-one/xsh-selected-0", selected)
  put_trial(fp"{root}/trials/t-one/ts-0", down)
  put_trial(fp"{root}/trials/t-two/xsh-baseline-0", unfinished)
  put_trial(fp"{root}/trials/t-two/ts-0", broken)
  put_trial(fp"{root}/discarded/t-one/xsh-selected-0-infra-9", selected)
  put_manifest(root, ["t-one", "t-two"], [
    ["t-one", "xsh-baseline"], ["t-one", "xsh-selected"], ["t-one", "ts"], ["t-two", "xsh-baseline"], ["t-two", "xsh-selected"], ["t-two", "ts"],
  ])
  fp"{root}/sessions/t-one/xsh-selected-0".mkdir()
  fp"{root}/sessions/t-one/xsh-baseline-0".mkdir()
  fp"{root}/sessions/t-one/xsh-selected-0/session.json".write(session_json("xsh-selected", "correct", 2, 1))
  fp"{root}/sessions/t-one/xsh-baseline-0/session.json".write(session_json("xsh-baseline", "wrong", 3, 2))
}

pure session_json(condition: Str, verdict: Str, api: Int, edit: Int) -> Str {
  "{\"cell\":\"t-one/" + condition + "/0\",\"condition\":\"" + condition + "\",\"verdict\":\"" + verdict + "\",\"turns\":[{},{},{}],"
    + "\"stopped_by\":\"model\",\"tools\":{\"api\":" + f"{api}" + ",\"edit\":" + f"{edit}" + ",\"check\":1,\"run\":2,\"refused\":0,\"infra\":0},"
    + "\"doc_bytes\":1234567,\"usage\":{\"input\":100000,\"output\":2000},\"model_seconds\":12.4,\"tool_seconds\":3.5,"
    + "\"session_effects\":{\"tree\":{\"created\":[\"a\"],\"deleted\":[],\"modified\":[\"b\",\"c\"]},\"service_calls\":4}}"
}

test a_run_with_a_lost_cell_reports_it_with_its_diagnostics_and_the_taxonomy { |ctx|
  let rendered = tempdir scratch {
    let root = fp"{scratch}/RUN"
    single_run(root)
    let taxonomy = fp"{scratch}/taxonomy.json"
    taxonomy.write(
      "{\"attempts\":[{\"condition\":\"xsh-baseline\",\"category\":\"syntax/binding\"},"
        + "{\"condition\":\"xsh-baseline\",\"category\":\"harness/provider\"},{\"condition\":\"xsh-baseline\",\"category\":\"unlisted\"}]}",
    )
    report.render([root], [taxonomy], fp"{ctx.file.parent()}/../../thresholds.json")?
  }
  assert rendered? == fp"{ctx.file.parent()}/report-single.expected".read_text()?
}

test sessions_alone_make_a_report_and_an_empty_run_reports_nothing { |ctx|
  let rendered = tempdir scratch {
    let root = fp"{scratch}/RUN"
    root.mkdir()
    assert report.render([root], [], null)? == "# Code mode report\n\nNo trial or session records.\n"
    fp"{root}/sessions/t-one/xsh-selected-0".mkdir()
    fp"{root}/sessions/t-one/xsh-baseline-0".mkdir()
    fp"{root}/sessions/t-one/xsh-selected-0/session.json".write(session_json("xsh-selected", "correct", 2, 1))
    fp"{root}/sessions/t-one/xsh-baseline-0/session.json".write(session_json("xsh-baseline", "wrong", 3, 2))
    report.render([root], [], null)?
  }
  assert rendered? == fp"{ctx.file.parent()}/report-sessions.expected".read_text()?
}

test a_taxonomy_draft_suggests_categories_from_the_first_diagnostic_code { |ctx|
  let drafted = tempdir scratch {
    let root = fp"{scratch}/RUN"
    second_run(root)
    report.taxonomy_draft(root)?
  }
  assert drafted? == fp"{ctx.file.parent()}/taxonomy-draft.expected".read_text()?
}

test percentile_ranks_count_every_tie_and_drop_only_undefined_samples {
  let rate: luna.Statistic = .Rate(luna.RateTable([0, 1], 0))
  # Of 4,000 two-task samples, 100 score zero, 3,801 score one half, 99 score one.
  # Both zero-based ranks (100 and 3900) sit just inside the tie.
  let draws: List[Float] = collect {
    for round in range(4000) {
      yield if round >= 3901 { 0.5 } else { 0.0 }
      yield if round < 100 { 0.0 } else { 0.5 }
    }
  }
  assert luna.bootstrap(2, rate, draws)? == luna.Bounds(low: 0.5, high: 0.5)
  let tokens: luna.Statistic = .PerSolved(luna.TokenTable(tokens: [7, 9], solved: [1, 1], unknown: [true, false]))
  assert luna.bootstrap(2, tokens, draws)? == luna.Bounds(low: 9.0, high: 9.0)
  let none: luna.Statistic = .PerSolved(luna.TokenTable(tokens: [7, 9], solved: [0, 0], unknown: [false, false]))
  assert luna.bootstrap(2, none, draws)? == null
}

test a_multi_condition_report_matches_the_reference_on_every_byte { |ctx|
  let rendered = tempdir scratch {
    let root = fp"{scratch}/RUN"
    second_run(root)
    report.render([root], [], null)?
  }
  assert rendered? == fp"{ctx.file.parent()}/report-two.expected".read_text()?
}

test percentile_ranks_preserve_the_sign_of_each_zero_tie {
  let candidate = luna.TokenTable(tokens: [0, 0], solved: [1, 1], unknown: [false, false])
  let baseline = luna.TokenTable(tokens: [-1, 1], solved: [1, 1], unknown: [false, false])
  let stat: luna.Statistic = .TokenRatio(candidate, baseline)
  let draws: List[Float] = collect {
    for round in range(4000) {
      let pick = if round < 2000 { 0.0 } else { 0.5 }
      yield pick
      yield pick
    }
  }
  let bounds = luna.bootstrap(2, stat, draws)?
  guard let found = bounds else { fail "missing percentile bounds" }
  assert pynum.fixed(found.low, 2) == "-0.00"
  assert pynum.fixed(found.high, 2) == "0.00"
}
