use performance.measure
use performance.profile_bench

type Outcome = {status: Int, stdout: Str, stderr: Str}

# A complete profile report with no attribution sites, as the Python tests
# built it.
const empty_report = r"""{"format": "xsht-profile/1", "complete": true, "execution_status": 0,
 "completeness": {"dropped": 0, "mode": "attribution", "opaque_regions": [], OMITTED},
 "sites": [], "stages": [], "critical_path": [], "edges": EDGES,
 "critical_path_kind": "dominant-aggregate-stack", "unobserved": []}"""

const site = r"""{"kind": "proc", "name": "main", "file": "x.xsh", "line": 1, "exclusive_ns": 5, "alloc_bytes": 0, "calls": 1}"""

proc report_text(dropped: Str, omitted: Str, edges: Str) -> Str {
  let completeness = if omitted.is_empty() { r""""dropped": 0""" } else { f"\"omitted_path_calls\": {omitted}" }
  empty_report.replace(r""""dropped": 0""", with: f"\"dropped\": {dropped}").replace(", OMITTED", with: if omitted.is_empty() { "" } else { f", {completeness}" }).replace("EDGES", with: edges)
}

proc report_error(file: Path, text: Str, allow_empty: Bool) -> Str {
  file.write(text)
  match try { profile_bench.profile_report(file, allow_empty)? } {
    Ok(found) => f"accepted {found.attribution} {found.sites}"
    Err(cause) => cause.message
  }
}

proc failure(command: List[Str], expected: Bytes, work: Path, root: Path) -> Str {
  let invocation = profile_bench.Invocation("case", expected, command)
  match try { profile_bench.observe(invocation, work, 10s, null, {}, root)? } {
    Ok(_) => "accepted"
    Err(cause) => cause.message
  }
}

proc harness(xsh: Path, arguments: List[Str]) -> Result[Outcome, Error] {
  let root = fs.cwd()?
  let launched = env ({XSH_MODULE_PATH: f"{root}/dev:{root}/core"}) {
    let script = fp"{root}/dev/performance/profile_bench.xsh"
    run.capture --text $xsh $script -- @arguments
  }?
  Ok(Outcome(status: launched.status.shell_code()?, stdout: launched.stdout, stderr: launched.stderr))
}

test test_frozen_matrix_has_no_duplicate_names { |ctx|
  let names = profile_bench.frozen_names()
  assert names.to_set().len() == names.len()
  assert names.len() == 21
  let registered = profile_bench.registered(false)
  assert registered.len() == 36 and registered.to_set().len() == 36
  assert profile_bench.registered(true)[-2..] == ["pm-help", "pm-catalog"]
  assert profile_bench.selectable(false) == [@registered, "one-byte-control", "one-byte-slice", "one-byte-text", "one-byte-ints"]
  # The workloads read their package oracles; empty ones stand in, as the
  # Python test's mocked fixture returned empty bytes.
  let fixtures = ctx.temp_root
  for rows in [@profile_bench.package_row_shapes, @profile_bench.demanding_package_row_shapes] {
    fp"{fixtures}/{rows}/expected".mkdir()
    for script in ["json", "directory"] { fp"{fixtures}/{rows}/expected/{script}".write("") }
  }
  let workloads = profile_bench.frozen_workloads(fixtures, fs.cwd()?, null)?
  assert [case.name for case in workloads] == names
  let selected = profile_bench.frozen_workloads(fixtures, fs.cwd()?, ["spawn-128", "json-2n"])?
  assert [case.name for case in selected] == ["json-2n", "spawn-128"]
  assert selected[0].arguments == [fp"{fixtures}/4096".display()]
  assert profile_bench.frozen_workloads(fixtures, fs.cwd()?, ["missing"]) is Err(_)
  assert profile_bench.frozen_workloads(fixtures, fs.cwd()?, []) is Err(_)
}

