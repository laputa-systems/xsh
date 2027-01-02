##! Interpret the pinned Forge native_program phase log without changing its compiler recipe.

## Two nonoverlapping wall intervals, optional aggregated work, and unattributed rustc wall.
export type Timing = {
  invocation: Str, backend_start_us: Int, backend_end_us: Int, link_start_us: Int, link_end_us: Int,
  backend_wall_ns: Int, link_wall_ns: Int, rustc_link_wall_ns: Int, remaining_wall_ns: Int,
  opt_work_us: Int?, codegen_work_us: Int?,
}
type Interval = {start: Int, end: Int}

pure positive(raw: Str) -> Result[Int, Error] {
  guard rx"^[0-9]{1,18}$".matches(raw) else { fail "invalid Forge timing integer" }
  let n = raw as Int
  guard n > 0 else { fail "nonpositive Forge timing integer" }
  n
}

## The log is wall-epoch microseconds. An external monotonic interval controls
## clock drift; opt/codegen work is not added to wall intervals.
export pure check(raw: Str, id: Str, outer_start_ms: Int, outer_end_ms: Int, outer_wall_ns: Int, rustc_link_ns: Int) -> Result[Timing, Error] {
  guard id != "" and raw.ends_with("\n") and outer_start_ms > 0 and outer_start_ms <= outer_end_ms and
    outer_end_ms < 9000000000000 and outer_wall_ns > 0 and rustc_link_ns > 0 and rustc_link_ns <= outer_wall_ns else {
    fail "invalid Forge timing observation envelope"
  }
  let epoch_ms = outer_end_ms - outer_start_ms
  guard epoch_ms <= outer_wall_ns / 1000000 + 10 and outer_wall_ns / 1000000 <= epoch_ms + 10 else {
    fail "Forge timing epoch and monotonic clocks disagree"
  }
  var backend: Interval? = null
  var link: Interval? = null
  var opt = null
  var codegen = null
  for line in raw.lines() {
    let f = line.split("\t")
    guard f.len() == 6 and f[1] == "native_program" and f[5] == id else { fail "unexpected Forge timing row or identity" }
    let a = positive(f[3])?
    let b = positive(f[4])?
    guard link is null else { fail "Forge timing row after link" }
    if f[0] == "phase" {
      guard a < b and a >= outer_start_ms * 1000 and b < (outer_end_ms + 1) * 1000 else {
        fail "Forge timing interval outside observed process"
      }
      if f[2] == "backend" {
        guard backend is null else { fail "duplicate Forge backend phase" }
        backend = Interval(start: a, end: b)
      } else if f[2] == "link" {
        guard let previous = backend else { fail "Forge link precedes backend" }
        guard previous.end <= a else { fail "overlapping Forge backend and link" }
        link = Interval(start: a, end: b)
      } else { fail "unknown Forge wall phase" }
    } else if f[0] == "work" {
      guard let previous = backend else { fail "Forge work precedes backend" }
      guard b == previous.end else { fail "Forge work is not bound to backend end" }
      if f[2] == "opt" {
        guard opt is null else { fail "duplicate Forge opt work" }
        opt = a
      } else if f[2] == "codegen" {
        guard codegen is null else { fail "duplicate Forge codegen work" }
        codegen = a
      } else { fail "unknown Forge work phase" }
    } else { fail "unknown Forge timing row" }
  }
  guard let backend_range = backend else { fail "missing Forge backend phase" }
  guard let link_range = link else { fail "missing Forge link phase" }
  let backend_us = backend_range.end - backend_range.start
  let link_us = link_range.end - link_range.start
  guard backend_us <= rustc_link_ns / 1000 and link_us <= rustc_link_ns / 1000 - backend_us else {
    fail "Forge wall phases exceed measured compiler invocation"
  }
  let backend_ns = backend_us * 1000
  let link_ns = link_us * 1000
  Timing(invocation: id, backend_start_us: backend_range.start, backend_end_us: backend_range.end,
    link_start_us: link_range.start, link_end_us: link_range.end, backend_wall_ns: backend_ns, link_wall_ns: link_ns,
    rustc_link_wall_ns: rustc_link_ns, remaining_wall_ns: rustc_link_ns - backend_ns - link_ns,
    opt_work_us: opt, codegen_work_us: codegen)
}
