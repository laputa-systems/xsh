const bounded_lines = "BEGIN { while (n++ < 5000000) print \"y\" }"

type RunRow = {name: Str}

pure show_run_row(row: RunRow, prefix: Str) -> Str {
  f"{prefix} {row.name}"
}

test test_command_proc_args_resolve_bare_value_references {
  let rows = [{name: "alpha"}]
  let prefix = "item"
  assert show_run_row(rows[0], prefix) == "item alpha"
  assert show_run_row(rows[0], "prefix") == "prefix alpha"
}

test test_mutable_string_accumulator_uses_string_addition_in_loop { |ctx|
  let output = test.run_script(
    ctx,
    """proc main() {
  var stack = ""
  for segment in ["a", "b", "c"] {
    stack = stack + segment
  }
  print $stack
}
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """abc
"""
  assert output.stderr == ""
}

test test_reassigning_let_names_mutable_binding { |ctx|
  test.expect(
    ctx,
    """let x = 1
x = 2
""",
    status: 2,
    stderr: ["check.assign-let", "declare with `var`"],
  )?
}

test test_checker_errors_prevent_execution { |ctx|
  let output = test.expect(
    ctx,
    """print "before"
let value = "abc"
print $value.length()
""",
    status: 2,
  )?
  assert output.stdout == ""
  assert "check.unknown-method" in output.stderr
}

test test_unknown_method_on_any_receiver_is_rejected_before_execution { |ctx|
  let output = test.expect(
    ctx,
    """let value: Any = "abc"
let _ = value.length()
""",
    status: 2,
    stderr: ["check.dynamic-boundary"],
  )?
  assert output.stdout == ""
}

test test_grouped_multiline_run_invocation_executes {
  assert run.text (
    printf
    "%s %s\n"
    "grouped"
    "run"
  )? == """grouped run
"""
}

test test_run_status_can_drive_conditions {
  let seen = collect {
    yield "missing" unless run.status false

    yield "ok" when run.status true
  }

  assert seen == ["missing", "ok"]
}

test test_path_absolute_uses_current_runtime_cwd_without_existing_path {
  let cwd = fs.cwd()?
  let p = path.absolute(p"target/../target/lang-absolute-demo")?
  assert p == fp"{cwd}/target/lang-absolute-demo"
}

test test_boolean_operators_short_circuit {
  let items = [1]
  let seen = collect {
    yield "bad-and" when false and items[9] == 0

    yield "ok-or" when true or items[9] == 0

    yield "ok-and" when ! items.is_empty() and items[0] == 1
  }

  assert seen == ["ok-or", "ok-and"]
}

test test_result_unit_statements_propagate_by_default {
  time.sleep(1ms)
}

test test_script_stdout_can_emit_invalid_utf8_bytes {
  io.write_stdout_bytes(b"\xff\0a")
}

test test_run_capture_record_captures_status_stdout_and_stderr {
  let text_capture = run.capture --text sh -c "printf out; printf err >&2; exit 7"
  assert text_capture.status.exited_with(7)
  assert text_capture.stdout == "out"
  assert text_capture.stderr == "err"
  let byte_capture = run.capture --bytes sh -c "head -c 1 /dev/zero >&2; printf ok"
  assert byte_capture.stdout.len() == 2
  assert byte_capture.stderr.len() == 1
}

test test_run_text_captures_stdout_and_inherits_stderr { |ctx|
  let output = test.run_script(
    ctx,
    r"""
let out = run.text sh -c "printf out; printf err >&2" ?
print ${out}
""",
  )?

  assert output.stdout == """out
"""

  assert output.stderr == "err"
}

test test_run_forms_preserve_status_text_and_capture {
  let status = run.status false
  assert status.exited_with(1)
  let text = run.text echo hello
  assert text.trim() == "hello"
  let capture = run.capture --text printf "out"
  assert capture.status.ok
  assert capture.stdout == "out"
}

test test_dynamic_module_proc_preserves_bareword_run_arguments { |ctx|
  let root = test.temp_dir(ctx, name: "module-run-arguments")?
  let module_path = fp"{root}/package.xsh"
  module_path.write(r"""
##! Bareword run argument fixture.
## Runs representative bareword forms from a loaded module.
export proc build() [process, error] {
  run echo -a json ?
  run echo -ab json ?
  run echo -- json ?
  run echo --f json ?
  run echo "-C" "build" samu ?
  run echo --- json ?
  run echo --format json ?
  run echo apples ?
}
""")

  let output = test.run_script(
    ctx,
    f"""type Package = module {{
  export proc build() [process, error] -> Result[Unit, Error]
}}
let package = module.load(p"{module_path}")?.require(Package)?
package.build()?
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  for expected in [
    "-a json",
    "-ab json",
    "-- json",
    "--f json",
    "-C build samu",
    "--- json",
    "--format json",
    "apples",
  ] {
    assert expected in output.stdout
  }
}

test test_run_unknown_name_returns_process_error {
  env ({PATH: "/bin:/usr/bin"}) {
    let missing = try run.text command-not-builtin
    test.error_kind(missing, "not-found")
    if let Err(failure) = missing {
      assert "command-not-builtin" in failure.message
    }
  }
}

test test_spawn_identifies_the_target_when_its_interpreter_is_missing { |ctx|
  let root = test.temp_dir(ctx, name: "spawn-missing-interpreter")?
  let target = fp"{root}/script"
  target.write(f"#!{root}/missing\n", mode: 0o755)
  if let Err(failure) = process.spawn(process.command_argv(target, [target])) {
    assert failure is NotFound, f"spawn failed with {failure.message}"
    assert "script" in failure.message
  } else {
    test.fail("started a script with a missing interpreter")
  }
}

test test_run_targets_that_cannot_execute_fail_with_distinct_kinds { |ctx|
  let root = test.temp_dir(ctx, name: "run-targets")?
  let plain = fp"{root}/plain-script"
  plain.write("#!/bin/sh\nexit 0\n", mode: 0o644)

  let garbage = fp"{root}/garbage"
  garbage.write("not a native executable\n", mode: 0o755)

  let locked = fp"{root}/locked"
  locked.mkdir()
  let unreachable = fp"{locked}/tool"
  unreachable.write("#!/bin/sh\nexit 0\n", mode: 0o755)
  locked.chmod(0o000)
  defer locked.chmod(0o755)

  var cases = [{target: plain, kind: "not-executable"}, {target: garbage, kind: "exec-format"}]
  # Root searches a directory whatever its mode.
  if applet.current_euid() != 0 {
    cases += [{target: unreachable, kind: "permission-denied"}]
  }

  for {target, kind} in cases {
    test.expect(ctx, "run (Path(args[0]))\n", status: 3, stderr: [kind], args: [target])?
  }
}

test test_modules_are_not_command_namespaces { |ctx|
  test.expect(
    ctx,
    """use fs
fs read
""",
    status: 2,
    stderr: ["check.unresolved-proc-command"],
  )?
}

test test_call_splices_preserve_shared_and_constant_lists { |ctx|
  let result = test.run_script(
    ctx,
    r"""
const prepared = ["constant", "backing"]
proc pair(...words: List[Str]) -> Result[Unit] {
  print ${words[0]} ${words[1]}
  Ok()
}
let parts = ["left", "right"]
pair(@parts)?
pair(@prepared)?
pair(@parts)?
pair(@prepared)?
var order = 0
pair(@{ order = order * 10 + 1; ["first"] }, @{ order = order * 10 + 2; ["second"] })?
print $order
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """left right
constant backing
left right
constant backing
first second
12
"""
}

test test_run_splices_module_constant_lists_inside_procs { |ctx|
  let result = test.run_script(
    ctx,
    r"""
const words = ["constant", "words"]

proc show() [process, error] {
  run printf "%s %s\n" @words ?
}

show()?
run printf "%s %s\n" @words ?
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """constant words
constant words
"""
}

test test_nul_run_targets_proc_splice_and_match_diagnostics { |ctx|
  test.expect(
    ctx,
    """
proc main(args: List[Str]) -> Result[Unit] {
  run ("\0") ?
  return Ok()
}

main(args)?
""",
    status: 3,
    stderr: ["nul"],
  )?

  test.expect(
    ctx,
    """let _ = Path("bad\\0path")
""",
    status: 3,
    stderr: ["nul"],
  )?

  test.expect(
    ctx,
    """run printf ("bad\\0arg") ?
""",
    status: 3,
    stderr: ["nul"],
  )?

  let spliced = test.run_script(
    ctx,
    r"""
proc pair(...words: List[Str]) -> Result[Unit] {
  print ${words[0]} ${words[1]}
  return Ok()
}
let parts = ["left", "right"]
pair(@parts)?
""",
  )?

  {
    let {success: assertion_condition, stderr: assertion_message, ..} = spliced
    assert assertion_condition, assertion_message
  }

  assert spliced.stdout == """left right
"""

  test.expect(
    ctx,
    """let value = 1
match value {
  2 => print "two"
}
""",
    status: 3,
    stderr: ["match did not match any arm"],
  )?
}

test test_legacy_test_and_getopt_spellings_are_not_command_aliases { |ctx|
  for source in [
    """test -f file
""",
    """[ -f file ]
""",
    """[[ name == value ]]
""",
    """getopt -- --root dest
""",
  ] {
    let output = test.run_script(ctx, source)?
    {
      let assertion_condition = ! output.success
      let assertion_message = source
      assert assertion_condition, assertion_message
    }

    {
      let assertion_condition = "check.unresolved-proc-command" in output.stderr or "check.unresolved-name" in output.stderr or "parse" in output.stderr or "lex" in output.stderr
      let assertion_message = output.stderr
      assert assertion_condition, assertion_message
    }
  }
}

test test_function_tail_values_return_declared_values { |ctx|
  let output = test.run_script(
    ctx,
    r"""pure run_object_path(src: Path) -> Path { src.with_ext("o") }
proc run_wrap_tail(value: Str) [error] -> Result[Str] { Ok(f"{value}.ok") }
proc run_command_tail(value: Str) [error] -> Result[Str] {
  run_wrap_tail(value)
}

proc run_marker_tail() [error] -> Result[Str] { "proc-tail" }
proc run_choose_tail(label: Str) [error] -> Result[Str] { let _ = label; run_marker_tail()? }
error TailError = tail_error(message: Str)
pure run_result_unit_tail_error() -> Result[Unit] { Err(TailError.tail_error(message: "bad")) }
proc witness() [error] {
  let obj = run_object_path(p"main.c")

  let values = ["ok"]
    |> map { |value|
      run_command_tail(value)?
    }

  let marker_text = run_choose_tail("ignored")?
  assert marker_text == "proc-tail"
  assert obj.name() == "main.o"
  assert values[0] == "ok.ok"
  test.error_kind(run_result_unit_tail_error(), "TailError.tail_error")?
}
witness()
""",
  )?
  let {success: assertion_condition, stderr: assertion_message, ..} = output
  assert assertion_condition, assertion_message
  assert output.stdout == ""
}

test test_byte_pipeline_executes_without_shell_and_redirects_stdout { |ctx|
  let out = test.temp_path(ctx)
  run printf "%s\n" "hello" | run tr a-z A-Z > $out
  assert out.read_bytes()? == b"HELLO\n"
}

test test_acceptance_tar_gzip_pipeline_writes_archive { |ctx|
  let root = test.temp_dir(ctx, name: "tar-gzip")?
  let src = fp"{root}/src"
  let tarball = fp"{root}/archive.tar.gz"
  src.mkdir()

  fp"{src}/file.txt".write("""contents
""")

  cd (root) {
    run tar cf - src | run gzip -9 > $tarball
  }

  assert tarball.metadata()?.size > 0
}

test test_status_run_and_plain_run_bind_their_results {
  let last = run.status false
  assert last.exited_with(1)
  let bound = run sh -c "exit 7"
  assert bound.segments[0].code == 7
  assert bound.ok == false
}

test test_redirection_paths_and_fd_duplication_use_typed_boundaries { |ctx|
  let root = test.temp_dir(ctx, name: "redir")?
  let spaced = fp"{root}/space name"

  let lined = fp"""{root}/line
name"""

  let dashed = fp"{root}/-leading"
  let errlog = fp"{root}/err log"
  run printf "a" > $spaced
  run printf "b" >> $spaced
  run cat < $spaced > $lined
  run cat < $lined > $dashed
  run sh -c "printf err >&2" 2> $errlog
  run sh -c "printf more >&2" 2>> $errlog
  run true <& 0
  assert spaced.read_bytes()? == b"ab"
  assert lined.read_bytes()? == b"ab"
  assert dashed.read_bytes()? == b"ab"
  assert errlog.read_bytes()? == b"errmore"
}

test test_pipeline_status_preserves_exec_failure_and_broken_pipe_segments { |ctx|
  env ({PATH: "/bin:/usr/bin"}) {
    let status = run xsh-definitely-missing-command | run true
    assert status.segments[0].kind == "exec"
    assert status.segments[0].error_kind == "not-found"
  }

  let sink = test.temp_path(ctx)
  let broken = run awk $bounded_lines | run head -n 1 > $sink
  assert broken.segments[0].kind == "signal"

  assert sink.read_text()? == """y
"""
}

test test_status_of_a_program_that_cannot_start_is_exec_data {
  for {target, reason} in [
    {target: p"/missing/tool", reason: "executable not found"},
    {target: p"/etc/hosts", reason: "path is not an executable file"},
  ] {
    let status = run.status $target
    assert status.kind == "exec"
    assert ! status.ok and ! status.exited() and ! status.signaled()
    for outcome in [status.exit_code(), status.signal_number(), status.shell_code()] {
      match outcome {
        Err(failure) => {
          assert failure.message.starts_with("the program did not start: "), failure.message
          assert reason in failure.message, failure.message
        }
        Ok(code) => assert false, f"unexpected code {code}"
      }
    }
  }
}

test test_signaled_status_exposes_total_signal_helpers {
  let status = run sh -c "kill -TERM $$"
  assert status.signaled()
  assert status.signal_number()? > 0
}

test test_exited_with_matches_only_the_exact_exit_code {
  let signaled = run sh -c "kill -9 $$"
  assert signaled.signal_number()? == 9
  assert ! signaled.exited_with(9)
  let exited = run sh -c "exit 9"
  assert exited.exited_with(9)
  assert ! exited.exited_with(4294967305)
}

test test_large_stdout_capture_drains_and_limit_is_error {
  let out = run.bytes head -c 131072 /dev/zero
  assert out.len() == 131072
  let too_large = try run.bytes head -c 16777217 /dev/zero
  test.error_kind(too_large, "capture-limit")
}

test test_invalid_utf8_text_capture_is_a_run_error {
  let invalid = try run.text sh -c "printf '\\377'"
  test.error_kind(invalid, "invalid-utf8")
}

test test_whole_script_exit_status_and_abort_behavior { |ctx|
  let int_status = test.expect(
    ctx,
    """
proc main(value = 7) -> UInt {
  return value
}

main(@args)
""",
    status: 7,
  )?
  assert int_status.stdout == ""
  assert int_status.stderr == ""

  let abort_with_defers = test.run_script(
    ctx,
    """
defer run printf "%s\\n" top ?

proc main() -> Result[Unit] {
  defer run printf "%s\\n" proc ?
  exit 9
  return Ok()
}

main()?
""",
  )?

  {
    let assertion_actual = abort_with_defers.status
    let assertion_expected = 9
    let assertion_message = abort_with_defers.stderr
    assert assertion_actual == assertion_expected, assertion_message
  }

  assert abort_with_defers.stdout == """proc
top
"""

  assert abort_with_defers.stderr == ""

  let quiet_validation_failure = test.expect(
    ctx,
    """
print "escape"
exit 17
print "unreachable"
""",
    status: 17,
  )?
  assert quiet_validation_failure.stdout == """escape
"""
  assert quiet_validation_failure.stderr == ""
}

test test_whole_script_cli_usage_and_auto_main_errors { |ctx|
  let help = test.run_script(
    ctx,
    """
type Opts = {verbose: Bool, paths: List[Str]}

let opts: Opts = cli.parse(
  args,
  {
    verbose: {form: "-v --verbose", default: false, help: "show extra output"},
    paths: {form: "...PATH", repeated: true},
  },
)?

print \${opts.paths.len()}
""",
    ["--help"],
    {},
    b"",
    "cli-help.xsh",
  )?

  {
    let {success: assertion_condition, stderr: assertion_message, ..} = help
    assert assertion_condition, assertion_message
  }
  assert help.stderr == ""
  assert "usage: " in help.stdout
  assert "cli-help" in help.stdout
  assert "usage: command " not in help.stdout
  assert "[...PATH] [OPTIONS]" in help.stdout
  assert "-v, --verbose" in help.stdout
  assert "-h, --help" in help.stdout

  assert """
0
""" not in help.stdout

  let usage_error = test.expect(
    ctx,
    """
type Opts = {path: Str}
let opts: Opts = cli.parse(args, {path: {form: "PATH"}})?
print \${opts.path}
""",
    status: 2,
  )?
  assert usage_error.stdout == ""
  assert "missing required argument PATH" in usage_error.stderr
  assert "usage:" in usage_error.stderr
  assert "traceback" not in usage_error.stderr

  test.expect(
    ctx,
    """
error AppError = usage(message: Str)
proc main(...argv: List[Str]) [error] {
  let _ = argv
  return Err(AppError.usage(message: "bad args"))
}
""",
    status: 3,
    stderr: ["usage", "bad args"],
  )?
}

test test_explicit_zero_arg_main_runs_once { |ctx|
  let output = test.run_script(
    ctx,
    """
proc main() [error] -> Result[Unit] { print 5 }
main()?
""",
  )?

  {
    let {success: assertion_condition, stderr: assertion_message, ..} = output
    assert assertion_condition, assertion_message
  }
  assert output.stdout == """5
"""
  assert output.stderr == ""
}

test test_whole_script_run_error_diagnostics { |ctx|
  test.expect(
    ctx,
    """run false "two words" ?
""",
    status: 3,
    stderr: ["err: `false` exited 1", "cwd: ", "argv: false 'two words'"],
  )?

  let missing = test.expect(
    ctx,
    """run xsh-definitely-missing-command ?
""",
    status: 3,
    stderr: ["not-found"],
    args: [],
    env: {PATH: "/bin:/usr/bin"},
  )?
  assert "exited with status" not in missing.stderr
}

test test_pipeline_failures_and_trace_are_visible { |ctx|
  test.expect(
    ctx,
    """run false | run true ?
""",
    status: 3,
    stderr: ["pipeline segment 0", "false"],
  )?

  test.expect(
    ctx,
    """run true | run false ?
""",
    status: 3,
    stderr: ["pipeline segment 1"],
  )?

  let traced = test.run_xsht_trace(
    ctx,
    """run false | run true ?
""",
    ["--raw"],
  )?

  assert traced.status == 3
  assert "kind=pipeline.enter" in traced.stderr
  assert "kind=pipeline.segment.end" in traced.stderr
  assert "index=0" in traced.stderr
  assert "success:false" in traced.stderr

  let json_trace = test.run_xsht_trace(
    ctx,
    """run false | run true ?
""",
    ["--raw", "--trace-format", "jsonl"],
  )?

  assert json_trace.status == 3
  assert "\"kind\":\"pipeline.segment.end\"" in json_trace.stderr
  assert "\"index\":0" in json_trace.stderr
  assert "\"success\":false" in json_trace.stderr
}

test test_statement_pipeline_fails_on_any_failed_segment { |ctx|
  let late = test.expect(
    ctx,
    """run true | run false
print "after"
""",
    status: 3,
    stderr: ["pipeline segment 1 `false` exited 1"],
  )?
  assert "after" not in late.stdout

  test.expect(
    ctx,
    """run sh -c "kill -TERM $$" | run true
""",
    status: 3,
    stderr: ["pipeline segment 0 `sh` was terminated by signal"],
  )?

  let missing = test.expect(
    ctx,
    """run true | run xsh-definitely-missing-command
print "after"
""",
    status: 3,
    stderr: ["pipeline segment 1"],
  )?
  assert "after" not in missing.stdout

  let marker = test.temp_path(ctx)
  test.expect(
    ctx,
    f"""run sh -c "exit 3" | run sh -c "cat >/dev/null; echo ran > {marker}"
""",
    status: 3,
    stderr: ["pipeline segment 0 `sh` exited 3"],
  )?
  assert marker.read_text()? == "ran\n"
}

test test_pipeline_sigpipe_after_successful_downstream_exit_is_not_failure { |ctx|
  let sink = test.temp_path(ctx)
  run awk $bounded_lines | run head -n 1 | run cat > $sink
  assert sink.read_text()? == "y\n"

  let status = run awk $bounded_lines | run head -n 1 > $sink
  assert status.success
  assert status.segments[0].kind == "signal"

  test.expect(
    ctx,
    r"""run awk "BEGIN { while (n++ < 5000000) print \"y\" }" | run sh -c "head -n 1 >/dev/null; exit 4"
""",
    status: 3,
    stderr: ["pipeline segment 1 `sh` exited 4"],
  )?
}

test test_pipeline_value_position_and_accept_rules { |ctx|
  let status = run true | run false
  assert ! status.success
  assert status.segments[1].code == 1

  run.status false | run false
  run true | run --accept=[0, 1] false

  let rejected = test.expect(
    ctx,
    """run --accept=[0] true | run false
print "after"
""",
    status: 3,
    stderr: ["pipeline segment 1"],
  )?
  assert "after" not in rejected.stdout
}

test test_pipeline_capture_takes_last_stdout_and_fails_on_any_segment {
  let upper = run.text printf "%s\n" "hello" | run tr a-z A-Z
  assert upper == "HELLO\n"
  let raw = run.bytes printf "a\\377" | run cat | run cat
  assert raw == b"a\xff"
  let head = run.text awk $bounded_lines | run head -n 2
  assert head == "y\ny\n"

  let late = try run.text true | run false
  test.error_kind(late, "pipeline-failure")
  if let Err(error) = late {
    assert "pipeline segment 1 `false` exited with status 1" in error.message, error.message
  }

  let early = try run.bytes sh -c "echo lost; exit 2" | run cat
  if let Err(error) = early {
    assert "pipeline segment 0 `sh` exited with status 2" in error.message, error.message
  } else {
    test.fail("expected a pipeline failure")
  }

  let invalid = try run.text printf "\\377" | run cat
  test.error_kind(invalid, "invalid-utf8")
  let too_large = try run.bytes head -c 16777217 /dev/zero | run cat
  test.error_kind(too_large, "capture-limit")
  let accepted = run.text true | run --accept=[0, 1] sh -c "echo kept; exit 1"
  assert accepted == "kept\n"
}

test test_pipeline_capture_record_merges_stderr_and_reports_status {
  let record = run.capture --text sh -c "echo out0; echo err0 >&2" | run sh -c "cat; echo err1 >&2; exit 3"
  assert record.stdout == "out0\n"
  assert "err0\n" in record.stderr
  assert "err1\n" in record.stderr
  assert ! record.status.success
  assert record.status.segments[1].code == 3

  let raw_record = run.capture --bytes printf "x" | run cat
  assert raw_record.stdout == b"x"
  assert raw_record.stderr == b""
  assert raw_record.status.success
}

test test_pipeline_capture_form_is_chosen_by_the_head_segment { |ctx|
  let cases = [
    "let x = run.stream --text printf a | run cat",
    "let x = run printf a | run.text cat",
    "let x = run.text printf a | run.status cat",
  ]
  for source in cases {
    test.expect(ctx, source, status: 2, stderr: ["check.pipeline-capture"])?
  }
}

test test_run_trace_reports_redirection_method_and_env_details { |ctx|
  let redirection = test.run_xsht_trace(
    ctx,
    f"""
let missing = Path("{{missing}}")
run cat < (missing) ?
""",
    ["--trace", "--raw"],
  )?

  assert redirection.status == 3
  assert "kind=redirection.setup" in redirection.stderr
  assert "error={kind:b\"redirection\"" in redirection.stderr

  let method_trace = test.run_xsht_trace(
    ctx,
    """let demo_path = Path("demo.txt")
print \${demo_path.display()}
""",
    ["--trace", "--raw", "--trace-format", "jsonl"],
  )?

  {
    let {success: assertion_condition, stderr: assertion_message, ..} = method_trace
    assert assertion_condition, assertion_message
  }
  assert "\"kind\":\"method.call\"" in method_trace.stderr
  assert "\"kind\":\"method.result\"" in method_trace.stderr
  assert "\"api_id\":\"method.Path.display\"" in method_trace.stderr
  assert "\"api_id\":\"core.print\"" in method_trace.stderr

  let env_trace = test.run_xsht_trace(
    ctx,
    """run XSH_STAGE3_TRACE=value sh -c "true" ?
""",
    ["--raw"],
  )?

  {
    let {success: assertion_condition, stderr: assertion_message, ..} = env_trace
    assert assertion_condition, assertion_message
  }
  assert "env={b\"XSH_STAGE3_TRACE\":b\"value\"}" in env_trace.stderr

  let cd_error = test.run_xsht_trace(
    ctx,
    """
let before = run.text pwd ?
cd (p"tests") {
  let xs = ["x"]
  let bad = xs[1]
} ?
""",
    ["--trace", "--raw"],
  )?

  assert cd_error.status == 3
  assert "kind=cwd.enter" in cd_error.stderr
  assert "kind=cwd.exit" in cd_error.stderr
  assert "index-out-of-range" in cd_error.stderr
}

test test_trace_output_covers_baseline_event_kinds { |ctx|
  let success = test.run_xsht_trace(
    ctx,
    """
let _term = process.signal("TERM")?

pure decorate(value: Str) -> Str {
  return value
}

proc say(value: Str) -> Result[Unit] {
  let rendered = decorate(value)
  print \${rendered}
  return Ok()
}

proc main(args: List[Str]) -> Result[Unit] {
  say("traced")?
  cd (p"tests") {
    run true ?
  } ?
  return Ok()
}

main(args)?
""",
    ["--trace", "--raw"],
  )?

  {
    let {success: assertion_condition, stderr: assertion_message, ..} = success
    assert assertion_condition, assertion_message
  }

  for kind in [
    "kind=script.enter",
    "kind=script.exit",
    "kind=proc.enter",
    "kind=proc.exit",
    "kind=pure.enter",
    "kind=pure.exit",
    "kind=core.call",
    "kind=core.result",
    "kind=module.call",
    "kind=module.result",
    "kind=run.start",
    "kind=run.end",
    "kind=cwd.enter",
    "kind=cwd.exit",
  ] {
    assert kind in success.stderr
  }

  let runtime_error = test.run_xsht_trace(
    ctx,
    """
proc main(args: List[Str]) -> Result[Unit] {
  let values = ["only"]
  let missing = values[1]
  return Ok()
}

main(args)?
""",
    ["--trace", "--raw"],
  )?

  assert runtime_error.status == 3
  assert "kind=runtime.error" in runtime_error.stderr
  assert "index-out-of-range" in runtime_error.stderr
}

test test_run_fixture_behaviors { |ctx|
  assert run.text printf "%s\n" "hello world"? == """hello world
"""

  test.expect(
    ctx,
    """run false
""",
    status: 3,
    stderr: ["err: `false` exited 1"],
  )?
  let status = run.status false
  assert status.exited_with(1)
  let text = run.text printf "%s" "hello"
  assert text == "hello"
  let raw = run.bytes head -c 1 /dev/zero
  assert raw == b"\0"
}

test test_signaled_status_exit_code_is_structured_error { |ctx|
  test.expect(
    ctx,
    """let status = run sh -c "kill -TERM $$"
let _ = status.exit_code()?
""",
    status: 3,
    stderr: ["status-kind"],
  )?
}

test test_nested_traceback_includes_user_procs_and_pure_functions { |ctx|
  test.expect(
    ctx,
    """
pure leaf() -> Result[Unit] {
  let _ = Path.parse_bytes(b"bad\\0path")?
  return Ok()
}
pure middle() -> Result[Unit] {
  let _ = leaf()?
  return Ok()
}

proc outer() -> Result[Unit] {
  let _ = middle()?
  return Ok()
}

proc main(args: List[Str]) -> Result[Unit] {
  outer()?
  return Ok()
}

main(args)?
""",
    status: 3,
    stderr: ["call path:", "proc main", "proc outer", "pure middle", "pure leaf", "nul-path"],
  )?
}

test test_foundation_literals_defers_streams_and_builders { |ctx|
  let root = test.temp_dir(ctx, name: "foundation")?
  let marker = fp"{root}/marker"
  defer marker.write("cleaned")
  let file = fp"{root}/note.txt"
  file.write("""alpha
beta
""")
  let content = file.read_text()?
  let mode = 0o755
  let label = f"mode {mode}"
  let raw_lines = try run.stream --text printf "%s\n" alpha beta gamma
  let lines = raw_lines
    |> drop(1)
    |> take(1)
  let total = [1, 2, 3] |> sum
  let unique = [1, 1, 2, 3] |> unique-by .
  let command = process.command_argv("echo", ["echo", "ok"], timeout: 2s)
  assert process.run(command)?.exited_with(0)
  assert mode == 493
  assert "493" in label
  assert lines[0] == "beta"
  assert total == 6
  assert unique[2] == 3
  assert content == """alpha
beta
"""
}

test test_run_timeout_error { |ctx|
  test.expect(
    ctx,
    """let _ = run --timeout=10ms sh -c "sleep 1" ?
""",
    status: 3,
    stderr: ["timeout"],
  )?
}

test test_value_position_run_timeout_propagates { |ctx|
  let binding = test.expect(
    ctx,
    """let r = run --timeout=100ms sleep 5
let q = r
print "after"
""",
    status: 3,
    stderr: ["timeout: process timed out", "1:9"],
  )?
  assert "after" not in binding.stdout
  assert "no longer matches" not in binding.stderr, binding.stderr

  let looped = test.expect(
    ctx,
    """for attempt in [1, 2] {
  let r = run.status --timeout=100ms sleep 5
  print f"attempt {attempt} {r.success}"
}
""",
    status: 3,
    stderr: ["timeout: process timed out"],
  )?
  assert "attempt" not in looped.stdout

  test.expect(
    ctx,
    """let s = run --timeout=100ms sleep 5 | run cat
print "after"
""",
    status: 3,
    stderr: ["timeout: process pipeline timed out"],
  )?

  test.expect(
    ctx,
    """proc settle() [process] -> Bool {
  let s = run --timeout=1s true
  s.success
}
""",
    status: 2,
    stderr: ["err[check.effect-violation]", "process timeout requires the `error` effect"],
  )?
}

proc timed_out(limit: Duration) [process] -> Bool {
  let captured = try run --timeout=limit sleep 5
  captured is Err(_)
}

test test_value_position_run_timeout_yields_status_or_captured_error {
  let status = run --timeout=5s sh -c "exit 3"
  assert status.exited_with(3)
  for code in [0, 4] {
    let looped = run.status --timeout=5s sh -c "exit $code"
    assert looped.exited_with(code)
  }

  let captured = try run --timeout=100ms sleep 5
  if let Err(error) = captured {
    assert error is ProcessError.Timeout, error.message
  } else {
    test.fail("expected a timeout")
  }
  let finished = try run.status --timeout=5s sh -c "exit 3"
  if let Ok(completed) = finished {
    assert completed.exited_with(3)
  } else {
    test.fail("a command that finishes in time is Ok")
  }
  let piped = try run --timeout=100ms sleep 5 | run cat
  assert piped is Err(_)
  let rejected = try run --accept=[0] sh -c "exit 3"
  test.error_kind(rejected, "unexpected-exit")
  assert timed_out(100ms)
}

test test_value_position_redirect_failure_propagates { |ctx|
  let binding = test.expect(
    ctx,
    """let r = run true > /nonexistent/dir/x
let q = r
print "after"
""",
    status: 3,
    stderr: ["redirection:", "1:9"],
  )?
  assert "after" not in binding.stdout
  assert "no longer matches" not in binding.stderr, binding.stderr

  for source in [
    "let r = run.status true > /nonexistent/dir/x\nlet q = r\nprint \"after\"\n",
    "let r = run true | run cat > /nonexistent/dir/x\nlet q = r\nprint \"after\"\n",
    "let r = run cat < /nonexistent/x\nlet q = r\nprint \"after\"\n",
  ] {
    let failed = test.expect(ctx, source, status: 3, stderr: ["redirection:"])?
    assert "after" not in failed.stdout
    assert "no longer matches" not in failed.stderr, failed.stderr
  }

  for source in [
    "proc f() [process] -> Bool {\n  let r = run true > /nonexistent/dir/x\n  r.success\n}\n",
    "proc f() [process] -> Bool {\n  let r = run true | run cat > /dev/null\n  r.success\n}\n",
    "proc f() [process] {\n  run.status true > /dev/null\n}\n",
  ] {
    let rejected = test.expect(
      ctx,
      source,
      status: 2,
      stderr: ["err[check.effect-violation]", "a status form's redirection requires the `error` effect"],
    )?
    assert rejected.stderr.split("err[").len() == 2, rejected.stderr
  }
}

test test_descriptor_duplication_is_a_fallible_redirection { |ctx|
  # Duplicating a standard descriptor fails when xsh started with it closed.
  let script = test.temp_file(
    ctx,
    name: "dup.xsh",
    contents: b"let r = try run.status true >&2\nif let Err(e) = r { print \"Err\" } else { print \"Ok\" }\n",
  )?
  let open = run.text ${ctx.xsh_bin} $script
  assert open == "Ok\n", open
  let closed = run.text sh -c "exec \"$0\" \"$1\" 2>&-" ${ctx.xsh_bin} $script
  assert closed == "Err\n", closed

  for source in [
    "proc f() [process] -> Bool {\n  let r = run true >&2\n  r.success\n}\n",
    "proc f() [process] -> Bool {\n  let r = run true >&9\n  r.success\n}\n",
  ] {
    let rejected = test.expect(
      ctx,
      source,
      status: 2,
      stderr: ["a status form's redirection requires the `error` effect"],
    )?
    assert rejected.stderr.split("err[").len() == 2, rejected.stderr
  }
}

test test_descriptor_duplication_in_an_inferred_proc { |ctx|
  let statement = """  run sh -c "echo plain-err" >&2
  run cat <&0"""
  let status = """  let sent = run.status sh -c "echo status-err; exit 7" >&2
  assert sent.exited_with(7)
  let read = run.status cat <&0
  assert read.success"""
  let text = r"""  let sent = run.text sh -c "echo text-err" >&2
  assert sent == ""
  let read = run.text cat <&0
  assert read == "in\n"
"""
  let cases = [
    {body: statement, stdout: "in\n11\n", stderr: "plain-err\n"},
    {body: status, stdout: "in\n11\n", stderr: "status-err\n"},
    {body: text, stdout: "11\n", stderr: "text-err\n"},
  ]
  for suffix in [": Int", ""] {
    for row in cases {
      let source = f"""proc use_descriptors(value{suffix}) [process, error] {{
{row.body}
  value
}}
let answer = use_descriptors(11)?
print $answer
"""
      let result = test.expect(ctx, source, status: 0, stdin: b"in\n", stdout: ["11"], stderr: [row.stderr])?
      assert result.stdout == row.stdout, result.stdout
      assert result.stderr == row.stderr, result.stderr
    }
  }
}

proc redirected_success(target: Path) [process, error] -> Bool {
  let status = run true > $target
  status.success
}

test test_value_position_redirect_yields_status_or_captured_error {
  let status = run.status sh -c "exit 3" > /dev/null
  assert status.exited_with(3)
  assert redirected_success(fp"/dev/null")

  let missing = try run true > /nonexistent/dir/x
  test.error_kind(missing, "redirection")
  let piped = try run true | run cat > /nonexistent/dir/x
  test.error_kind(piped, "redirection")
  let unread = try run cat < /nonexistent/x
  test.error_kind(unread, "redirection")
  let opened = try run.status sh -c "exit 3" > /dev/null
  if let Ok(completed) = opened {
    assert completed.exited_with(3)
  } else {
    test.fail("a redirection that opens is Ok")
  }
}

test test_run_timeout_with_accept_and_composition { |ctx|
  test.expect(
    ctx,
    """let r = run --timeout=100ms --accept=[0, 1] sleep 5
let q = r
print "after"
""",
    status: 3,
    stderr: ["timeout: process timed out"],
  )?
  test.expect(
    ctx,
    """proc f() [process] -> Bool {
  let s = run true | run --timeout=1s true
  s.success
}
""",
    status: 2,
    stderr: ["err[check.effect-violation]", "a status form's process timeout requires the `error` effect"],
  )?
  test.expect(
    ctx,
    """let v = [1, 2] |> par-map(jobs: 2) { |i| let s = run --timeout=100ms sleep 5; s } |> collect()
print f"after {v.len()}"
""",
    status: 3,
    stderr: ["timeout: process timed out"],
  )?
  test.expect(
    ctx,
    """let r = within 2s { let s = run --timeout=100ms sleep 5; s }
print "after"
""",
    status: 3,
    stderr: ["timeout: process timed out"],
  )?
  let returned = test.expect(
    ctx,
    """proc f() [process, error] -> Status {
  let s = run --timeout=100ms sleep 5
  s
}
let s = f()
print f"after {s.success}"
""",
    status: 3,
    stderr: ["timeout: process timed out", "proc f"],
  )?
  assert "after" not in returned.stdout
}

proc settled_status(code: Int) [process, error] -> Status {
  let status = run --timeout=5s sh -c "exit $code"
  status
}

test test_run_timeout_captured_in_composition {
  let accepted = run --timeout=5s --accept=[3] sh -c "exit 3"
  assert accepted.exited_with(3)
  let both = try run --timeout=100ms --accept=[0, 1] sleep 5
  if let Err(error) = both {
    assert error is ProcessError.Timeout, error.message
  } else {
    test.fail("expected a timeout")
  }
  let both_ok = try run --timeout=5s --accept=[0, 3] sh -c "exit 3"
  if let Ok(completed) = both_ok {
    assert completed.exited_with(3)
  } else {
    test.fail("an accepted exit within the timeout is Ok")
  }

  # A missing executable is a failed Status, not a ProcessError.
  let missing = try run --timeout=1s /nonexistent/bin
  if let Ok(completed) = missing {
    assert ! completed.success
  } else {
    test.fail("a missing executable is Ok with a failed Status")
  }

  let text = try run.text --timeout=100ms sleep 5 | run cat
  if let Err(error) = text {
    assert error is ProcessError.Timeout, error.message
  } else {
    test.fail("expected a timeout")
  }

  let mapped = [1, 2] |> par-map(jobs: 2) { |_| try run --timeout=100ms sleep 5 } |> collect()
  for item in mapped {
    assert item is Err(_)
  }
  let retried = retry [0ms] { let s = run --timeout=100ms sleep 5; s }
  assert retried is Err(_)
  let bounded = within 100ms { let s = run --timeout=5s sleep 5; s }
  assert bounded is Err(_)

  assert settled_status(3).exited_with(3)
}

proc run_capture_match_assignments(ok_cmd: Str) [process] -> Str {
  var text = ""
  var size = 0
  var stdout = ""
  var failure = ""
  match try run.text printf "%s " $ok_cmd {
    Ok(body) => text = body.trim()
    Err(err) => text = f"text failed: {err.message}"
  }

  if let Ok(body) = try run.bytes printf "%s" $ok_cmd {
    size = body.len()
  }

  if let Ok(captured) = try run.capture --text printf "%s " $ok_cmd {
    stdout = captured.stdout.trim()
  }

  match try run.text sh -c "exit 3" {
    Ok(body) => failure = body.trim()
    Err(err) => failure = f"failed {err.message != ""}"
  }

  let label = if let Ok(body) = try run.text printf " %s " $ok_cmd { body.trim() } else { "none" }
  f"{text}|{size}|{stdout}|{failure}|{label}"
}

proc run_capture_propagated_method(value: Str) [process, error] -> Result[Str] {
  let body = run.text printf "%s " $value
  body.trim()
}

test test_run_capture_match_arm_bindings_keep_capture_types {
  assert run_capture_match_assignments("hi") == "hi|2|hi|failed true|hi"
  assert run_capture_propagated_method("ok")? == "ok"
}

test test_script_output_keeps_its_order_around_inheriting_children { |ctx|
  let root = test.temp_dir(ctx, name: "output-order")?
  let script = fp"{root}/order.xsh"
  script.write(r"""print "a"
run echo b
print "c"
let _ = run.status echo d
eprint "e"
run sh -c "echo f >&2"
print "g"
run echo h | run cat
let child = spawn run sh -c "sleep 0.1; echo j" ?
print "i"
let _ = wait child ?
let k = run.text echo k ?
print ${k.trim()}
""")
  let stdout = fp"{root}/stdout.txt"
  let stderr = fp"{root}/stderr.txt"
  run "xsh" $script > $stdout 2> $stderr
  assert stdout.read_text()? == "a\nb\nc\nd\ng\nh\ni\nj\nk\n"
  assert stderr.read_text()? == "e\nf\n"
}

test test_tracebacks_locate_the_failing_command_and_current_call_path { |ctx|
  let failed_run = test.expect(
    ctx,
    r"""proc backup(dest: Path) [process, error] {
  print "before"
  run sh -c "exit 4" $dest
}
backup(p"/nonexistent/out.tgz")?
""",
    status: 3,
    stderr: ["err: `sh` exited 4"],
  )?
  assert "runtime traceback" not in failed_run.stderr, failed_run.stderr
  assert "operation:" not in failed_run.stderr, failed_run.stderr
  assert "pipeline segment" not in failed_run.stderr, failed_run.stderr
  assert ":3:3-" in failed_run.stderr, failed_run.stderr

  let pipeline = test.run_script(
    ctx,
    """run false | run true ?
""",
  )?
  assert "err: pipeline segment 0 `false` exited 1" in pipeline.stderr, pipeline.stderr

  let stale = test.expect(
    ctx,
    r"""stream numbers() -> Stream[Int] {
  yield 1
  yield 2
}
proc reads(file: Path) [fs, error] -> Result[Str] {
  file.read_text()?
}
for _ in numbers() {
  let _ = reads(p"/nonexistent/traceback.txt")?
}
""",
    status: 3,
    stderr: ["proc reads"],
  )?
  assert "numbers" not in stale.stderr, stale.stderr
  assert "fs-read: /nonexistent/traceback.txt: " in stale.stderr, stale.stderr
}

test test_filesystem_errors_name_their_paths { |ctx|
  # A path under a regular file fails for every user; root could create
  # a missing top-level directory such as /nonexistent.
  let blocker = fp"{ctx.temp_root}/blocker"
  blocker.write("x")
  let missing = fp"{blocker}/xsh-missing-dir"
  if let Err(error) = missing.metadata() {
    assert missing.display() in error.message, error.message
  } else {
    test.fail("expected a filesystem failure")
  }

  for failure in [
    fp"{missing}/child".mkdir(),
    fp"{missing}/file.txt".write("x"),
    fp"{missing}/a".copy(to: fp"{missing}/b"),
  ] {
    if let Err(error) = failure {
      assert missing.display() in error.message, error.message
    } else {
      test.fail("expected a filesystem failure")
    }
  }
}

test test_run_keeps_numeric_prefixes_in_bare_paths { |ctx|
  let output = test.expect(
    ctx,
    r"""let paths = run.text printf "%s\n" /tmp/0o/0otmp /tmp/0xtmp /tmp/0btmp ?
print ${paths.trim()}
print f"{run.text printf %s /tmp/0otmp ?}"
let octal = 0o17
print $octal
""",
    status: 0,
  )?
  assert output.stdout == "/tmp/0o/0otmp\n/tmp/0xtmp\n/tmp/0btmp\n/tmp/0otmp\n15\n"
  for source in ["let quotient = 1/0otmp\n", "print f\"{1/0o9}\"\n"] {
    let numeric = test.expect(ctx, source, status: 2, stderr: ["invalid octal integer literal"])?
    assert numeric.stdout == ""
  }
}

test test_run_accepts_relative_command_paths { |ctx|
  let tool = fp"{ctx.temp_root}/tool"
  tool.write("#!/bin/sh\necho ran\n", mode: 0o755)
  let output = test.expect(
    ctx,
    r"""cd (ROOT) {
  run ./tool
  let out = run.text ./tool ?
  print ${out.trim()}
}
""".replace("ROOT", with: f"p\"{ctx.temp_root}\""),
    status: 0,
  )?
  assert output.stdout == "ran\nran\n"
}

proc tail_capture() -> Result[Str] {
  run.text printf "%s" tail
}

test test_tail_run_text_supplies_the_proc_value {
  assert tail_capture()? == "tail"
}

test test_inherited_run_returns_when_the_child_exits {
  var inherited = 0
  var captured = 0
  for _ in range(64) {
    let started = time.monotonic()?
    run true
    let between = time.monotonic()?
    let _ = run.text true
    let finished = time.monotonic()?
    inherited += between - started
    captured += finished - between
  }
  assert inherited < 3 * captured, f"inherited {inherited}ns, captured {captured}ns"
}

test test_inherited_pipeline_returns_when_its_children_exit {
  var piped = 0
  var captured = 0
  for _ in range(32) {
    let started = time.monotonic()?
    run true | run true
    let between = time.monotonic()?
    let _ = run.text true
    let _ = run.text true
    let finished = time.monotonic()?
    piped += between - started
    captured += finished - between
  }
  assert piped < 3 * captured, f"piped {piped}ns, captured {captured}ns"
}
