##! Installed native record spread preserves boxed width, override order and first hard fault.

# Width-compatible record spreads must keep the complete boxed record.
type SpreadNarrow = {a: Int}
type SpreadWidened = {a: Int, b: Int}
type SpreadChanged = {a: Str, b: Int, z: Str}

pure spread_narrow(row: SpreadNarrow) -> SpreadNarrow { row }
pure spread_widen(row: SpreadNarrow) -> SpreadWidened { {...row, b: 3} }
pure spread_change(row: SpreadNarrow, text: Str) -> SpreadChanged {
  {...row, a: text, z: "new", b: 4}
}

pure case_spread_width_parameter(n: Int, text: Str) -> SpreadWidened {
  let wide = {a: n, z: text, extra: [1, 2]}
  spread_widen(wide)
}

pure case_spread_hidden_override(n: Int, text: Str) -> SpreadChanged {
  let wide = {a: n, z: 9, extra: [1, 2]}
  spread_change(wide, text)
}

pure case_spread_width_join(n: Int, text: Str) -> SpreadWidened {
  let row = if n > 0 {
    let wide = {a: n, left: text}
    spread_narrow(wide)
  } else {
    let wide = {a: n, right: [1, 2]}
    spread_narrow(wide)
  }
  {...row, b: 3}
}

pure spread_fault_base(n: Int) -> SpreadNarrow {
  let wide = {a: 10 / n, hidden: 11}
  wide
}

pure case_spread_fault_order(n: Int, text: Str) -> SpreadNarrow {
  {...spread_fault_base(n), a: 20 / (n - 1), a: 30 / (n - 2), a: 7}
}

let action = args[0]
let n = args[1] as Int
let text = args[2]
if action == "parameter" { let encoded = json.encode(case_spread_width_parameter(n, text))?; print $encoded; exit 0 }
if action == "override" { let encoded = json.encode(case_spread_hidden_override(n, text))?; print $encoded; exit 0 }
if action == "join" { let encoded = json.encode(case_spread_width_join(n, text))?; print $encoded; exit 0 }
if action == "fault" { let encoded = json.encode(case_spread_fault_order(n, text))?; print $encoded; exit 0 }
exit 2
