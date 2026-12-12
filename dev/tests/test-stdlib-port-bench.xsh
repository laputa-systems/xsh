# Native tests of the standard-library port benchmark (`bench/stdlib-port`),
# ported from the self-tests of `run.py` and `parity.py` and extended with the
# command-line contract and the pure pieces of the Linux route.
#
# The benchmark modules live in a directory whose name holds a hyphen, which a
# `use` path cannot name, so each case runs a short script under `xsh` with
# that directory on `XSH_MODULE_PATH` and reads the JSON it prints.

# The digest of `fixtures/unicode.txt` that `run.py` generates.
const UNICODE_DIGEST = "e79255e2291ef2494644e29bab78a32a0605e9cdfab8576b39d9d276a3d8e8c7"

# The `parity.py` fingerprint of the tar archive that `tar_tree` builds, in
# either GNU or POSIX format.
const TREE_FINGERPRINT = "acb4c34f2c3b4416f930a59b77b279b840c6e2e92a901c94d55baa00e4162232"

# The measurement rows that `linux-runner.xsh` prints for round 1 of
# `cold_trivial` (two samples) and `linux_uptime` (one sample).
const ROUND_ONE_ROWS = [
  "cold_trivial\twarmup\t0\tcandidate\t5000000",
  "cold_trivial\twarmup\t0\treference\t5000000",
  "cold_trivial\tsample\t0\tcandidate\t3000000",
  "cold_trivial\tsample\t0\treference\t2000000",
  "cold_trivial\tsample\t1\treference\t4000000",
  "cold_trivial\tsample\t1\tcandidate\t6000000",
  "linux_uptime\twarmup\t0\tcandidate\t1",
  "linux_uptime\twarmup\t0\treference\t1",
  "linux_uptime\tsample\t0\tcandidate\t1500000",
  "linux_uptime\tsample\t0\treference\t500000",
]

type BudgetCase = {kind: Str, reference: Float, delta: Float, budget: Float, passed: Bool}

type SpreadCase = {references: List[Float], candidates: List[Float], verdict: Str}

type BadRound = {lines: List[Str], round: Int, message: Str}

type UsageCase = {arguments: List[Str], message: Str}

# Nested scripts read JSON numbers through `number`, since `json.decode` reads
# `12.0` as the Int 12.
const NUMBER_HELPER = r"""
pure number(value: Any) -> Float {
  if let whole is Int = value { return whole.float() }
  if let fraction is Float = value { return fraction }
  0.0
}

"""

proc bench_dir(ctx: TestContext) [error] -> Path {
  fp"{ctx.core_dir.parent()}/bench/stdlib-port"
}

# Runs `body` after importing both benchmark modules and decodes the JSON it
# prints; `arguments` reach it as `args`.
proc bench_eval(ctx: TestContext, body: Str, arguments: List[Str] = []) [process, error] -> Result[Any, Error] {
  let source = "use stdlib_port\nuse port_parity\n\n" + NUMBER_HELPER + body
  let done = test.run_script(ctx, source, args: arguments, env: {XSH_MODULE_PATH: bench_dir(ctx)})?
  guard done.success else { fail f"nested script failed ({done.status}): {done.stderr}" }
  json.decode(done.stdout)
}

# One field of a decoded JSON object.
pure field(value: Any, name: Str) -> Result[Any, Error] {
  value.require(Map[Any])?.get(name) ?? null
}

# A JSON number as a Float: `json.decode` reads `12.0` as the Int 12.
pure number(value: Any) -> Result[Float, Error] {
  if let whole is Int = value { return Ok(whole.float()) }
  value.require()
}

# A JSON list of numbers as Floats.
pure numbers(value: Any) -> Result[List[Float], Error] {
  Ok([number(item)? for item in value.require(List[Any])?])
}

pure close(left: Float, right: Float) -> Bool {
  left - right < 0.000000001 and right - left < 0.000000001
}