test test_empty_attribution_requires_explicit_permission { |ctx|
  let file = fp"{ctx.temp_root}/report.json"
  let empty = report_text("0", "", "[]")
  assert "no attribution" in report_error(file, empty, false)
  assert report_error(file, empty, true) == "accepted absent 0"
  assert "incomplete" in report_error(file, report_text("1", "", "[]"), true)
  for invalid in ["1", "null", "false", "-1"] {
    let message = report_text("0", invalid, "[]") |> report_error(file, _, true)
    assert "incomplete" in message, f"{invalid}: {message}"
  }
  assert report_error(file, report_text("0", "0", "[]"), true) == "accepted absent 0"
  assert "call graph" in report_error(file, report_text("0", "0", r"""[{"caller": 0, "callee": 0, "calls": 1}]"""), true)
  assert "duplicate" in report_error(file, r"""{"format": "xsht-profile/1", "format": "xsht-profile/1"}""", true)
  assert "invalid profile" in report_error(file, "{", true)
  assert "incomplete" in report_error(file, "[]", true)
}

test test_complete_report_with_sites_is_present { |ctx|
  let file = fp"{ctx.temp_root}/report.json"
  let with_site = report_text("0", "0", r"""[{"caller": 0, "callee": 0, "calls": 3}]""").replace(r""""sites": []""", with: f"\"sites\": [{site}]")
  assert report_error(file, with_site, false) == "accepted present 1"
  let stage = with_site.replace(r""""stages": []""", with: r""""stages": [{"file": "x.xsh", "line": 2, "items": 4, "buffered_results": 0, "imbalance": 1.5}]""")
  assert report_error(file, stage, false) == "accepted present 1"
  assert "incomplete" in report_error(file, stage.replace("\"imbalance\": 1.5", with: "\"imbalance\": -1.5"), false)
  assert "incomplete" in report_error(file, with_site.replace("\"line\": 1", with: "\"line\": \"1\""), false)
  assert "incomplete" in report_error(file, with_site.replace(r""""complete": true""", with: r""""complete": 1"""), false)
  assert "incomplete" in report_error(file, with_site.replace(r""""execution_status": 0""", with: r""""execution_status": 1"""), false)
  let region = with_site.replace(r""""opaque_regions": []""", with: r""""opaque_regions": [{"kind": "wait", "count": 1, "wall_ns": 2, "overlapping": 0}]""")
  assert "opaque regions" in report_error(file, region, false)
  assert report_error(file, region.replace("\"overlapping\": 0", with: "\"overlapping\": false"), false) == "accepted present 1"
  assert "call graph" in report_error(file, with_site.replace(r""""unobserved": []""", with: r""""unobserved": [1]"""), false)
  assert "call graph" in report_error(file, with_site.replace("dominant-aggregate-stack", with: "other"), false)
}

test test_user_instructions_and_counted_command { |ctx|
  let stat = fp"{ctx.temp_root}/perf-stat.csv"
  stat.write("# started on Sat\n\n<not counted>,,instructions:u,0,100.00,,\n12345,,instructions:u,1000,100.00,,\n")
  assert profile_bench.user_instructions(stat)? == 12345
  stat.write("12345,,cycles:u,1000,100.00,,\n")
  assert profile_bench.user_instructions(stat) is Err(_)
  assert profile_bench.counted(["xsh", "a.xsh"], stat) == ["perf", "stat", "-x,", "-e", "instructions:u", "-o", stat.display(), "--", "xsh", "a.xsh"]
}

test test_lock_covers_execution_and_is_released { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the bench lock is util-linux `flock`"); return }
  let root = ctx.temp_root
  let lock = fp"{root}/window.lock"
  let work = fp"{root}/work"
  work.mkdir()
  # The child sees the lock held while it runs.
  let probe = ["sh", "-c", f"if flock -n {lock} true; then echo free; else echo held; fi"]
  let held = profile_bench.Invocation("probe", b"held\n", probe)
  let sample = profile_bench.observe(held, work, 10s, lock, {}, root)?
  assert sample.wall > 0.0 and sample.instructions == null
  # Without the lock, and after the locked run, the lock is free.
  let free = profile_bench.Invocation("probe", b"free\n", probe)
  let _ = profile_bench.observe(free, work, 10s, null, {}, root)?
  let _again = fs.lock(lock, nonblocking: true)?
}

