##! Pins the `native-lex package` output adapter that
##! `dev/xnet_closure_compile_report.xsh` uses: stdout lines and generated
##! `compiled.rs` entries parse into typed counts, refusals and boundary sites,
##! and malformed or unknown text fails.

use xnet_closure_compile_report as report

const PREFIX = "/xnet/"
const ENTRY = "src/relay/relay.xsh"

const PACKAGE_OUTPUT = """interpreted: usage: StmtPrint, ExprAbort
interpreted: /xnet/src/contracts/identity.xsh.key_from_text: method base64_decode with 0 arguments on Str
interpreted: /xnet/src/contracts/queue.xsh.remove: method remove with 1 arguments on Map(Str, Tag("/xnet/src/contracts/identity.xsh.IpFamily"))
compiled: 95 of 130 functions
boundaries: 29 sites in 18 functions
"""

const STRICT_OUTPUT = """interpreted: usage: StmtPrint
compiled: 1 of 2 functions
"""

const COMPILED_RS = """use xsh::native_lex::{
    At, Boundary, BoundaryReturn, Native, V,
};

const BOUNDARIES_8: &[Boundary] = &[
    Boundary { target: 7, arity: 1, returns: BoundaryReturn::Result, effects: 0 },
    Boundary { target: 11, arity: 1, returns: BoundaryReturn::Plain, effects: 0 },
];

pub const NATIVE: &[Native<Image>] = &[
    Native { index: 8, name: "/xnet/src/contracts/identity.xsh.ipv4_ok", depth: 2, fallible: false, run: |rt, image, args| xsh_8_ipv4_ok(rt, image, args.at(0).text()).map(V::bool), boundaries: BOUNDARIES_8 },
    Native { index: 9, name: "/xnet/src/contracts/identity.xsh.other", depth: 1, fallible: true, run: |rt, image, args| xsh_9_other(rt, image), boundaries: &[] },
    Native { index: 10, name: "entry_fn", depth: 1, fallible: false, run: |rt, image, args| xsh_10_entry(rt, image, args.at(0)), boundaries: &[] },
];
"""

test package_output_parses_counts_refusals_and_boundaries {
  let output = report.parse_package_stdout(PACKAGE_OUTPUT, PREFIX, ENTRY)?
  assert output.functions == 130
  assert output.compiled == 95
  assert output.interpreted == 3
  assert output.boundary_sites == 29
  assert output.boundary_functions == 18
  assert output.has_compiled
  assert output.has_boundaries
  assert output.refusals == [
    report.Refusal(name: "src/relay/relay.xsh.usage", construct: "StmtPrint, ExprAbort"),
    report.Refusal(name: "src/contracts/identity.xsh.key_from_text", construct: "method base64_decode with 0 arguments on Str"),
    report.Refusal(
      name: "src/contracts/queue.xsh.remove",
      construct: """method remove with 1 arguments on Map(Str, Tag("src/contracts/identity.xsh.IpFamily"))""",
    ),
  ]
}

test strict_output_has_no_boundary_line {
  let output = report.parse_package_stdout(STRICT_OUTPUT, PREFIX, ENTRY)?
  assert output.functions == 2
  assert output.compiled == 1
  assert output.interpreted == 1
  assert !output.has_boundaries
  assert output.boundary_sites == 0
}

test embedded_stdlib_names_stay_as_printed {
  let output = report.parse_package_stdout(
    "interpreted: <xsh-stdlib:sqlite>.apply: ExprModuleCall\ninterpreted: local: StmtPrint\ncompiled: 0 of 2 functions\n",
    PREFIX,
    ENTRY,
  )?
  assert output.refusals == [
    report.Refusal(name: "<xsh-stdlib:sqlite>.apply", construct: "ExprModuleCall"),
    report.Refusal(name: "src/relay/relay.xsh.local", construct: "StmtPrint"),
  ]
  let image = report.parse_compiled(
    "Native { index: 1, name: \"<xsh-stdlib:sqlite>.check\", depth: 1, fallible: true, run: |rt, image, args| x(rt, image), boundaries: &[] },\n",
    PREFIX,
    ENTRY,
  )?
  assert image.names == ["<xsh-stdlib:sqlite>.check"]
}

test package_output_without_a_compiled_line_is_reported_as_absent {
  let output = report.parse_package_stdout("interpreted: usage: StmtPrint\n", PREFIX, ENTRY)?
  assert !output.has_compiled
  assert output.compiled == 0
  assert output.interpreted == 1
}

test malformed_or_unknown_package_output_fails {
  assert report.parse_package_stdout("surprise: text\n", PREFIX, ENTRY) is Err(_)
  assert report.parse_package_stdout("compiled: many of them\n", PREFIX, ENTRY) is Err(_)
  assert report.parse_package_stdout("compiled: 1 of 2 functions\ncompiled: 1 of 2 functions\n", PREFIX, ENTRY) is Err(_)
  assert report.parse_package_stdout("interpreted: no-separator\n", PREFIX, ENTRY) is Err(_)
  assert report.parse_package_stdout("boundaries: 3 sites\n", PREFIX, ENTRY) is Err(_)
}

test compiled_rs_parses_native_names_and_boundary_sites {
  let image = report.parse_compiled(COMPILED_RS, PREFIX, ENTRY)?
  assert image.names == [
    "src/contracts/identity.xsh.ipv4_ok",
    "src/contracts/identity.xsh.other",
    "src/relay/relay.xsh.entry_fn",
  ]
  assert image.sites == 2
  let sites = image.boundaries.get("src/contracts/identity.xsh.ipv4_ok") ?? 0
  assert sites == 2
  assert !("src/contracts/identity.xsh.other" in image.boundaries)
  assert !("src/relay/relay.xsh.entry_fn" in image.boundaries)
}

test malformed_compiled_rs_fails {
  assert report.parse_compiled("Native { index: 1, depth: 1, boundaries: &[] }\n", PREFIX, ENTRY) is Err(_)
  assert report.parse_compiled(
    "Native { index: 1, name: \"/xnet/a.xsh.f\", boundaries: BOUNDARIES_4 }\n",
    PREFIX,
    ENTRY,
  ) is Err(_)
  assert report.parse_compiled(
    "const BOUNDARIES_8: &[Boundary] = &[\n    Boundary { target: 7 },\n",
    PREFIX,
    ENTRY,
  ) is Err(_)
  assert report.parse_compiled(
    """const BOUNDARIES_8: &[Boundary] = &[
];
const BOUNDARIES_8: &[Boundary] = &[
];
""",
    PREFIX,
    ENTRY,
  ) is Err(_)
}