test test_budget_takes_the_absolute_floor_under_twenty_ms { |ctx|
  let cases = [
    BudgetCase(kind: "end_to_end", reference: 94.0, delta: 0.0, budget: 9.4, passed: true),
    BudgetCase(kind: "end_to_end", reference: 115.0, delta: 0.0, budget: 11.5, passed: true),
    BudgetCase(kind: "cold", reference: 10.0, delta: 1.0, budget: 1.0, passed: true),
    BudgetCase(kind: "cold", reference: 10.0, delta: 1.001, budget: 1.0, passed: false),
    BudgetCase(kind: "end_to_end", reference: 15.0, delta: 2.0, budget: 2.0, passed: true),
    BudgetCase(kind: "end_to_end", reference: 15.0, delta: 2.001, budget: 2.0, passed: false),
    BudgetCase(kind: "end_to_end", reference: 25.0, delta: 2.5, budget: 2.5, passed: true),
    BudgetCase(kind: "end_to_end", reference: 25.0, delta: 2.501, budget: 2.5, passed: false),
  ]
  let budgets = bench_eval(
    ctx,
    r"""
let decoded = json.decode(args[0])?.require(List[Map[Any]])?
let budgets = [stdlib_port.budget_for((case.get("kind") ?? null).require(Str)?, number(case.get("reference") ?? null))? for case in decoded]
let unknown = stdlib_port.budget_for("warm", 1.0) is Err(_)
print (json.encode({budgets: budgets, unknown: unknown})?)
""",
    arguments: [json.encode([{kind: case.kind, reference: case.reference} for case in cases])?],
  )?
  let computed = numbers(field(budgets, "budgets")?)?
  assert computed.len() == cases.len()
  for index in range(cases.len()) {
    let case = cases[index]
    assert close(computed[index], case.budget), f"{case.kind} {case.reference}: {computed[index]}"
    assert (case.delta <= computed[index]) == case.passed, f"{case.kind} {case.reference} {case.delta}"
  }

  assert field(budgets, "unknown")?.require(Bool)?
}

# The summary of rounds whose medians are `references` and `candidates`, as
# the JSON object `summarize_rounds` gives.
proc summary(
  ctx: TestContext,
  references: List[Float],
  candidates: List[Float],
) [process, error] -> Result[Any, Error] {
  bench_eval(
    ctx,
    r"""
let references = [number(item) for item in json.decode(args[0])?.require(List[Any])?]
let candidates = [number(item) for item in json.decode(args[1])?.require(List[Any])?]
let rounds = collect {
  for index in range(references.len()) {
    yield stdlib_port.Round(
      index:,
      warmup_order: [],
      sample_order: [],
      reference_samples_ms: [references[index]],
      candidate_samples_ms: [candidates[index]],
      reference_median_ms: references[index],
      candidate_median_ms: candidates[index],
    )
  }
}
print (json.encode(stdlib_port.summarize_rounds("end_to_end", rounds)?)?)
""",
    arguments: [json.encode(references)?, json.encode(candidates)?],
  )
}

test test_three_rounds_report_spread_but_stay_inconclusive { |ctx|
  let result = summary(ctx, [10.0, 12.0, 14.0], [12.0, 12.0, 14.0])?
  assert number(field(result, "reference_median_ms")?)? == 12.0
  assert number(field(result, "candidate_median_ms")?)? == 12.0
  assert number(field(result, "reference_round_mad_ms")?)? == 2.0
  assert number(field(result, "candidate_round_mad_ms")?)? == 0.0
  assert numbers(field(result, "reference_samples")?)? == [10.0, 12.0, 14.0]
  assert field(result, "verdict")?.require(Str)? == "inconclusive"
  assert field(result, "passed")? == null
}

test test_one_round_has_no_spread { |ctx|
  let result = summary(ctx, [10.0], [10.5])?
  assert field(result, "reference_round_mad_ms")? == null
  assert field(result, "candidate_round_mad_ms")? == null
  assert field(result, "spread_ms")? == null
  assert number(field(result, "delta_ms")?)? == 0.5
  assert field(result, "verdict")?.require(Str)? == "inconclusive"
}

