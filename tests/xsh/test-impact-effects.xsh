type Captured = {status: Status, stdout: Str, stderr: Str}
type Impact = {selected_ids: List[Str], omitted_ids: List[Str], missed_failures: List[Str], fallback: Str?}
enum Effect { Environment, Subprocess, Glob, Ignored, Symlink }

proc invoke(ctx: TestContext, root: Path, args: List[Str], value: Str, posix: Str? = null) -> Result[Captured] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/.work/stdout"
  let err = fp"{root}/.work/stderr"
  let path = env.get_or("PATH", "/usr/bin:/bin")?
  let environment: Record = if let setting = posix {
    {PATH: path, HOME: f"{root}/.work", TMPDIR: f"{root}/.work", XSH_IMPACT_TOKEN: value, POSIXLY_CORRECT: setting}
  } else {
    {PATH: path, HOME: f"{root}/.work", TMPDIR: f"{root}/.work", XSH_IMPACT_TOKEN: value}
  }
  let command = process.command_argv(tool, [tool, "test", @args], cwd: root, env_clear: true, env: environment, stdout: out, stderr: err)
  let status = process.run(command)?
  Ok({status, stdout: out.read_text()?, stderr: err.read_text()?})
}

proc git(root: Path, args: List[Str]) {
  let out = fp"{root}/.work/git-out"
  let err = fp"{root}/.work/git-err"
  let command = process.command_argv("git", ["git", "-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", @args], cwd: root, env: {GIT_CONFIG_NOSYSTEM: "1", GIT_CONFIG_GLOBAL: "/dev/null"}, stdout: out, stderr: err)
  let status = process.run(command)?
  assert status.exited_with(0), err.read_text()?
}

proc project(ctx: TestContext, source: Str) -> Result[Path] {
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/.work".mkdir()
  fp"{root}/tests".mkdir()
  fp"{root}/data".mkdir()
  fp"{root}/.gitignore".write(".work/\nignored.txt\n")
  fp"{root}/ignored.txt".write("original\n")
  fp"{root}/data/tracked.txt".write("tracked\n", mode: 0o644)
  fp"{root}/link.txt".symlink(to: p"ignored.txt")
  fp"{root}/tests/a.xsh".write(source)
  fp"{root}/tests/b.xsh".write("test beta { |_| assert true }\n")
  git(root, ["init", "-q"])
  git(root, ["add", "."])
  git(root, ["commit", "-qm", "baseline"])
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index"], "original")?
  assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
  Ok(root)
}

proc uncertain_effect(ctx: TestContext, effect: Effect, shadow: Bool) {
  let secret = "sk_synthetic_secret_impact_784"
  let source = match effect {
    Environment => "test alpha [env, error] { |_| assert env.get_or(\"XSH_IMPACT_TOKEN\", \"missing\")?.starts_with(\"original\") }\n"
    Subprocess => "test alpha [process, error] { |_| let value = run.text cat ignored.txt; assert value.starts_with(\"original\") }\n"
    Glob => "test alpha [fs, error] { |_| let files = p\"data\".glob(\"*.txt\")?; assert files.len() == 1; assert p\"ignored.txt\".read_text()?.starts_with(\"original\") }\n"
    Symlink => "test alpha [fs, error] { |_| assert p\"link.txt\".read_text()?.starts_with(\"original\") }\n"
    Ignored => "test alpha [fs, error] { |_| assert p\"ignored.txt\".read_text()?.starts_with(\"original\") }\n"
  }
  let root = project(ctx, source)?
  fp"{root}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  if effect != Environment { fp"{root}/ignored.txt".write(f"{secret}\n") }
  let value = if effect == Environment { secret } else { "original" }
  let options = ["--affected", ".work/index", "--impact-json", ".work/impact.json", "--events-jsonl", ".work/events.jsonl", "--explain"]
  let extra = if shadow { ["--shadow"] } else { [] }
  let result = invoke(ctx, root, [@options, @extra], value)?
  let report = fp"{root}/.work/impact.json".read_text()?
  let impact = json.decode(report)?.require(Impact)?
  assert secret not in fp"{root}/.work/index".read_text()?
  assert secret not in report and secret not in fp"{root}/.work/events.jsonl".read_text()?
  assert secret not in result.stdout and secret not in result.stderr
  assert result.status.exited_with(1), result.stdout + result.stderr
  assert "tests/a.xsh::alpha" in impact.selected_ids
  assert "tests/a.xsh::alpha" not in impact.omitted_ids
  assert impact.missed_failures == []
}

