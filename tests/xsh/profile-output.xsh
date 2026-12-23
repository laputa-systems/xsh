type Output = {status: Status, stdout: Bytes, stderr: Str}
type Completeness = {dropped: Int}
type Report = {execution_status: Int, complete: Bool, completeness: Completeness}
type Site = {calls: Int}
type CappedCompleteness = {dropped: Int, omitted_path_calls: Int}
type CappedReport = {
  complete: Bool,
  completeness: CappedCompleteness,
  sites: List[Site],
}

proc profile(ctx: TestContext, root: Path, args: List[Union[Str, Path]]) -> Result[Output] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let status = process.run(process.command_argv(tool, [tool, "profile", @args], cwd: root, stdout:, stderr:))?
  Ok({status, stdout: stdout.read_bytes()?, stderr: stderr.read_text()?})
}

proc report(path: Path) -> Result[Report] {
  json.decode(path.read_text()?)?.require()
}

test test_profile_output_preserves_nonzero_workload_status { |ctx|
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/failure.xsh"
  script.write("exit 4\n")
  let path = fp"{root}/profile.json"
  let actual = profile(ctx, root, ["--json", path, script])?
  assert actual.status.exited_with(4), actual.stderr
  let observed = report(path)?
  assert observed.execution_status == 4
  assert observed.complete == (observed.completeness.dropped == 0)
}

test test_profile_output_reports_folded_flush_failure { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("/dev/full is a Linux fixture")
    return
  }
  let root = test.temp_dir(ctx)?
  let fixture = p"crates/xsht/tests/fixtures/profile/nested.xsh".resolve()?
  let actual = profile(ctx, root, ["--quiet", "--folded", "/dev/full", fixture])?
  assert actual.status.exited_with(4), actual.stderr
  assert "failed to write '/dev/full'" in actual.stderr
  assert "No space left on device" in actual.stderr
}

test test_profile_output_reports_json_write_failure_and_preserves_output { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("/dev/full is a Linux fixture")
    return
  }
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/output.xsh"
  script.write("print 42\n")
  let actual = profile(ctx, root, ["--quiet", "--json", "/dev/full", script])?
  assert actual.status.exited_with(4), actual.stderr
  assert actual.stdout == b"42\n"
  assert "failed to write '/dev/full'" in actual.stderr
  assert "No space left on device" in actual.stderr
}

test test_profile_output_quiet_preserves_workload_output_and_reports { |ctx|
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/script.xsh"
  script.write("print \"hello\"\nexit 4\n")
  let path = fp"{root}/profile.json"
  let folded = fp"{root}/profile.folded"
  let actual = profile(ctx, root, ["--quiet", "--json", path, "--folded", folded, script])?
  assert actual.status.exited_with(4), actual.stderr
  assert actual.stdout == b"hello\n"
  assert actual.stderr.is_empty(), actual.stderr
  assert report(path)?.execution_status == 4
  assert ! folded.read_text()?.is_empty()

  let rejected = profile(ctx, root, ["--quiet", "--compare", path, path])?
  assert rejected.status.exited_with(2), rejected.stderr
  assert "--quiet" in rejected.stderr
}

test test_profile_output_path_limit_preserves_execution_and_marks_report_incomplete { |ctx|
  let root = test.temp_dir(ctx)?
  let script = fp"{root}/branch.xsh"
  script.write("""pure branch(n: Int) -> Int {
  if n == 0 { 1 } else { branch(n - 1) + branch(n - 1) }
}
print branch(15)
""")
  let path = fp"{root}/profile.json"
  let actual = profile(ctx, root, ["--quiet", "--json", path, script])?
  assert actual.status.exited_with(0), actual.stderr
  assert actual.stdout == b"32768\n"
  let observed = json.decode(path.read_text()?)?.require(CappedReport)?
  assert ! observed.complete
  assert observed.completeness.omitted_path_calls == 32768
  assert observed.completeness.dropped == observed.completeness.omitted_path_calls
  var calls = 0
  for site in observed.sites { calls += site.calls }
  assert calls == 65536

  let compared = profile(ctx, root, ["--compare", path, path])?
  assert compared.status.exited_with(3), compared.stderr
}

test test_profile_output_interrupted_run_is_incomplete { |ctx|
  let root = test.temp_dir(ctx)?
  let path = fp"{root}/profile.json"
  let fixture = p"crates/xsht/tests/fixtures/profile/interrupted.xsh".resolve()?
  let actual = profile(ctx, root, ["--json", path, fixture])?
  assert ! actual.status.success, actual.stderr
  let observed = report(path)?
  assert ! observed.complete and observed.completeness.dropped > 0
}

type AccountingSite = {
  name: Str,
  calls: UInt,
  inclusive_ns: UInt,
  exclusive_ns: UInt,
  blocked_ns: UInt,
  alloc_count: UInt,
  alloc_bytes: UInt,
}
type AccountingEdge = {caller: Int, callee: Int, calls: UInt}