test test_round_spread_qualifies_the_verdict { |ctx|
  let cases = [
    SpreadCase(
      references: [
        10.0,
        8.0,
        12.0,
        6.0,
        14.0,
      ],
      candidates: [
        13.0,
        11.0,
        15.0,
        9.0,
        17.0,
      ],
      verdict: "inconclusive",
    ),
    SpreadCase(
      references: [
        9.0,
        9.0,
        10.0,
        11.0,
        11.0,
      ],
      candidates: [
        11.5,
        11.5,
        12.5,
        13.5,
        13.5,
      ],
      verdict: "inconclusive",
    ),
    SpreadCase(
      references: [
        10.0,
        10.0,
        10.0,
        10.0,
        10.0,
      ],
      candidates: [
        13.0,
        13.0,
        13.0,
        13.0,
        13.0,
      ],
      verdict: "regression",
    ),
    SpreadCase(references: [10.0, 10.0, 10.0, 10.0], candidates: [13.0, 13.0, 13.0, 13.0], verdict: "inconclusive"),
    SpreadCase(references: [10.0, 10.0, 10.0, 10.0, 10.0], candidates: [11.0, 11.0, 11.0, 11.0, 11.0], verdict: "pass"),
    SpreadCase(
      references: [
        10.0,
        8.0,
        12.0,
        6.0,
        14.0,
      ],
      candidates: [
        11.0,
        9.0,
        13.0,
        7.0,
        15.0,
      ],
      verdict: "inconclusive",
    ),
    SpreadCase(references: [10.0, 10.0, 10.0, 10.0, 20.0], candidates: [10.0, 10.0, 10.0, 20.0, 20.0], verdict: "pass"),
  ]
  for case in cases {
    let result = summary(ctx, case.references, case.candidates)?
    assert field(result, "verdict")?.require(Str)? == case.verdict, json.encode(result)?
    let passed = field(result, "passed")?
    if case.verdict == "inconclusive" {
      assert passed == null
    } else {
      assert passed.require(Bool)? == (case.verdict == "pass")
    }
  }

  # Beyond `run.py`'s cases: a delta exactly at the budget passes and is no
  # regression, as `delta + spread <= budget` and `delta - spread > budget` say.
  let boundary = summary(ctx, [10.0, 10.0, 10.0, 10.0, 10.0], [12.0, 12.0, 12.0, 12.0, 12.0])?
  assert field(boundary, "verdict")?.require(Str)? == "pass"
  let last = cases[-1]
  assert number(field(summary(ctx, last.references, last.candidates)?, "delta_ms")?)? == 0.0
}

test test_median_matches_statistics_median { |ctx|
  let medians = bench_eval(
    ctx,
    r"""
let odd = stdlib_port.median([3.0, 1.0, 2.0])?
let even = stdlib_port.median([4.0, 1.0, 3.0, 2.0])?
let empty = stdlib_port.median([]) is Err(_)
let shaped: List[Any] = [odd, even, empty]
print (json.encode(shaped)?)
""",
  )?
  let values = medians.require(List[Any])?
  assert number(values[0])? == 2.0 and number(values[1])? == 2.5 and values[2].require(Bool)?
}

test test_unexpected_status_fails_timing { |ctx|
  let directory = test.temp_dir(ctx, name: "status")?
  let binary = fp"{directory}/exit-seven"
  binary.write("#!/bin/sh\necho seven >&2\nexit 7\n", mode: 0o755)
  let result = bench_eval(
    ctx,
    r"""
let here = fp"{args[0]}"
let errors = fp"{args[2]}/stderr"
let script = fp"{here}/cold_trivial.xsh"
let elapsed = stdlib_port.run_once(args[1], script, 7, here, errors)?
let refused = match stdlib_port.run_once(args[1], script, 0, here, errors) {
  Ok(_) => "accepted"
  Err(failure) => failure.message
}
print (json.encode({elapsed: elapsed >= 0.0, refused: refused})?)
""",
    arguments: [bench_dir(ctx).display(), binary.display(), directory.display()],
  )?
  assert field(result, "elapsed")?.require(Bool)?
  let refused = field(result, "refused")?.require(Str)?
  assert refused == f"{binary} {bench_dir(ctx)}/cold_trivial.xsh exited 7, expected 0: seven\n"
}

