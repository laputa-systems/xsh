##! Geometry from the pinned Forge compiler's optional per-CGU diagnostic lines.

## MIR lowering task or lookup; ahead-lowered tasks may be cheap lookups.
export type Lowered = {name: Str, wall_ns: Int}
## Emitted module: counts and inclusive backend duration from the pinned plugin.
export type Emitted = {name: Str, functions: Int, object_bytes: Int, backend_ns: Int}
## Explicit batch, ahead, or merge witness (duration is inclusive).
export type CguGroup = {units: Int, wall_ns: Int}
## Anonymous, rounded per-module laps; never summed across modules as wall.
export type Laps = {optimize_ns: Int, prepare_ns: Int, codegen_ns: Int, object_ns: Int, free_ns: Int}
## Associate anonymous laps only for one emitted module, one row, matching
## unambiguous lowering/merge geometry, and no unexplained Forge lines.
export type Geometry = {lowered: List[Lowered], emitted: List[Emitted], batches: List[CguGroup],
  ahead: CguGroup?, merge: CguGroup?, laps: List[Laps], sole_lap_module: Str?, unclassified: List[Str], forge_lines: Int}

const duration_re = rx"^([0-9]{1,10})(?:\.([0-9]{1,9}))?(ns|µs|ms|s)$"
const lowered_re = rx"^\[forge\] cgu ([A-Za-z0-9_.$-]{1,256}): MIR->IR (\S+)$"
const emitted_re = rx"^\[forge\] cgu ([A-Za-z0-9_.$-]{1,256}): ([0-9]{1,12}) fns, ([0-9]{1,12}) bytes, backend (\S+)$"
const ahead_re = rx"^\[forge\] lowered ([0-9]{1,6}) CGUs ahead in (\S+)$"
const batch_re = rx"^\[forge\] lowered batch of ([0-9]{1,6}) CGUs in (\S+)$"
const merge_re = rx"^\[forge\] linked ([0-9]{1,6}) CGUs into one module in (\S+)$"
const laps_re = rx"^\[forge\] phases \(ms\): optimize ([0-9]{1,10}\.[0-9]), prepare ([0-9]{1,10}\.[0-9]), codegen ([0-9]{1,10}\.[0-9]), object ([0-9]{1,10}\.[0-9]), free ([0-9]{1,10}\.[0-9])$"

pure magnitude(text: Str) -> Result[Int, Error] {
  guard rx"^[0-9]{1,12}$".matches(text) else { fail "invalid Forge geometry quantity" }
  text as Int
}

## Convert standard Rust Duration Debug values exactly, without float rounding.
export pure duration_ns(text: Str) -> Result[Int, Error] {
  let parts = duration_re.captures(text)
  guard parts.len() == 4 else { fail "invalid Forge duration" }
  let integral = parts[1]
  let fraction = parts[2]
  let unit = parts[3]
  let scale = match unit { "ns" => 1, "µs" => 1000, "ms" => 1000000, "s" => 1000000000, else => { fail "unknown Forge duration unit" } }
  let whole = magnitude(integral)?
  guard whole <= 1000000 else { fail "excessive Forge duration" }
  var divisor = 1
  for _ in fraction { divisor *= 10 }
  let digits = if fraction == "" { 0 } else { magnitude(fraction)? }
  guard scale % divisor == 0 else { fail "sub-nanosecond Forge duration" }
  whole * scale + digits * (scale / divisor)
}

pure bounded(text: Str, compiler_ns: Int) -> Result[Int, Error] {
  let ns = duration_ns(text)?
  guard ns <= compiler_ns else { fail "Forge geometry interval exceeds compiler invocation" }
  ns
}

pure cgu_group(units: Str, elapsed: Str, compiler_ns: Int) -> Result[CguGroup, Error] {
  let n = magnitude(units)?
  guard n > 0 else { fail "empty Forge CGU group" }
  CguGroup(units: n, wall_ns: bounded(elapsed, compiler_ns)?)
}

