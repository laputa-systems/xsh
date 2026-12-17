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