test test_unicode_fixture_is_restored_byte_for_byte { |ctx|
  let directory = test.temp_dir(ctx, name: "unicode")?
  let fixture = fp"{directory}/unicode.txt"
  let first = bench_eval(
    ctx,
    r"""print (json.encode(stdlib_port.ensure_unicode_fixture(fp"{args[0]}")?)?)""",
    arguments: [fixture.display()],
  )?
  assert first.require(Str)? == UNICODE_DIGEST
  assert hash.sha256(fixture)?.hex() == UNICODE_DIGEST
  assert fixture.read_bytes()? == fp"{bench_dir(ctx)}/fixtures/unicode.txt".read_bytes()?
  let data = fixture.read_bytes()?
  let replacement = if data.byte_at(0) == 88 { b"Y" } else { b"X" }
  fixture.write(bytes.concat([replacement, data.slice(1)]))
  assert hash.sha256(fixture)?.hex() != UNICODE_DIGEST
  let again = bench_eval(
    ctx,
    r"""print (json.encode(stdlib_port.ensure_unicode_fixture(fp"{args[0]}")?)?)""",
    arguments: [fixture.display()],
  )?
  assert again.require(Str)? == UNICODE_DIGEST
  assert hash.sha256(fixture)?.hex() == UNICODE_DIGEST
}

# A shell script that prints `word` and `warn`, and exits 7.
pure fake_binary(word: Str) -> Str {
  f"#!/bin/sh\nprintf '{word}\\n'\nprintf 'warn\\n' >&2\nexit 7\n"
}

# The parity evidence of `cold_trivial` for two binaries.
proc parity_of(
  ctx: TestContext,
  reference: Path,
  candidate: Path,
  expected: Int,
) [process, error] -> Result[Any, Error] {
  bench_eval(
    ctx,
    r"""
let place = port_parity.layout(fp"{args[0]}")
let expected = args[3] as Int
print (json.encode(port_parity.compare_workload("cold_trivial", args[1], args[2], expected, null, place)?)?)
""",
    arguments: [bench_dir(ctx).display(), reference.display(), candidate.display(), f"{expected}"],
  )
}

test test_parity_accepts_an_expected_nonzero_status_and_detects_mismatch { |ctx|
  let directory = test.temp_dir(ctx, name: "parity")?
  let reference = fp"{directory}/reference"
  let candidate = fp"{directory}/candidate"
  reference.write(fake_binary("same"), mode: 0o755)
  candidate.write(fake_binary("same"), mode: 0o755)
  let equal = parity_of(ctx, reference, candidate, 7)?
  assert field(equal, "passed")?.require(Bool)?
  assert field(field(equal, "reference")?, "status")?.require(Int)? == 7
  assert field(field(equal, "reference")?, "stdout_base64")?.require(Str)? == b"same\n".base64()
  assert field(field(equal, "reference")?, "stderr_base64")?.require(Str)? == b"warn\n".base64()
  assert field(equal, "effect_scope")?.require(Str)? == "benchmark directory and core tree"
  let unexpected = parity_of(ctx, reference, candidate, 0)?
  assert ! field(unexpected, "passed")?.require(Bool)?
  assert ! field(field(unexpected, "matches")?, "status")?.require(Bool)?
  candidate.write(fake_binary("different"), mode: 0o755)
  let different = parity_of(ctx, reference, candidate, 7)?
  assert ! field(different, "passed")?.require(Bool)?
  let matches = field(different, "matches")?
  assert ! field(matches, "stdout")?.require(Bool)?
  assert field(matches, "stderr")?.require(Bool)? and field(matches, "side_effects")?.require(Bool)?
}