test test_environment_affected { |ctx| uncertain_effect(ctx, Environment, false) }
test test_environment_shadow { |ctx| uncertain_effect(ctx, Environment, true) }
test test_subprocess_affected { |ctx| uncertain_effect(ctx, Subprocess, false) }
test test_subprocess_shadow { |ctx| uncertain_effect(ctx, Subprocess, true) }
test test_glob_and_read_affected { |ctx| uncertain_effect(ctx, Glob, false) }
test test_glob_and_read_shadow { |ctx| uncertain_effect(ctx, Glob, true) }
test test_ignored_file_affected { |ctx| uncertain_effect(ctx, Ignored, false) }
test test_ignored_file_shadow { |ctx| uncertain_effect(ctx, Ignored, true) }
test test_symlink_affected { |ctx| uncertain_effect(ctx, Symlink, false) }
test test_symlink_shadow { |ctx| uncertain_effect(ctx, Symlink, true) }

proc dynamic_module_import(ctx: TestContext, shadow: Bool) {
  let root = project(ctx, "test alpha { |_| assert true }\n")?
  fp"{root}/helper.xsh".write("##! Helper.\n## Shared type.\nexport type Number = Int\n")
  fp"{root}/plugin.xsh".write("##! Plugin.\nuse helper\n## Value.\nexport let value: helper.Number = 1\n")
  fp"{root}/tests/a.xsh".write("type Plugin = module { export let value: Int }\ntest alpha [fs, error] { |_| let plugin = module.load(p\"plugin.xsh\")?.require(Plugin)?; assert plugin.value == 1 }\n")
  fp"{root}/tests/b.xsh".write("test beta [fs, error] { |_| assert p\"helper.xsh\".read_text()?.byte_len() > 0 }\n")
  git(root, ["add", "."])
  git(root, ["commit", "-qm", "dynamic module"])
  let recorded = invoke(ctx, root, ["--record-impact", ".work/index"], "original")?
  assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
  fp"{root}/helper.xsh".write("##! Helper.\n## Shared type.\nexport type Number = Str\n")
  let extra = if shadow { ["--shadow"] } else { [] }
  let result = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/impact.json", @extra], "original")?
  let impact = json.read(fp"{root}/.work/impact.json")?.require(Impact)?
  assert result.status.exited_with(1), result.stdout + result.stderr
  assert "tests/a.xsh::alpha" in impact.selected_ids
  assert "tests/b.xsh::beta" in impact.selected_ids
  assert "tests/a.xsh::alpha" not in impact.omitted_ids
  assert impact.missed_failures == []
}

test test_dynamic_module_import_affected { |ctx| dynamic_module_import(ctx, false) }
test test_dynamic_module_import_shadow { |ctx| dynamic_module_import(ctx, true) }

proc permission_fixture(ctx: TestContext) -> Result[Path] {
  let root = project(ctx, "test alpha [fs, error] { |_| assert fs.stat(p\"data/tracked.txt\")?.mode.bit_and(0o777) == 0o644 }\n")?
  git(root, ["config", "core.fileMode", "false"])
  fp"{root}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  Ok(root)
}

proc changed_permissions(ctx: TestContext, mode: Int, shadow: Bool) {
  let root = permission_fixture(ctx)?
  let args = ["--affected", ".work/index", "--impact-json", ".work/report"]
  let control = invoke(ctx, root, args, "original")?
  assert control.status.exited_with(0), control.stdout + control.stderr
  assert json.read(fp"{root}/.work/report")?.require(Impact)?.omitted_ids == ["tests/a.xsh::alpha"]
  fp"{root}/data/tracked.txt".chmod(mode)
  let extra = if shadow { ["--shadow"] } else { [] }
  let result = invoke(ctx, root, [@args, @extra], "original")?
  assert result.status.exited_with(1), result.stdout + result.stderr
  let report = json.read(fp"{root}/.work/report")?.require(Impact)?
  assert report.selected_ids == ["tests/a.xsh::alpha", "tests/b.xsh::beta"]
  assert report.missed_failures == []
}

test test_affected_hidden_executable_bit { |ctx| changed_permissions(ctx, 0o744, false) }
test test_shadow_hidden_read_bits { |ctx| changed_permissions(ctx, 0o600, true) }

