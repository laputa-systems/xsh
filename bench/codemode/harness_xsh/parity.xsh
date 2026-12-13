##! The parts of harness/trial.py and prompts.py that turn verdicts into what the author sees next:
##! the repair prompt, its section sizes, and whether the trial asks for another program.

use pytext

const MAX_PROGRAMS = 3
const MARKS = ["## Your task", "## Facts for this task", "## How your program runs"]
const PREVIOUS = "Your previous answer:"
const CHECK_SUMMARY = rx"(?m)^(xsht check: [0-9]+ files? in )[0-9.]+s \(thread time by stage: ([^)]*)\)$"
const STAGE_TIME = rx"[0-9]+\.[0-9]+s"

## prompts.prompt_sections.
export type Sections = {context_chars: Int, task_chars: Int, facts_chars: Int, run_chars: Int, feedback_chars: Int}

## One earlier program and the feedback it received.
export type Previous = {code: Str, feedback: Str}

pure max0(value: Int) -> Int {
  if value < 0 { 0 } else { value }
}

## prompts.prompt_sections, in code points as Python counts them.
export pure prompt_sections(prompt: Str) -> Sections {
  let positions = [pytext.find(prompt, mark) for mark in MARKS]
  let length = prompt.count_chars()
  let context_end = if positions[0] >= 0 { positions[0] } else { 0 }
  let task_end = if positions[1] >= 0 { positions[1] } else { positions[2] }
  let facts_end = positions[2]
  let found_end = pytext.find(prompt, PREVIOUS)
  let original_end = if found_end < 0 { length } else { found_end }
  Sections(
    context_chars: context_end,
    task_chars: max0(task_end - context_end),
    facts_chars: if positions[1] >= 0 { max0(facts_end - task_end) } else { 0 },
    run_chars: max0(original_end - facts_end),
    feedback_chars: length - original_end,
  )
}

## prompts.repair_prompt.
export pure repair_prompt(original: Str, previous: List[Previous], arm: Str) -> Str {
  let tag = if arm == "xsh" { "xsh" } else { "ts" }
  var parts = [pytext.rstrip(original), ""]
  for earlier in previous {
    parts += [PREVIOUS, "", f"\x60\x60\x60{tag}", earlier.code, "\x60\x60\x60", "", "It failed:", "", earlier.feedback, ""]
  }
  parts += [if arm == "xsh" {
    "Reply with a corrected program in one \x60\x60\x60xsh code block, and nothing else."
  } else {
    "Reply with a corrected module in one \x60\x60\x60ts code block, and nothing else."
  }]
  parts.join("\n") + "\n"
}

## trial.a_code: a recorded program file without its trailing newlines.
export pure recorded_code(text: Str) -> Str {
  var code = text
  while code.ends_with("\n") {
    code = code[..-1]
  }
  code
}

## Whether run_trial asks for program index + 1 after this status and feedback.
export pure continues(index: Int, status: Str, feedback: Str?) -> Bool {
  index + 1 < MAX_PROGRAMS and status != "infra-error" and status != "correct" and feedback != null
}

## Text with the timings of xsht check's closing summary line blanked; everything else is kept.
export pure without_check_timing(text: Str) -> Str {
  var kept = text
  for found in CHECK_SUMMARY.find(text) {
    kept = kept.replace(found.text, with: STAGE_TIME.replace(found.text, with: "#s"))
  }
  kept
}