test test_snapshot_detects_new_changed_and_removed_entries { |ctx|
  let directory = test.temp_dir(ctx, name: "snapshot")?
  fp"{directory}/kept".write("same")
  fp"{directory}/edited".write("before", mode: 0o644)
  fp"{directory}/removed".write("gone")
  fp"{directory}/sub".mkdir()
  let result = bench_eval(
    ctx,
    r"""
let directory = fp"{args[0]}"
let before = port_parity.snapshot_paths([directory], directory)?
fp"{directory}/edited".write("after")
fp"{directory}/removed".remove()
fp"{directory}/sub/new".write("side effect")
fp"{directory}/sub/link".symlink(to: p"kept")
let changes = port_parity.changed_paths(before, port_parity.snapshot_paths([directory], directory)?)
print (json.encode(port_parity.changes_json(changes))?)
""",
    arguments: [directory.display()],
  )?
  let changes = result.require(Map[Any])?
  assert changes.keys() == ["edited", "removed", "sub/link", "sub/new"]
  let sha = hash.sha256(b"after").hex()
  let old = hash.sha256(b"before").hex()
  assert json.encode(changes["edited"])? == f"{{\"after\":[\"file\",420,\"{sha}\"],\"before\":[\"file\",420,\"{old}\"]}}"
  let gone = hash.sha256(b"gone").hex()
  assert json.encode(changes["removed"])? == f"{{\"after\":null,\"before\":[\"file\",420,\"{gone}\"]}}"
  assert json.encode(changes["sub/link"])? == "{\"after\":[\"link\",511,\"kept\"],\"before\":null}"
}

test test_self_timed_fields_are_normalized { |ctx|
  let result = bench_eval(
    ctx,
    r"""
let inputs = [b"meminfo 1 ms bytes=5\n", b"meminfo 2 ms bytes=5\n", b"x 12ms 7 ms_ a1 ms (30 ms) 4 ms"]
let normalized = [port_parity.normalize_timings(item).utf8()? for item in inputs]
let first = port_parity.encode_run("linux_meminfo", port_parity.RunResult(status: 0, stdout: inputs[0], stderr: b"", effects: {}))
let second = port_parity.encode_run("linux_meminfo", port_parity.RunResult(status: 0, stdout: inputs[1], stderr: b"", effects: {}))
let host = port_parity.encode_run("cold_trivial", port_parity.RunResult(status: 0, stdout: inputs[0], stderr: b"", effects: {}))
print (json.encode({normalized: normalized, raw_differs: first.stdout_base64 != second.stdout_base64, normalized_equal: first.normalized_stdout_base64 == second.normalized_stdout_base64, host_raw: host.normalized_stdout_base64 == host.stdout_base64})?)
""",
  )?
  assert field(result, "normalized")?.require(List[Str])? == [
    "meminfo <ms> bytes=5\n",
    "meminfo <ms> bytes=5\n",
    "x 12ms 7 ms_ a1 ms (<ms>) <ms>",
  ]
  assert field(result, "raw_differs")?.require(Bool)?
  assert field(result, "normalized_equal")?.require(Bool)?
  assert field(result, "host_raw")?.require(Bool)?
}

# The `sha256sum` lines that open a Linux round's output.
pure fixture_lines(modules: Str, meminfo: Str, uptime: Str) -> List[Str] {
  [f"{modules}  /proc/modules", f"{meminfo}  /proc/meminfo", f"{uptime}  /proc/uptime"]
}

# Parses `lines` as round `round` of `cold_trivial` (two samples) and
# `linux_uptime` (one sample); the result is the rounds or the error message.
proc linux_round(ctx: TestContext, lines: List[Str], round: Int) [process, error] -> Result[Any, Error] {
  bench_eval(
    ctx,
    r"""
let lines = json.decode(args[0])?.require(List[Str])?
let workloads = [stdlib_port.Workload(name: "cold_trivial", kind: "cold", samples: 2, linux_only: false), stdlib_port.Workload(name: "linux_uptime", kind: "end_to_end", samples: 1, linux_only: true)]
let fixtures: Map[Str] = {"fixtures/modules-200.txt": "m", "fixtures/meminfo.txt": "i", "fixtures/uptime.txt": "u"}
let result: Any = match stdlib_port.parse_linux_round(lines, workloads, args[1] as Int, fixtures) {
  Ok(rows) => rows
  Err(failure) => failure.message
}
print (json.encode(result)?)
""",
    arguments: [json.encode(lines)?, f"{round}"],
  )
}

