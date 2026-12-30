##! Optional wall-clock attribution for the live prebuilt native-kit route.

## Nonoverlapping observed phases inside the live compiler invocation.
export type BuildPhases = {
  initial_verify_ns: Int,
  package_ns: Int,
  package_validation_ns: Int,
  rustc_link_ns: Int,
  final_validation_ns: Int,
  final_verify_ns: Int,
}

## Complete builder observation, including final artifact publication.
export type Timing = {
  total_wall_ns: Int,
  phases: BuildPhases,
  publish_ns: Int,
  residual_ns: Int,
}

## Disabled observation does not read a clock.
export proc stamp(enabled: Bool) -> Result[Int, Error] {
  if enabled { time.monotonic()? } else { 0 }
}

## One monotonic wall-clock interval, or zero for disabled observation.
export proc elapsed(enabled: Bool, started: Int) -> Result[Int, Error] {
  return 0 unless enabled
  let finished = time.monotonic()?
  guard finished >= started else { fail "nonmonotonic native kit observation" }
  finished - started
}

## Compute a checked residual without overflowing an untrusted phase sum.
export pure account(total: Int, phases: BuildPhases, publish: Int) -> Result[Timing, Error] {
  guard total >= 0 else { fail "negative native kit total wall time" }
  var remaining = total
  for phase in [phases.initial_verify_ns, phases.package_ns, phases.package_validation_ns, phases.rustc_link_ns,
      phases.final_validation_ns, phases.final_verify_ns, publish] {
    guard phase >= 0 and phase <= remaining else { fail "native kit wall phases exceed total or are negative" }
    remaining -= phase
  }
  Timing(total_wall_ns: total, phases:, publish_ns: publish, residual_ns: remaining)
}
