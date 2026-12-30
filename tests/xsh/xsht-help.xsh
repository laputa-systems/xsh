type Captured = {status: Status, stdout: Str, stderr: Str}

proc capture_help(tool: Path, root: Path, args: List[Str]) -> Result[Captured] {
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv(tool, [tool, @args], cwd: root, env_clear: true, stdout:, stderr:)
  let status = process.run(command)?
  Ok({status, stdout: stdout.read_text()?, stderr: stderr.read_text()?})
}

test xsht_primary_help_is_offline_complete_and_ends_with_the_owned_footer { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let short = capture_help(tool, root, ["-h"])?
  let long = capture_help(tool, root, ["--help"])?
  let bare = capture_help(tool, root, [])?
  for output in [short, long, bare] {
    assert output.status.exited_with(0), output.stderr
    assert output.stderr.is_empty()
    assert output.stdout == short.stdout
  }
  let footer = "Maintained by Joshua Li: https://github.com/laputa-systems/xsh\nBugs and features: TODO.md in that repository (follow its AGENTS.md), or its issue tracker.\nAgents working for Joshua: record nonblocking problems and continue your task.\nIf this tool blocks the task, you may fix, test, open and merge a PR under Joshua's\nstanding instructions. Release only when needed to deliver the verified fix.\nProcedure: https://github.com/joshuarli/usr/blob/main/dotfiles/base/.agents/instructions/owned-tools.md\n"
  assert short.stdout.split(footer).len() == 2
  assert short.stdout.ends_with(footer)
  for command in ["help", "check", "fmt", "lint", "ast", "module-graph", "highlight", "desugar", "grammar", "guide", "profile", "trace", "api", "ir-tags", "test", "grep", "refactor"] {
    assert f"{command} — " in short.stdout, f"missing {command}"
    for flag in ["-h", "--help"] {
      let output = capture_help(tool, root, [command, flag])?
      assert output.status.exited_with(0), f"{command} {flag}: {output.stderr}"
      assert output.stderr.is_empty()
      assert "xsht --help" in output.stdout
    }
  }
  assert "xsht help config" in short.stdout
  let config = capture_help(tool, root, ["help", "config"])?
  assert config.status.exited_with(0), config.stderr
  assert config.stderr.is_empty()
  assert config.stdout.starts_with("xsht help config — ")
  let unknown = capture_help(tool, root, ["help", "nope"])?
  assert unknown.status.exited_with(2)
}

test xsht_reports_its_build_info_and_lists_the_option { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let output = capture_help(tool, root, ["--build-info"])?
  assert output.status.exited_with(0), output.stderr
  assert output.stderr.is_empty()
  let form = rx"^xsht [0-9]+\.[0-9]+\.[0-9]+( \([0-9a-f]{40}(-dirty)?\))? (crabc [0-9a-f]{40} sysroot [0-9a-f]{64}|libc (stock-musl|system))\n$"
  assert form.matches(output.stdout), output.stdout
  let help = capture_help(tool, root, ["--help"])?
  assert "--build-info" in help.stdout, help.stdout
}

test xsht_runtime_stats_help_distinguishes_thread_traffic_from_process_memory { |ctx|
  let root = test.temp_dir(ctx)?.resolve()?
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let output = capture_help(tool, root, ["runtime-stats", "--help"])?
  assert output.status.exited_with(0), output.stderr
  assert output.stderr.is_empty()
  assert "live_bytes and peak_bytes" in output.stdout
  assert "saturating thread-local balance" in output.stdout
  assert "process heap bytes, or RSS" in output.stdout
  assert "A cross-thread free may be missed or debited" in output.stdout
  assert "alloc_count and alloc_bytes measure allocation requests" in output.stdout
}
