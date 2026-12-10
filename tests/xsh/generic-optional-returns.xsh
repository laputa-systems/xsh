pure optional_choice(absent, value, marker) {
  let _ = marker
  return null when absent
  value
}

pure optional_other(absent, value, marker) {
  let _ = marker
  return null when absent
  value
}

pure choose_optional_record(present: Bool, narrow: Bool, value) {
  let row = if present { {item: value} } else { null }
  if narrow { row } else { {item: value, extra: 1} }
}

test generic_optional_record_conditional_joins_record_widths {
  let missing = choose_optional_record(false, true, "missing")
  assert missing == null
  let present = choose_optional_record(true, true, "narrow")
  assert present?.item == "narrow"
  let wider = choose_optional_record(false, false, 7)
  assert wider?.item == 7
}

type ObservedRows = {rows: Map[Str, Any], errors: Map[Str, Str]}

pure observed_rows() -> Result[ObservedRows] {
  Ok({rows: {example: 1}, errors: {}})
}

pure maybe_observe(offline: Bool) -> Result[ObservedRows?] {
  let observed: ObservedRows? = if offline { null } else { observed_rows()? }
  Ok(observed)
}

test optional_record_conditional_accepts_checked_dynamic_fields {
  assert maybe_observe(true)? == null
  let observed = maybe_observe(false)?
  assert observed != null
  assert observed.rows.get("example")?.require(Int)? == 1
}

test generic_optional_returns_preserve_payloads_and_absence {
  let number: Int? = optional_choice(false, 7, "marker")
  let word: Str? = optional_choice(false, "kept", 9)
  let absent: Int? = optional_choice(true, 7, "marker")
  assert number == 7
  assert word == "kept"
  assert absent == null
  let error_payload: Result[Int, Str] = Err("kept error")
  let present_error: Result[Int, Str]? = optional_choice(false, error_payload, true)
  let absent_error: Result[Int, Str]? = optional_choice(true, error_payload, false)
  let present_default: Result[Int, Str] = Ok(0)
  let absent_default: Result[Int, Str] = Ok(5)
  let preserved: Result[Int, Str] = present_error ?? present_default
  let fallback: Result[Int, Str] = absent_error ?? absent_default
  assert if let Err(problem) = preserved { problem == "kept error" } else { false }
  assert fallback == absent_default
  let other: Str? = optional_other(false, "other", 3)
  assert other == "other"
}
