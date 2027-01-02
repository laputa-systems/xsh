use forge_phase_receipt as phase

const backend_row = "phase\tnative_program\tbackend\t1010000\t1030000\tbuild-id\n"
const opt_row = "work\tnative_program\topt\t70000\t1030000\tbuild-id\n"
const codegen_row = "work\tnative_program\tcodegen\t120000\t1030000\tbuild-id\n"
const link_row = "phase\tnative_program\tlink\t1035000\t1045000\tbuild-id\n"
let raw = backend_row + opt_row + codegen_row + link_row
let observed = phase.check(raw, "build-id", 1000, 1050, 50000000, 45000000)?
assert observed.backend_wall_ns == 20000000 and observed.link_wall_ns == 10000000
assert observed.remaining_wall_ns == 15000000 and observed.opt_work_us == 70000 and observed.codegen_work_us == 120000
let minimal = phase.check(backend_row + link_row, "build-id", 1000, 1050, 50000000, 45000000)?
assert minimal.opt_work_us is null and minimal.codegen_work_us is null
for bad in ["", backend_row, link_row, raw + link_row, backend_row + backend_row + link_row, backend_row + opt_row + opt_row + link_row,
  opt_row + backend_row + link_row, link_row + backend_row, backend_row + link_row + opt_row, raw.replace("build-id", with: "foreign"),
  raw.replace("native_program", with: "wrong"), raw.replace("1035000", with: "1025000"),
  raw.replace("1030000", with: "1030001").replace("120000\t1030001", with: "120000\t1030000"),
  raw.replace("1045000", with: "1055000"), raw.replace("1010000", with: "0"),
  raw.replace("70000", with: "nonnumeric"), raw.replace("codegen", with: "unknown"),
  raw.replace("opt", with: "unknown"), raw.trim()] {
  assert phase.check(bad, "build-id", 1000, 1050, 50000000, 45000000) is Err(_)
}
assert phase.check(raw, "build-id", 1000, 1050, 100000000, 45000000) is Err(_)
assert phase.check(raw, "build-id", 1000, 1050, 50000000, 29999999) is Err(_)
assert phase.check(raw, "build-id", 1000, 1050, 50000000, 50000001) is Err(_)
print "Forge timing diagnostic: 2 valid and 22 malformed/foreign/overlap/clock/over-budget controls"
