use bench.codemode.harness_xsh.boundary
use bench.codemode.harness_xsh.guide_trials
use bench.codemode.harness_xsh.luna

pure attempt(status: Str, code_file: Str) -> luna.Attempt {
  luna.Attempt(
    index: 0, prompt_file: "prompt-0.md", prompt_chars: 0, prompt_sections: null, reply_file: "reply-0.md",
    reply: {usage: {input: 40, output: 9, cache_read: 0, cache_write: 0, reasoning: 0}, wall_seconds: 1.0}, interruptions: [], extraction: "fence", code_file:,
    evaluation: null, status:, detail: "", feedback: null, started: 0.0, finished: 1.0,
  )
}

pure record(attempts: List[luna.Attempt]) -> luna.TrialRecord {
  luna.TrialRecord(
    schema: "codemode-luna-trial/1", cell: "a/xsh-selected/0", task: "a", task_digest: "", track: .Native, condition: "xsh-selected",
    arm: "xsh", context_digest: null, sample: 0, model: "meta/muse-ember-1.1", thinking_requested: "medium", state: .Done, attempts:,
    started: 0.0, finished: 1.0,
  )
}

const TOOLCHAIN = boundary.Toolchain(xsh: p"/unused/xsh", xsht: p"/unused/xsht")

pure ended(exit: Int?, stderr: Str) -> boundary.Execution {
  boundary.Execution(command: ["xsht"], exit:, stdout: "", stderr:, seconds: 0.1, timed_out: exit == null)
}

proc accepts(program: Path, toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let _ = toolchain
  assert fp"{program}/main.xsh".exists()?
  Ok(ended(0, ""))
}

proc lacks_profile(program: Path, toolchain: boundary.Toolchain) [fs, process, time, error] -> Result[boundary.Execution, Error] {
  let _ = [program, toolchain.xsht]
  Ok(ended(2, "xsht: unknown lint rule 'exact'\n"))
}

test a_toolchain_without_the_exact_profile_is_refused {
  guide_trials.require_repair(accepts, TOOLCHAIN)
  let refused = guide_trials.require_repair(lacks_profile, TOOLCHAIN)
  match refused {
    Ok(_) => fail "a toolchain without the exact profile was accepted"
    Err(e) => assert "unknown lint rule 'exact'" in e.message
  }
}

test a_run_directory_keeps_to_the_inputs_it_started_with {
  tempdir root {
    let out = fp"{root}/run"
    guide_trials.pin_inputs(out, "first\n")
    guide_trials.pin_inputs(out, "first\n")
    let other = guide_trials.pin_inputs(out, "second\n")
    assert other is Err(_)
    assert fp"{out}/inputs.json".read_text()? == "first\n"
    fp"{out}/inputs.json".remove()
    fp"{out}/lessons".mkdir()
    let lost = guide_trials.pin_inputs(out, "first\n")
    assert lost is Err(_)
    assert !fp"{out}/inputs.json".exists()?
  }?
}

test each_guide_goes_first_on_half_of_the_tasks_and_samples {
  let guides = [guide_trials.Guide(name: "a", sha256: ""), guide_trials.Guide(name: "b", sha256: "")]
  let first = [guide_trials.guide_order(guides, task, sample)[0].name for sample in range(2) for task in range(2)]
  assert first == ["a", "b", "b", "a"]
}

test a_score_separates_first_programs_from_repaired_and_later_ones {
  let records = [
    record([attempt("correct", "code-0.xsh")]),
    record([attempt("correct", "code-0.repaired.xsh")]),
    record([attempt("rejected", "code-0.xsh"), attempt("correct", "code-1.xsh")]),
    record([attempt("wrong", "code-0.repaired.xsh")]),
  ]
  let found = guide_trials.score("lessons", records)?
  assert guide_trials.score_line(found) == "lessons: 2/4 correct first, 3/4 within 3, 5 programs, 2 repaired, 245 tokens"
}