test test_linux_round_rows_follow_the_expected_sequence { |ctx|
  let rows = linux_round(ctx, fixture_lines("m", "i", "u") + ROUND_ONE_ROWS, 1)?
  let cold = field(rows, "cold_trivial")?
  assert field(cold, "index")?.require(Int)? == 1
  assert field(cold, "warmup_order")?.require(List[Str])? == ["candidate", "reference"]
  assert field(cold, "sample_order")?.require(List[List[Str]])? == [
    ["candidate", "reference"],
    ["reference", "candidate"],
  ]
  assert numbers(field(cold, "reference_samples_ms")?)? == [2.0, 4.0]
  assert numbers(field(cold, "candidate_samples_ms")?)? == [3.0, 6.0]
  assert number(field(cold, "reference_median_ms")?)? == 3.0
  assert number(field(cold, "candidate_median_ms")?)? == 4.5
  let uptime = field(rows, "linux_uptime")?
  assert number(field(uptime, "reference_median_ms")?)? == 0.5
  assert number(field(uptime, "candidate_median_ms")?)? == 1.5
}

test test_linux_round_rejects_bad_output { |ctx|
  let good = fixture_lines("m", "i", "u")
  let reordered = [ROUND_ONE_ROWS[1], ROUND_ONE_ROWS[0], @ROUND_ONE_ROWS[2..]]
  let cases = [
    BadRound(
      fixture_lines("m", "i", "x") + ROUND_ONE_ROWS,
      1,
      "container /proc fixtures do not match the committed inputs",
    ),
    BadRound(good[0..2], 1, "container /proc fixtures do not match the committed inputs"),
    BadRound(
      good + reordered,
      1,
      "Linux benchmark emitted an incomplete or reordered sample sequence",
    ),
    BadRound(
      good + ROUND_ONE_ROWS,
      0,
      "Linux benchmark emitted an incomplete or reordered sample sequence",
    ),
    BadRound(
      good + ROUND_ONE_ROWS[0..9],
      1,
      "Linux benchmark emitted an incomplete or reordered sample sequence",
    ),
    BadRound(
      [
        @good,
        "cold_trivial\twarmup\t0\tcandidate",
      ],
      1,
      "invalid Linux benchmark row: 'cold_trivial\\twarmup\\t0\\tcandidate'",
    ),
    BadRound(
      [
        @good,
        "cold_trivial\twarmup\tx\tcandidate\t1",
      ],
      1,
      "invalid Linux benchmark measurement: 'cold_trivial\\twarmup\\tx\\tcandidate\\t1'",
    ),
    BadRound(
      [
        @good,
        "cold_trivial\twarmup\t0\tother\t1",
      ],
      1,
      "invalid Linux benchmark side or duration: 'cold_trivial\\twarmup\\t0\\tother\\t1'",
    ),
    BadRound(
      [
        @good,
        "cold_trivial\twarmup\t0\treference\t-1",
      ],
      1,
      "invalid Linux benchmark side or duration: 'cold_trivial\\twarmup\\t0\\treference\\t-1'",
    ),
    BadRound(
      [
        @good,
        "mystery\twarmup\t0\treference\t1",
      ],
      1,
      "unexpected Linux workload: mystery",
    ),
  ]
  for case in cases {
    let result = linux_round(ctx, case.lines, case.round)?
    assert result.require(Str)? == case.message, json.encode(result)?
  }
}

test test_linux_round_runs_every_workload_in_one_container { |ctx|
  let result = bench_eval(
    ctx,
    r"""
let workloads = [stdlib_port.Workload(name: "cold_trivial", kind: "cold", samples: 2, linux_only: false), stdlib_port.Workload(name: "linux_uptime", kind: "end_to_end", samples: 1, linux_only: true)]
print (json.encode(stdlib_port.linux_round_arguments("/r/xsh", "/c/xsh", workloads, 3, p"/repo", "img@sha256:0"))?)
""",
  )?
  let arguments = result.require(List[Str])?
  assert arguments[0..7] == ["run", "--rm", "--privileged", "--platform", "linux/arm64", "-v", "/repo:/work:ro"]
  assert arguments[arguments.len() - 12..] == [
    "/bench/candidate/xsh",
    "/work/bench/stdlib-port/linux-runner.xsh",
    "--",
    "/bench/reference/xsh",
    "/bench/candidate/xsh",
    "3",
    "cold_trivial",
    "2",
    "0",
    "linux_uptime",
    "1",
    "0",
  ]
  assert "img@sha256:0" in arguments
}