test test_observe_enforces_the_oracle { |ctx|
  let root = ctx.temp_root
  let work = fp"{root}/work"
  work.mkdir()
  fp"{work}/kept".write("x", mode: 0o644)
  assert failure(["sh", "-c", "echo ok"], b"ok\n", work, root) == "accepted"
  assert failure(["sh", "-c", "echo no"], b"ok\n", work, root) == "case: observation differs from the oracle: stdout differs"
  assert failure(["sh", "-c", "echo ok; exit 4"], b"ok\n", work, root) == "case: observation differs from the oracle: exit 4"
  assert failure(["sh", "-c", "echo ok; echo warn >&2"], b"ok\n", work, root) == "case: observation differs from the oracle: stderr warn"
  assert failure(["sh", "-c", "echo ok; echo y > kept"], b"ok\n", work, root) == "case: observation differs from the oracle: working directory changed"
  assert failure(["sh", "-c", "echo ok; ln -s kept link"], b"ok\n", work, root) == "case: observation differs from the oracle: working directory changed"
  assert failure(["sh", "-c", "echo ok; chmod 600 kept"], b"ok\n", work, root) == "case: observation differs from the oracle: working directory changed"
  # The child's environment carries the overlay.
  let invocation = profile_bench.Invocation("case", b"off\n", ["sh", "-c", "echo $XSH_PREPARED_CACHE"])
  let _ = profile_bench.observe(invocation, work, 10s, null, {XSH_PREPARED_CACHE: "off"}, root)?
}

test test_describe_matches_statistics_median {
  let odd = profile_bench.describe([0.3, 0.1, 0.2])?
  assert odd.median == 0.2 and odd.min == 0.1 and odd.max == 0.3
  assert profile_bench.describe([4.0, 1.0, 3.0, 2.0])?.median == 2.5
  assert profile_bench.describe([]) is Err(_)
}