test test_input_changed_during_recording_stays_selected { |ctx|
  let root = project(ctx, "test alpha { |_| assert true }\n")?
  fp"{root}/tests/a.xsh".write(r"""
test alpha [fs, error] {
  let first = fs.stat(p"data/tracked.txt")?.mode.bit_and(0o777)
  while fs.stat(p"data/tracked.txt")?.mode.bit_and(0o777) == 0o644 { }
  assert first == 0o644
}
""")
  fp"{root}/tests/b.xsh".write(r"""
test beta [fs, process, error] {
  run sleep 0.5
  p"data/tracked.txt".chmod(0o600)
}
""")
  git(root, ["config", "core.fileMode", "false"])
  git(root, ["add", "tests"])
  git(root, ["commit", "-qm", "racing input"])
  let recorded = invoke(ctx, root, ["--jobs", "2", "--timeout", "10s", "--record-impact", ".work/index"], "original")?
  assert recorded.status.exited_with(0), recorded.stdout + recorded.stderr
  fp"{root}/tests/b.xsh".write("test beta { |_| assert true }\n")
  for extra in [[], ["--shadow"]] {
    let result = invoke(ctx, root, ["--jobs", "2", "--affected", ".work/index", "--impact-json", ".work/report", @extra], "original")?
    assert result.status.exited_with(1), result.stdout + result.stderr
    let report = json.read(fp"{root}/.work/report")?.require(Impact)?
    assert report.fallback == null
    assert "tests/a.xsh::alpha" in report.selected_ids
    assert "tests/a.xsh::alpha" not in report.omitted_ids and report.missed_failures == []
  }
}

test test_metadata_change_while_omitted { |ctx|
  let root = permission_fixture(ctx)?
  fp"{root}/tests/b.xsh".write("test beta { |_| p\"data/tracked.txt\".chmod(0o600) }\n")
  let result = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/report"], "original")?
  assert result.status.exited_with(2), result.stdout + result.stderr
  assert "workspace changed" in result.stderr, result.stderr
  assert !fp"{root}/.work/report".exists()?
}

proc cli_gnu_environment_change(ctx: TestContext, posix: Str, shadow: Bool) {
  let root = project(ctx, "test alpha { let parsed = cli.parse([\"a\", \"-v\"], {gnu: {prog: \"demo\"}, verbose: {form: \"-v --verbose\", default: false}, paths: {form: \"...FILE\"}})?; assert parsed.verbose and parsed.paths == [\"a\"] }\n")?
  fp"{root}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  let extra = if shadow { ["--shadow"] } else { [] }
  let output = invoke(ctx, root, ["--affected", ".work/index", "--impact-json", ".work/report", @extra], "original", posix)?
  let report = json.read(fp"{root}/.work/report")?.require(Impact)?
  assert output.status.exited_with(1), output.stdout + output.stderr
  assert "tests/a.xsh::alpha" in report.selected_ids
  assert "tests/a.xsh::alpha" not in report.omitted_ids
  assert report.missed_failures == []
}

test test_cli_gnu_environment_affected { |ctx| cli_gnu_environment_change(ctx, "1", false) }
test test_cli_gnu_environment_shadow { |ctx| cli_gnu_environment_change(ctx, "1", true) }
test test_cli_gnu_empty_environment_affected { |ctx| cli_gnu_environment_change(ctx, "", false) }
test test_cli_gnu_empty_environment_shadow { |ctx| cli_gnu_environment_change(ctx, "", true) }

test test_file_read_cannot_mask_filesystem_state { |ctx|
  let root = project(ctx, r"""
test capacity [fs, error] {
  let path = p"data/tracked.txt"
  assert fs.filesystem_stats(path)?.blocks_1k > 0
}
test mask [fs, error] {
  assert p"data/tracked.txt".read_text()? == "tracked\n"
  assert fs.umask()? >= 0
}
test ordinary [fs, error] {
  assert p"data/tracked.txt".read_text()? == "tracked\n"
}
""")?
  fp"{root}/tests/b.xsh".write("test beta { |_| assert 1 == 1 }\n")
  let args = ["--affected", ".work/index", "--impact-json", ".work/report"]
  for extra in [[], ["--shadow"]] {
    let output = invoke(ctx, root, [@args, @extra], "original")?
    assert output.status.exited_with(0), output.stdout + output.stderr
    let report = json.read(fp"{root}/.work/report")?.require(Impact)?
    assert report.selected_ids == ["tests/a.xsh::capacity", "tests/a.xsh::mask", "tests/b.xsh::beta"]
    assert report.omitted_ids == ["tests/a.xsh::ordinary"] and report.missed_failures == []
  }
}