## Interpret known source formats only. Unknown Forge lines remain in the
## receipt; they never become attributed work or a guessed module identity.
export pure check(raw: Str, compiler_ns: Int) -> Result[Geometry, Error] {
  guard compiler_ns > 0 and compiler_ns <= 900000000000 and raw.ends_with("\n") and raw.byte_len() <= 2097152 else { fail "invalid Forge geometry receipt envelope" }
  var lowered: List[Lowered] = []
  var emitted: List[Emitted] = []
  var batches: List[CguGroup] = []
  var ahead: CguGroup? = null
  var merged: CguGroup? = null
  var laps: List[Laps] = []
  var unclassified = []
  var forge_lines = 0
  for line in raw.lines() {
    continue unless line.starts_with("[forge] ")
    forge_lines += 1
    guard forge_lines <= 8192 and line.byte_len() <= 4096 else { fail "oversized Forge timing diagnostic" }
    guard "whole program from the store" not in line and "reused optimized library IR" not in line else {
      fail "unexpected cached native code in live Forge geometry"
    }
    if let [_, name, elapsed] = lowered_re.captures(line) {
      guard !(lowered |> any .name == name) else { fail "duplicate Forge MIR lowering row" }
      lowered += [Lowered(name, bounded(elapsed, compiler_ns)?)]
    } else if let [_, name, funcs, bytes, elapsed] = emitted_re.captures(line) {
      guard !(emitted |> any .name == name) else { fail "duplicate Forge emitted module row" }
      let size = magnitude(bytes)?
      guard size > 0 else { fail "empty Forge emitted object" }
      emitted += [Emitted(name:, functions: magnitude(funcs)?, object_bytes: size, backend_ns: bounded(elapsed, compiler_ns)?)]
    } else if let [_, units, elapsed] = ahead_re.captures(line) {
      guard ahead is null else { fail "duplicate Forge ahead lowering witness" }
      ahead = cgu_group(units, elapsed, compiler_ns)?
    } else if let [_, units, elapsed] = batch_re.captures(line) {
      batches += [cgu_group(units, elapsed, compiler_ns)?]
    } else if let [_, units, elapsed] = merge_re.captures(line) {
      guard merged is null else { fail "ambiguous Forge merged CGU geometry" }
      merged = cgu_group(units, elapsed, compiler_ns)?
    } else if let [_, optimize, prepare, codegen, object, free] = laps_re.captures(line) {
      # Individual 0.1ms rounded intervals may be just above the observed
      # invocation value; reject only beyond that rounding allowance.
      let ceiling = compiler_ns + 100000
      laps += [Laps(optimize_ns: bounded(optimize + "ms", ceiling)?, prepare_ns: bounded(prepare + "ms", ceiling)?,
        codegen_ns: bounded(codegen + "ms", ceiling)?, object_ns: bounded(object + "ms", ceiling)?, free_ns: bounded(free + "ms", ceiling)?)]
    } else {
      guard !(line.starts_with("[forge] cgu ") and ("MIR->IR" in line or " fns," in line or " bytes, backend" in line)) and
        !(line.starts_with("[forge] lowered ") and "CGUs" in line) and
        !(line.starts_with("[forge] linked ") and "CGUs" in line) and
        !line.starts_with("[forge] phases (ms)") else { fail "malformed known Forge geometry row" }
      unclassified += [line]
    }
  }
  guard !lowered.is_empty() and !emitted.is_empty() and !laps.is_empty() else { fail "missing Forge CGU geometry witness" }
  let names = lowered |> map .name |> sort |> collect
  let single_geometry = if let merge_witness = merged {
    merge_witness.units == names.len() and emitted[0].name == names[0]
  } else { names.len() == 1 and emitted[0].name == names[0] }
  let sole = if emitted.len() == 1 and laps.len() == 1 and single_geometry and unclassified.is_empty() { emitted[0].name } else { null }
  if sole != null {
    let row = laps[0]
    # At most five intervals rounded to 0.1ms. Their sequential total
    # cannot exceed the inclusive emission timer beyond this allowance.
    var remaining = emitted[0].backend_ns + 500000
    for phase in [row.optimize_ns, row.prepare_ns, row.codegen_ns, row.object_ns, row.free_ns] {
      guard phase <= remaining else { fail "exclusive module laps exceed inclusive emission witness" }
      remaining -= phase
    }
  }
  Geometry(lowered:, emitted:, batches:, ahead:, merge: merged, laps:, sole_lap_module: sole, unclassified:, forge_lines:)
}