# Digests of what the Python bench/consolidation/fixtures.py (since replaced by consolidation_fixtures.xsh) and
# dev/performance/core_cases.py wrote for the same shapes (Python 3, Dec 12
# 2026); the harness generates its fixtures itself and must write the same
# bytes.
test test_fixtures_match_the_python_generators { |ctx|
  let fixtures = ctx.temp_root.resolve()?
  let source = fs.cwd()?
  profile_bench.generate_package_fixture(fp"{fixtures}/2048", 2048)
  let package = {
    "index.json": "5c319f6d4a421e5059bc10e3300c19684340b8ca27410747a84d20567237abe2",
    "replacement.json": "a65e8ba2e4a4c2c2dd31a549966ab19bba5ec08084b5944a92c418bb1e61aa71",
    "addition.json": "ee01b8c70488960495ed55e5feb70a2950f895bb059e96205bc982ab2b752e7b",
    "expected/json": "755fa1c557ea4d81479acad6aa9fd7b7d1aebe71c78e6d6dda6f9dce59669ef2",
    "expected/directory": "c4f29b44096406c442f6003c362b8ecef07f943c3eea4969eb48e2c76bfe0449",
  }
  for name in package.keys() {
    assert hash.sha256(fp"{fixtures}/2048/{name}")?.hex() == package[name], name
  }
  assert (fs.walk(fp"{fixtures}/2048/tree", gitignore: false, hidden: true) |> count()) == 1078
  assert fp"{fixtures}/2048/tree/link-file".readlink()? == p"group-000/file 000 [x]*.txt"
  assert profile_bench.generate_package_fixture(fp"{fixtures}/2048", 2048) is Err(_)
  assert profile_bench.generate_package_fixture(fp"{fixtures}/100", 100) is Err(_)
  let inputs = {
    "core-sort-small": "8a177bc812d198ad00c051465a65418e1bede4cced6b460ac567cc39718cda0c",
    "core-awk-small": "8a177bc812d198ad00c051465a65418e1bede4cced6b460ac567cc39718cda0c",
    "core-json-small": "7ea40f135631ea16bd5332a760958a159c9c0afe7e2bdb3ce9ed2fce73572134",
    "core-wc-small": "d4514282a576affbca30b16d201d72e7d5921563848ce9e6c071c66e78dd5995",
  }
  let expected = {
    "core-sort-small": "056eb32b1f9da4f90db6a808d9bc10a93285d05a9bfb38afc4d1b19fab1fbac7",
    "core-awk-small": "5b1ca1be0d02719e36f480547689db099d75270a3b4a0adad004dfcd7a62a15d",
    "core-json-small": "86d56668602c92d4a3f3b88b384d21da79231c8fa378a9c2f891f1d50e40e074",
    "core-traversal-small": "54971e086974adc348c146e16804d0fdc2da81b5403551c7c423e765233d422a",
  }
  for name in ["core-wc-small", "core-sort-small", "core-awk-small", "core-json-small", "core-traversal-small"] {
    let case = profile_bench.prepare_core_case(name, fixtures, source)?
    if name in inputs.keys() {
      assert hash.sha256(fp"{fixtures}/{name}/input")?.hex() == inputs[name], name
    }
    if name in expected.keys() {
      assert case.expected_stdout.sha256().hex() == expected[name], name
    }
  }
  let files = fs.files(fp"{fixtures}/core-traversal-small", gitignore: false, hidden: true) |> count()
  assert files == 33
  let wc = profile_bench.prepare_core_case("core-wc-medium", fixtures, source)?
  assert wc.arguments == ["--lines", fp"{fixtures}/core-wc-medium/input".display()]
  assert wc.expected_stdout == bytes.from_text(f"48395 {fixtures}/core-wc-medium/input\n")
  assert profile_bench.prepare_core_case("core-wc-medium", fixtures, source) is Err(_)
  assert profile_bench.prepare_core_case("core-pipeline-small", fixtures, source) is Err(_)
}

test test_profile_case_reports_pairs_and_ratios { |ctx|
  let root = ctx.temp_root.resolve()?
  let work = fp"{root}/work"
  work.mkdir()
  let source = fs.cwd()?
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let case = profile_bench.frozen_workloads(root, source, ["startup-trivial"])?[0]
  let options = profile_bench.CaseOptions(
    allow_empty: false,
    window_lock: null,
    instructions: false,
    base_xsht: xsht,
    overlay: {XSH_PREPARED_CACHE: "off"},
    scratch: root,
  )
  let result = profile_bench.profile_case(case, ctx.xsh_bin, xsht, work, fp"{root}/profile.json", 2, options)?

  assert result.keys() == ["first", "pairs", "profile_to_base_profile_ratio", "profile_to_plain_ratio", "summary"]
  let pairs = (result.get("pairs") ?? null).require(List[Map[Any]])?
  assert pairs.len() == 2
  assert pairs[0].keys() == ["base-profile", "base-profile-report", "plain", "profile", "report"]
  let report = (pairs[1].get("report") ?? null).require(profile_bench.ProfileSummary)?
  assert report.attribution == "present" and report.sites > 0
  let summary = (result.get("summary") ?? null).require(Map[Map[measure.Description]])?
  assert summary.keys() == ["base-profile", "plain", "profile"]
  assert summary["plain"]["wall"].min <= summary["plain"]["wall"].median
}

