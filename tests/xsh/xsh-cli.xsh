# The `xsh` command line: which words reach the script as `args`, and which
# options the runner itself still takes.

const print_arguments = r"""for arg in args {
  print ${arg}
}
"""

test test_xsh_passes_script_arguments_without_a_separator { |ctx|
  let script = test.temp_file(ctx, name: "argv-no-separator.xsh", contents: bytes.from_text(print_arguments))?
  let output = run.capture --text ${ctx.xsh_bin} $script -f needle
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "-f\nneedle\n"
  assert output.stderr == ""
}

test test_xsh_drops_a_separator_before_script_arguments { |ctx|
  let script = test.temp_file(ctx, name: "argv-with-separator.xsh", contents: bytes.from_text(print_arguments))?
  let output = run.capture --text ${ctx.xsh_bin} $script -- -f needle
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "-f\nneedle\n"
}

test test_xsh_validates_erased_record_data_before_method_calls { |ctx|
  let output = test.expect(
    ctx,
    """proc main(...argv: List[Str]) -> Result[Unit] {
  let exports: Record = {sources: {name: "demo"}}
  let sources = match exports.get("sources") {
    Ok(value) => value.require(Record)?
    Err(error) => Err(error)?
  }

  if sources.keys().len() != 0 {
    print "non-empty"
  }

  return Ok()
}
""",
    status: 0,
  )?
  assert output.stdout == "non-empty\n"
  assert output.stderr == ""
}

test test_xsh_rejects_the_removed_strict_lower_option { |ctx|
  let output = run.capture --text ${ctx.xsh_bin} --strict-lower
  assert ! output.status.exited_with(0), output.stdout
  assert "unknown xsh option '--strict-lower'" in output.stderr, output.stderr
}

test test_xsh_takes_script_arguments_after_a_leading_separator { |ctx|
  # A shebang line that ends in `--` puts the separator before the script.
  let output = run.capture --text ${ctx.xsh_bin} -- tests/fixtures/runtime/cli-args.xsh one two
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == "one\ntwo\n"
  assert output.stderr == ""
}

test test_xsh_help_describes_the_script_runner { |ctx|
  let help = run.capture --text ${ctx.xsh_bin} --help
  assert help.status.exited_with(0), help.stderr
  assert "xsh SCRIPT [ARGS...]" in help.stdout, help.stdout
  assert "--trace" not in help.stdout, help.stdout
  let short = run.capture --text ${ctx.xsh_bin} -h
  let bare = run.capture --text ${ctx.xsh_bin}
  assert short.status.exited_with(0), short.stderr
  assert bare.status.exited_with(0), bare.stderr
  assert short.stdout == help.stdout
  assert bare.stdout == help.stdout
  assert help.stderr == ""
  assert "Examples:" in help.stdout
  assert "xsh hello.xsh" in help.stdout
  assert "Maintained by Joshua Li: https://github.com/laputa-systems/xsh" in help.stdout
  assert help.stdout.split("Maintained by Joshua Li:").len() == 2
  assert help.stdout.ends_with("Procedure: https://github.com/joshuarli/usr/blob/main/dotfiles/base/.agents/instructions/owned-tools.md\n")
}

test test_xsh_rejects_tool_subcommands { |ctx|
  let output = run.capture --text ${ctx.xsh_bin} check tests/fixtures/runtime/cli-simple.xsh
  assert output.status.exited_with(2), output.stderr
  assert "use xsht for tools" in output.stderr, output.stderr
}

test test_xsh_rejects_trace_options { |ctx|
  # Every `xsht trace` option, so `xsht help trace` can say that `xsh` rejects them.
  let options = [["--trace"], ["--raw"], ["--trace-format", "jsonl"], ["--trace-file", "trace.txt"], ["--syscalls"], ["--trace-top-syscalls", "8"], ["--trace-limit", "10"]]
  for option in options {
    let output = run.capture --text ${ctx.xsh_bin} @option tests/fixtures/runtime/cli-simple.xsh
    assert output.status.exited_with(2), output.stderr
    assert "trace options moved to `xsht trace`" in output.stderr, output.stderr
  }
}

test test_xsh_exits_3_at_a_failed_assertion_and_runs_nothing_after_it { |ctx|
  let output = run.capture --text ${ctx.xsh_bin} tests/fixtures/runtime/assertion-failure.xsh
  assert output.status.exited_with(3), output.stderr
  assert output.stdout == ""
  assert "AssertionError" in output.stderr, output.stderr
  assert "1 == 2" in output.stderr, output.stderr
  assert "assertion-failure.xsh:1" in output.stderr, output.stderr
}

