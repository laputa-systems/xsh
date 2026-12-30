use forge_geometry_receipt as geometry

const lower_row = "[forge] cgu native_program.abc-cgu.0: MIR->IR 0.3ms\n"
const emit_row = "[forge] cgu native_program.abc-cgu.0: 800 fns, 200000 bytes, backend 9.0ms\n"
const lap_row = "[forge] phases (ms): optimize 4.0, prepare 0.5, codegen 1.8, object 1.0, free 0.1\n"
const ahead_row = "[forge] lowered 2 CGUs ahead in 2ms\n"
const merge_row = "[forge] linked 2 CGUs into one module in 0.4ms\n"
const batch_row = "[forge] lowered batch of 2 CGUs in 1µs\n"
const unknown_row = "[forge] 30 folded aliases found in 2µs\n"
const diagnostic_row = "{\"message\":\"[forge] cgu not a record\"}\n"

assert geometry.duration_ns("1.234s")? == 1234000000
assert geometry.duration_ns("45µs")? == 45000
assert geometry.duration_ns("0ns")? == 0
assert geometry.duration_ns("1.234567ms")? == 1234567
for text in ["0.1ns", "2.0001µs", "-1ms", "2msx", "NaNs", "9999999999s"] {
  assert geometry.duration_ns(text) is Err(_)
}
let raw = diagnostic_row + ahead_row + lower_row + lower_row.replace("cgu.0", with: "cgu.1") + batch_row + merge_row + lap_row + emit_row
let one = geometry.check(raw, 20000000)?
assert one.forge_lines == 7 and one.lowered.len() == 2 and one.emitted.len() == 1 and one.laps.len() == 1
assert one.lowered[0].wall_ns == 300000 and one.emitted[0].functions == 800 and one.emitted[0].object_bytes == 200000
assert one.sole_lap_module == one.emitted[0].name and one.unclassified.is_empty()
assert one.ahead?.units == 2 and one.merge?.units == 2 and one.batches[0].wall_ns == 1000
let unexplained = geometry.check(raw + unknown_row, 20000000)?
assert unexplained.sole_lap_module is null and unexplained.unclassified == [unknown_row.trim()]
let mismatch = geometry.check(raw.replace("linked 2 CGUs", with: "linked 3 CGUs"), 20000000)?
assert mismatch.sole_lap_module is null
let two = geometry.check(raw + emit_row.replace("cgu.0", with: "cgu.1") + lap_row, 20000000)?
assert two.sole_lap_module is null and two.emitted.len() == 2 and two.laps.len() == 2
let unjoined = geometry.check(raw + lap_row, 20000000)?
assert unjoined.sole_lap_module is null
let no_merge = geometry.check(lower_row + emit_row + lap_row, 20000000)?
assert no_merge.merge is null and no_merge.ahead is null and no_merge.sole_lap_module == no_merge.emitted[0].name
for bad in ["", lower_row, emit_row, lap_row, raw.trim(), raw + lower_row, raw + emit_row, raw + merge_row, raw + ahead_row,
  raw.replace("0.3ms", with: "bad"), raw.replace("800 fns", with: "-1 fns"), raw.replace("200000 bytes", with: "0 bytes"),
  raw.replace("9.0ms", with: "99ms"), raw.replace("optimize 4.0", with: "optimize 18.0"),
  raw.replace("prepare 0.5", with: "prepare 0.55"), raw.replace("linked 2 CGUs", with: "linked 0 CGUs"),
  raw + "[forge] cgu native_program: whole program from the store, 100 bytes\n",
  raw + "[forge] native_program: reused optimized library IR (local record)\n"] {
  assert geometry.check(bad, 20000000) is Err(_)
}
assert geometry.check(raw, 0) is Err(_)
assert geometry.check(raw, 900000000001) is Err(_)
print "Forge geometry: six geometry positives, twenty negatives, and ten exact duration controls"