test test_help_list_and_usage_errors { |ctx|
  let help = harness(ctx.xsh_bin, ["--help"])?
  assert help.status == 0 and help.stderr == "", help.stderr
  assert help.stdout.starts_with("usage: profile_bench.xsh")
  assert "Ctrl-C cancels the run and cleans temporary work" in help.stdout
  assert "second Ctrl-C forces exit" in help.stdout
  let listed = harness(ctx.xsh_bin, ["--list"])?
  assert listed.status == 0 and listed.stdout.lines() == profile_bench.selectable(false)
  for case in [
    {arguments: ["--repeats", "0", "--list"], message: "--repeats must be positive"},
    {arguments: ["--list", "--case", "spawn-128"], message: "--list cannot be combined with execution options"},
    {arguments: ["--xsh", "x"], message: "--xsh and --xsht are required"},
    {arguments: ["--xsh", "x", "--xsht", "y", "--case", "nope"], message: "unknown or repeated case"},
    {arguments: ["--xsh", "x", "--xsht", "y", "--case", "spawn-128", "--case", "spawn-128"], message: "unknown or repeated case"},
    {arguments: ["--xsh", "x", "--xsht", "y", "--case", "pm-help"], message: "unknown or repeated case"},
    {arguments: ["--repeats", "two"], message: "invalid int value"},
    {arguments: ["--bogus"], message: "unrecognized arguments: --bogus"},
  ] {
    let outcome = harness(ctx.xsh_bin, case.arguments)?
    assert outcome.status == 2, outcome.stderr
    assert outcome.stderr.starts_with("usage: profile_bench.xsh")
    assert case.message in outcome.stderr, outcome.stderr
  }
}

test test_failed_case_exits_one_with_the_oracle_difference { |ctx|
  let fake = fp"{ctx.temp_root}/xsh"
  fake.write("#!/bin/sh\necho wrong\n", mode: 0o755)
  let outcome = harness(ctx.xsh_bin, ["--xsh", fake.display(), "--xsht", fake.display(), "--case", "startup-trivial", "--repeats", "1"])?
  assert outcome.status == 1
  assert outcome.stderr == "measurement failed: startup-trivial: observation differs from the oracle: stdout differs\n", outcome.stderr
  assert outcome.stdout == ""
}

test test_signal_after_spawn_cleans_child { |ctx|
  let root = ctx.temp_root
  let repository = fs.cwd()?
  for second in [false, true] {
    let pidfile = fp"{root}/pid"
    pidfile.remove()
    let fake = fp"{root}/xsh"
    fake.write(f"#!/bin/sh\necho $$ > {pidfile}\nexec sleep 300\n", mode: 0o755)
    let stdout = fp"{root}/stdout"
    let stderr = fp"{root}/stderr"
    let command = process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, fp"{repository}/dev/performance/profile_bench.xsh", "--", "--xsh", fake, "--xsht", fake, "--case", "core-wc-small"],
      cwd: repository,
      env: {{XSH_MODULE_PATH: f"{repository}/dev:{repository}/core"}},
      stdout:,
      stderr:,
      timeout: 60s,
    )
    let handle = spawn command?
    defer handle.cancel(signal: "KILL", kill_after: 0ms)
    while ! pidfile.exists() or pidfile.read_text()?.trim().is_empty() {
      if let _ = process.wait_timeout([handle], 10ms)? { test.fail(stderr.read_text()?) }
    }
    let child = pidfile.read_text()?.trim() as Int
    let scratch = fp"{repository}/.work/tmp/profile-bench-{handle.pid}"
    assert scratch.exists()?
    process.kill(handle.pid, signal: "TERM")
    if second { process.kill(handle.pid, signal: "INT") }
    if let finished = process.wait_timeout([handle], 20s)? {
      assert finished.status.shell_code()? == 3, stderr.read_text()?
      if ! second { assert stderr.read_text()? == "measurement interrupted; temporary work was removed\n", stderr.read_text()? }
    } else {
      test.fail("the interrupted harness did not finish")
    }
    assert process.kill(child, signal: "0") is Err(_), f"child {child} survived"
    assert ! scratch.exists()?
  }
}