test test_docker_diff_keeps_leaf_changes_outside_the_mounts { |ctx|
  let listing = [
    "C /etc",
    "A /etc/new",
    "C /work",
    "A /work/x",
    "A /bench/xsh",
    "D /tmp/gone",
    "C /root",
    "C /root/.cache",
    "A /root/.cache/a",
  ].join("\n")
  let result = bench_eval(ctx, r"""print (json.encode(port_parity.diff_leaves(args[0])?)?)""", arguments: [listing])?
  assert json.encode(result)? == json.encode({"/etc/new": "A", "/root/.cache/a": "A", "/tmp/gone": "D"})?
  let ids = bench_eval(
    ctx,
    r"""
let valid = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
print (json.encode([port_parity.is_container_id(valid), port_parity.is_container_id(valid.upper()), port_parity.is_container_id(valid[1..])])?)
""",
  )?
  assert json.encode(ids)? == "[true,false,false]"
}

test test_tar_fingerprint_matches_parity_py { |ctx|
  let directory = test.temp_dir(ctx, name: "tar")?
  let tree = fp"{directory}/t"
  tree.mkdir()
  fp"{tree}/a.txt".write("hello\n", mode: 0o644)
  fp"{tree}/link".symlink(to: p"a.txt")
  var long = ""
  for _ in range(120) { long += "n" }
  fp"{tree}/{long}.txt".write("x", mode: 0o600)
  tree.chmod(0o755)
  var fingerprints = []
  for format in ["gnu", "posix"] {
    let tarball = fp"{directory}/{format}.tar"
    let made = run.capture --text tar -C $directory --format=$format --sort=name -cf $tarball t
    if ! made.status.ok { test.skip(f"tar cannot write the {format} format here: {made.stderr}") }
    let result = bench_eval(
      ctx,
      r"""print (json.encode(port_parity.tar_fingerprint(fp"{args[0]}".read_bytes()?)?)?)""",
      arguments: [tarball.display()],
    )?
    fingerprints += [result.require(Str)?]
  }

  assert fingerprints == [TREE_FINGERPRINT, TREE_FINGERPRINT]
}

test test_round_lines_match_run_py { |ctx|
  let result = bench_eval(
    ctx,
    r"""
print (json.encode([
  stdlib_port.round_line(0, "cold_trivial", 7.485, 7.31, 1.0),
  stdlib_port.round_line(4, "cold_trivial", 1753.517, 1769.976, 175.352),
  stdlib_port.round_line(1, "cold_trivial", 10.0, 10.0, 2.0),
])?)
""",
  )?
  assert result.require(List[Str])? == [
    "round=1 cold_trivial         ref=   7.485 cand=   7.310 delta=  -0.175 budget=  1.000 unqualified round",
    "round=5 cold_trivial         ref=1753.517 cand=1769.976 delta= +16.459 budget=175.352 unqualified round",
    "round=2 cold_trivial         ref=  10.000 cand=  10.000 delta=  +0.000 budget=  2.000 unqualified round",
  ]
}

test test_exit_status_separates_failures_from_inconclusive_results { |ctx|
  let result = bench_eval(
    ctx,
    r"""
print (json.encode([
  stdlib_port.run_status(["a"], [], [], false),
  stdlib_port.run_status([], ["a"], [], false),
  stdlib_port.run_status([], [], ["a"], false),
  stdlib_port.run_status(["a"], ["a"], [], true),
  stdlib_port.run_status(["a"], [], ["b"], true),
  stdlib_port.run_status([], [], [], false),
])?)
""",
  )?
  assert result.require(List[Int])? == [1, 0, 2, 1, 0, 0]
}

# Runs an entry script of the benchmark with `arguments`.
type Finished = {status: Int, stdout: Str, stderr: Str}