# Runs `source` as a script read from standard input and requires a runtime
# failure that names `fragment` instead of a panic.
proc assert_arithmetic_failure(ctx: TestContext, source: Str, fragment: Str) [process, error] {
  let output = run.capture --text ${ctx.xsh_bin} /dev/stdin < bytes.from_text(source)
  assert output.status.exited_with(3), output.stderr
  assert output.stdout == ""
  assert fragment in output.stderr, output.stderr
  assert "panicked" not in output.stderr, output.stderr
}

test test_integer_division_by_zero_is_a_structured_runtime_failure { |ctx|
  assert_arithmetic_failure(ctx, "1 / 0", "division by zero")
}

test test_integer_remainder_by_zero_is_a_structured_runtime_failure { |ctx|
  assert_arithmetic_failure(ctx, "1 % 0", "division by zero")
}

test test_signed_integer_overflow_is_a_structured_runtime_failure { |ctx|
  assert_arithmetic_failure(ctx, "9223372036854775807 + 1", "integer overflow")
}

test test_xsh_prints_its_version_and_the_source_revision_when_it_was_built_with_one { |ctx|
  let form = rx"^xsh [0-9]+\.[0-9]+\.[0-9]+( \([0-9a-f]{40}(-dirty)?\))?\n$"
  for flag in ["--version", "-V"] {
    let output = run.capture --text ${ctx.xsh_bin} $flag
    assert output.status.exited_with(0), output.stderr
    assert form.matches(output.stdout), output.stdout
    assert output.stderr == ""
  }
  let help = run.capture --text ${ctx.xsh_bin} --help
  assert help.stdout.starts_with("xsh "), help.stdout
  assert "-V, --version" in help.stdout, help.stdout
}

test test_xsh_prints_its_build_info_as_a_machine_readable_line { |ctx|
  let form = rx"^xsh [0-9]+\.[0-9]+\.[0-9]+( \([0-9a-f]{40}(-dirty)?\))? (crabc [0-9a-f]{40} sysroot [0-9a-f]{64}|libc (stock-musl|system))\n$"
  let output = run.capture --text ${ctx.xsh_bin} --build-info
  assert output.status.exited_with(0), output.stderr
  assert output.stderr == ""
  assert form.matches(output.stdout), output.stdout
  let help = run.capture --text ${ctx.xsh_bin} --help
  assert "--build-info" in help.stdout, help.stdout
}

test test_xsh_adds_the_maintainer_footer_to_its_version_on_a_terminal { |ctx|
  let help = run.text ${ctx.xsh_bin} --help
  let plain = run.text ${ctx.xsh_bin} --version
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let status = process.run(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, p"--version"], stdout: fp"{pty.name}"))?
  assert status.exited_with(0)
  # The last piece of a terminal's output can arrive after the writer has ended.
  var written = b""
  while "readable" in unix.poll_fd(pty.master, ["readable"], timeout_ms: 200)? { written = bytes.concat([written, unix.read_fd(pty.master, 8192)?]) }
  let shown = written.utf8()?.replace("\r\n", with: "\n")
  assert shown.starts_with(plain), shown
  let footer = shown.byte_slice(plain.byte_len())
  assert footer.starts_with("Maintained by Joshua Li: https://github.com/laputa-systems/xsh\n"), shown
  assert help.ends_with(footer), shown
}

test test_xsh_rejects_operands_in_standalone_modes { |ctx|
  let script = test.temp_file(ctx, name: "not-run.xsh", contents: bytes.from_text(print_arguments))?
  for flag in ["--startup", "--version", "-V", "--build-info"] {
    let output = run.capture --text ${ctx.xsh_bin} $flag $script
    assert output.status.exited_with(2), output.stderr
    assert output.stdout == ""
    assert output.stderr == f"xsh: {flag} does not take arguments\n", output.stderr
  }

  let startup = run.capture --text ${ctx.xsh_bin} --startup
  assert startup.status.exited_with(0), startup.stderr
  assert startup.stdout == ""
  assert startup.stderr == ""

  let script_output = run.capture --text ${ctx.xsh_bin} $script --startup --version
  assert script_output.status.exited_with(0), script_output.stderr
  assert script_output.stdout == "--startup\n--version\n"
  assert script_output.stderr == ""
}
