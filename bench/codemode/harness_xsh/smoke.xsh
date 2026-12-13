##! harness/smoke.py: the non-billable Luna smoke. A replay author returns fixed programs and claims the
##! registered route with fixture evidence, so every record is synthetic; everything after the author is the
##! real path.

use luna
use prompts
use pyjson
use tasks
use trial

const NOT_A_PROGRAM = "this reply is not a program"

## One smoke control: the replies the author gives and the statuses they must end in.
export type Case = {
  name: Str,
  task: tasks.Task,
  condition: prompts.ConditionName,
  sample: Int,
  replies: List[Str],
  expected: List[Str],
  control: Str,
}

## One smoke row as smoke.run_case reports it.
export type Row = {
  case: Str,
  task: Str,
  condition: Str,
  sample: Int,
  control: Str,
  expected: List[Str],
  observed: List[Str],
  state: Str,
  judge_feedback_leaked: List[Int],
  passed: Bool,
  detail: Str,
}

## smoke.cases: per task and Luna condition, the reference, a repaired non-program, and each wrong program.
export proc cases(selected: List[tasks.Task], xsh: prompts.ConditionName) [fs, error] -> Result[List[Case], Error] {
  let found: List[Case] = collect {
    for task in selected {
      for condition in prompts.luna_conditions(xsh) {
        let reference = tasks.reference(task, condition.arm)?
        yield Case(
          name: "known-good",
          task:,
          condition: condition.name,
          sample: 0,
          replies: [reference],
          expected: ["correct"],
          control: "the reference is correct",
        )
        yield Case(
          name: "public-repair",
          task:,
          condition: condition.name,
          sample: 1,
          replies: [NOT_A_PROGRAM, reference],
          expected: ["rejected", "correct"],
          control: "checker feedback allows a repair",
        )
        let wrong = [program for program in tasks.wrong_programs(task)? if program.arm == condition.arm]
        for offset in range(wrong.len()) {
          let program = wrong[offset]
          yield Case(
            name: f"wrong:{program.name}",
            task:,
            condition: condition.name,
            sample: 2 + offset,
            replies: [program.code, program.code, program.code],
            expected: ["wrong"],
            control: "a completed wrong program ends the trial without judge feedback",
          )
        }
      }
    }
  }
  Ok(found)
}

## The row a finished smoke trial gives.
export pure row(found: Case, record: luna.TrialRecord) -> Row {
  let observed = record.attempts |> map .status
  let leaked = [attempt.index for attempt in record.attempts if attempt.status == "wrong" and attempt.feedback != null]
  Row(
    case: found.name, task: found.task.id, condition: f"{found.condition}", sample: found.sample, control: found.control,
    expected: found.expected, observed:, state: f"{record.state}", judge_feedback_leaked: leaked,
    passed: observed == found.expected and leaked.is_empty() and record.state == .Done,
    detail: if record.attempts.is_empty() { "" } else { record.attempts[-1].detail },
  )
}

pure strings(values: List[Str]) -> Result[Str, Error] {
  Ok(pyjson.array([json.encode(value)? for value in values]))
}

pure row_json(found: Row) -> Result[Str, Error] {
  pyjson.object([
    pyjson.Member(key: "case", value: json.encode(found.case)?),
    pyjson.Member(key: "task", value: json.encode(found.task)?),
    pyjson.Member(key: "condition", value: json.encode(found.condition)?),
    pyjson.Member(key: "sample", value: f"{found.sample}"),
    pyjson.Member(key: "control", value: json.encode(found.control)?),
    pyjson.Member(key: "expected", value: strings(found.expected)?),
    pyjson.Member(key: "observed", value: strings(found.observed)?),
    pyjson.Member(key: "state", value: json.encode(found.state)?),
    pyjson.Member(key: "judge_feedback_leaked", value: pyjson.array([f"{index}" for index in found.judge_feedback_leaked])),
    pyjson.Member(key: "passed", value: json.encode(found.passed)?),
    pyjson.Member(key: "detail", value: json.encode(found.detail)?),
  ])
}

## smoke.json as smoke.write writes it.
export pure rows_json(rows: List[Row]) -> Result[Str, Error] {
  Ok(pyjson.indented(pyjson.array([row_json(found)? for found in rows]))? + "\n")
}