proc entry(ctx: TestContext, script: Str, arguments: List[Str]) [process, error] -> Result[Finished, Error] {
  let script_path = fp"{bench_dir(ctx)}/{script}"
  let done = run.capture --text $ctx.xsh_bin $script_path -- @arguments
  Ok(Finished(status: done.status.shell_code()?, stdout: done.stdout, stderr: done.stderr))
}

test test_run_refuses_bad_command_lines_with_status_two { |ctx|
  let cases = [
    UsageCase([], "the following arguments are required: --reference, --candidate"),
    UsageCase(
      [
        "--reference",
        "xsh",
        "--candidate",
        "/c",
      ],
      "--reference and --candidate must be absolute paths",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "c",
      ],
      "--reference and --candidate must be absolute paths",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--samples",
        "0",
      ],
      "--samples must be positive",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--samples",
        "-1",
      ],
      "--samples must be positive",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--rounds",
        "0",
      ],
      "--rounds must be at least 1",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--rounds",
        "x",
      ],
      "argument --rounds: invalid int value: 'x'",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--workload",
        "linux_uptime",
      ],
      "selected workloads require --linux",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--workload",
        "nope",
      ],
      "argument --workload: invalid choice: 'nope' (choose from ",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--bogus",
      ],
      "unrecognized arguments: --bogus",
    ),
    UsageCase(
      [
        "--reference",
        "/r",
        "--candidate",
        "/c",
        "--o",
        "x",
      ],
      "ambiguous option: --o could match --out, --observe",
    ),
  ]
  for case in cases {
    let done = entry(ctx, "run.xsh", case.arguments)?
    assert done.status == 2, case.arguments.join(" ")
    assert done.stdout == ""
    assert done.stderr.starts_with("usage: run.xsh [-h] --reference REFERENCE --candidate CANDIDATE [--out OUT]\n")
    assert f"\nrun.xsh: error: {case.message}" in done.stderr, done.stderr
  }

  let help = entry(ctx, "run.xsh", ["-h"])?
  assert help.status == 0 and help.stdout.ends_with("container; run the Linux-only workloads\n")
}

test test_parity_refuses_bad_command_lines_with_status_two { |ctx|
  let relative = entry(ctx, "parity.xsh", ["--reference", "xsh", "--candidate", "/c"])?
  assert relative.status == 2
  assert relative.stderr == [
    "usage: parity.xsh [-h] --reference REFERENCE --candidate CANDIDATE [--linux]",
    "                  [--out OUT]",
    "parity.xsh: error: binary paths must be absolute",
    "",
  ].join("\n")
  let missing = entry(ctx, "parity.xsh", ["--candidate", "/c"])?
  assert missing.status == 2
  assert missing.stderr.ends_with("parity.xsh: error: the following arguments are required: --reference\n")
}

test test_self_tests_pass { |ctx|
  let run_test = entry(ctx, "run.xsh", ["--self-test"])?
  assert run_test.status == 0, run_test.stderr
  assert run_test.stdout == "self-test: 8 budget cases and 7 spread cases match\n"
  let parity_test = entry(ctx, "parity.xsh", ["--self-test"])?
  assert parity_test.status == 0, parity_test.stderr
  assert parity_test.stdout == "parity self-test: expected nonzero and output mismatch detected\n"
}

test test_timing_failure_exits_one_without_a_report { |ctx|
  let directory = test.temp_dir(ctx, name: "timing")?
  let binary = fp"{directory}/exit-four"
  binary.write("#!/bin/sh\necho oops >&2\nexit 4\n", mode: 0o755)
  let out = fp"{directory}/report.json"
  let done = entry(
    ctx,
    "run.xsh",
    [
      "--reference",
      ctx.xsh_bin.display(),
      "--candidate",
      binary.display(),
      "--workload",
      "cold_trivial",
      "--samples",
      "1",
      "--out",
      out.display(),
    ],
  )?
  assert done.status == 1
  assert done.stderr == f"{binary} {bench_dir(ctx)}/cold_trivial.xsh exited 4, expected 0: oops\n\n"
  assert ! out.exists()?
}