type OpaqueRegion = {kind: Str, overlapping: Bool, wall_ns: UInt}
type AccountingCompleteness = {
  dropped: UInt,
  omitted_path_calls: UInt,
  overhead_ns_per_hook: UInt,
  blocked_time_rule: Str,
  opaque_regions: List[OpaqueRegion],
}
type AccountingReport = {
  format: Str,
  execution_status: Int,
  critical_path_kind: Str,
  complete: Bool,
  completeness: AccountingCompleteness,
  sites: List[AccountingSite],
  edges: List[AccountingEdge],
}

proc accounting_profile(ctx: TestContext, name: Str) -> Result[AccountingReport] {
  let root = test.temp_dir(ctx)?
  let fixture = fp"crates/xsht/tests/fixtures/profile/{name}.xsh".resolve()?
  let json_path = fp"{root}/profile.json"
  let folded = fp"{root}/profile.folded"
  let actual = profile(ctx, root, ["--json", json_path, "--folded", folded, fixture])?
  assert actual.status.success, actual.stderr
  assert ! folded.read_text()?.is_empty()
  let observed = json.decode(json_path.read_text()?)?.require(AccountingReport)?
  assert observed.format == "xsht-profile/1"
  assert observed.execution_status == 0
  assert observed.critical_path_kind == "dominant-aggregate-stack"
  assert "profile: dominant aggregate stack" in actual.stdout.decode_lossy()
  assert observed.complete
  assert observed.completeness.dropped == 0
  assert observed.completeness.omitted_path_calls == 0
  assert observed.completeness.overhead_ns_per_hook > 0
  assert "overlapping" in observed.completeness.blocked_time_rule
  Ok(observed)
}

pure accounting_site(sites: List[AccountingSite], name: Str) -> AccountingSite? {
  for site in sites {
    return site when site.name == name
  }
  null
}

test test_profile_stream_lifetime_does_not_hide_consumer_work { |ctx|
  let observed = accounting_profile(ctx, "stream")?
  guard let consumer = accounting_site(observed.sites, "consumer") else {
    fail "missing consumer profile site"
  }
  # Equivalent to exclusive_ns * 2 > inclusive_ns without an overflow.
  assert consumer.exclusive_ns > consumer.inclusive_ns / 2
  assert observed.completeness.opaque_regions |> any {
    .kind == "external-stream" and .overlapping and .wall_ns > 0
  }
}

test test_profile_synchronous_external_wait_is_blocked { |ctx|
  let observed = accounting_profile(ctx, "external")?
  guard let call = accounting_site(observed.sites, "external_wait") else {
    fail "missing external_wait profile site"
  }
  # ceil(80% of inclusive_ns), with no intermediate multiplication.
  assert call.blocked_ns >= call.inclusive_ns - call.inclusive_ns / 5
  assert observed.completeness.opaque_regions |> any {
    .kind == "external-command" and ! .overlapping and .wall_ns > 0
  }
}

pure accounting_site_index(sites: List[AccountingSite], name: Str) -> Int? {
  for index in range(sites.len()) {
    return index when sites[index].name == name
  }
  null
}

test test_profile_nested_calls_reconcile { |ctx|
  let observed = accounting_profile(ctx, "nested")?
  guard let outer = accounting_site_index(observed.sites, "outer") else { fail "missing outer profile site" }
  guard let middle = accounting_site_index(observed.sites, "middle") else { fail "missing middle profile site" }
  guard let leaf = accounting_site_index(observed.sites, "leaf") else { fail "missing leaf profile site" }

  for wanted in [{caller: outer, callee: middle, calls: 3}, {caller: middle, callee: leaf, calls: 12}] {
    assert observed.edges |> any {
      .caller == wanted.caller and .callee == wanted.callee and .calls == wanted.calls
    }, f"missing edge {wanted.caller} to {wanted.callee} with {wanted.calls} calls"
  }
  let leaf_site = observed.sites[leaf]
  assert leaf_site.alloc_count > 0 and leaf_site.alloc_bytes > 0

  # These live fixture counters fit in Int; Rust keeps the full-u64 check.
  let tolerance = observed.completeness.overhead_ns_per_hook * 1000 + 2000000
  for wanted in [{index: outer, calls: 1}, {index: middle, calls: 3}, {index: leaf, calls: 12}] {
    let site = observed.sites[wanted.index]
    assert site.calls == wanted.calls
    assert site.inclusive_ns >= site.exclusive_ns
    var children = 0
    for edge in observed.edges {
      if edge.caller == wanted.index {
        assert edge.calls > 0
        assert edge.callee >= 0 and edge.callee < observed.sites.len()
        children += observed.sites[edge.callee].inclusive_ns
      }
    }
    let accounted = site.exclusive_ns + children + site.blocked_ns
    let remainder = if site.inclusive_ns >= accounted {
      site.inclusive_ns - accounted
    } else {
      accounted - site.inclusive_ns
    }
    assert remainder <= tolerance, f"{site.name}: remainder {remainder}"
  }
}
