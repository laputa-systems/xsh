type FifoRoute = {name: Str, body: Str}

const FIFO_ROUTES: List[FifoRoute] = [
  {name: "run input", body: "run cat < $fifo"},
  {name: "run.text input", body: "run.text cat < $fifo"},
  {name: "run.capture input", body: "run.capture --text cat < $fifo"},
  {name: "run.stream input", body: "run.stream --text cat < $fifo |> count()"},
  {name: "pipeline input", body: "run cat < $fifo | run cat"},
  {name: "captured pipeline input", body: "run.text cat < $fifo | run cat"},
  {name: "spawn input", body: "spawn run cat < $fifo"},
  {name: "process.run input", body: "process.run(process.command_argv(\"cat\", [\"cat\"], stdin: fifo))"},
  {name: "process.spawn input", body: "process.spawn(process.command_argv(\"cat\", [\"cat\"], stdin: fifo))"},
  {name: "time.measure input", body: "time.measure(process.command_argv(\"cat\", [\"cat\"], stdin: fifo))"},
  {name: "unix.exec input", body: "unix.exec(process.command_argv(\"cat\", [\"cat\"], stdin: fifo))"},
  {name: "run output", body: "run echo hi > $fifo"},
  {name: "run append", body: "run echo hi >> $fifo"},
  {name: "run stderr", body: "run echo hi 2> $fifo"},
  {name: "run stderr after a duplicate", body: "run echo hi >& 2 2> $fifo"},
  {name: "run.text stderr", body: "run.text echo hi 2> $fifo"},
  {name: "run.stream stderr", body: "run.stream --text echo hi 2> $fifo |> count()"},
  {name: "pipeline output", body: "run echo hi | run cat > $fifo"},
  {name: "captured pipeline stderr", body: "run.text echo hi | run cat 2> $fifo"},
  {name: "process.run output", body: "process.run(process.command_argv(\"echo\", [\"echo\"], stdout: fifo))"},
  {name: "process.spawn output", body: "process.spawn(process.command_argv(\"echo\", [\"echo\"], stdout: fifo))"},
  {name: "time.measure output", body: "time.measure(process.command_argv(\"echo\", [\"echo\"], stdout: fifo))"},
  {name: "unix.exec output", body: "unix.exec(process.command_argv(\"echo\", [\"echo\"], stdout: fifo))"},
]

test test_process_module {
  let current_pid = process.current_pid()?
  assert current_pid > 0
  assert process.list()? |> any .pid == current_pid, "process list should contain current pid"
  assert (process.list()?
    |> where .pid > 0 and .parent_pid >= 0 and .argv0 != "" and .uid >= 0 and .start_time.count_chars() == 20 and .start_time_ms > 0 and .runtime_seconds >= 0
    |> count()) > 0, "process list should contain typed fields"
  assert process.threads(current_pid)? |> any .owner_pid == current_pid, "process threads should accept a pid"
  assert (process.threads()?
    |> where .pid > 0 and .owner_pid > 0 and .thread_id > 0 and .parent_pid >= 0 and .argv0 != "" and .uid >= 0 and .start_time.count_chars() == 20 and .start_time_ms > 0 and .runtime_seconds >= 0
    |> count()) > 0, "process threads should contain typed fields"
  let stats = process.stats(current_pid)?
  assert stats.rss_kb >= 0
  assert stats.vsz_kb >= 0
  assert process.list()? |> any .pid > 0, "process list should contain entries"
  assert process.which("sh")?.display() != ""
  assert (process.port(9)? |> count()) >= 0
  assert (process.ports()? |> count()) >= 0
  assert (process.ports(current_pid)? |> count()) >= 0
  assert process.signal("TERM")?.name == "TERM"
  assert process.argv_words("cmd 'two words'")? == ["cmd", "two words"]
  let command = process.command_argv("sh", ["sh", "-c", "exit 7"])
  let status = process.run(command)?
  assert status.exited_with(7)

  let ok_command = process.command_argv("true", ["true"])

  assert process.run(ok_command)?.exited_with(0)
  let sleeper = process.command_argv("sh", ["sh", "-c", "sleep 5"])
  let child = process.spawn(sleeper)?
  assert child.pid > 0
  process.kill(child.pid, signal: "TERM")
  let any_handle = spawn run true ?
  let any = process.wait_any([any_handle])?
  assert any.index == 0
  assert any.pid > 0
  assert any.status.exited_with(0)
  let ready_one = spawn run true ?
  let ready_two = spawn run true ?
  let ready = process.wait_ready([ready_one, ready_two])?
  assert ready.len() >= 1
  assert ready[0].status.exited_with(0)
  let handle = spawn run sh -c "sleep 5" ?
  handle.cancel(signal: "TERM", kill_after: 10ms)
}

test test_process_stats_linux_and_macos {
  guard system.uname()?.sysname in ["Linux", "Darwin"] else {
    test.skip("requires Linux procfs or macOS proc_pidinfo")
    return
  }

  let stats = process.stats(process.current_pid()?)?
  assert stats.rss_kb >= 0
  assert stats.vsz_kb > 0

  # The largest accepted PID is above the Linux and macOS PID allocation limits.
  let missing = process.stats(2147483647)
  test.error_kind(missing, "process-missing")
  match missing {
    Ok(_) => assert false, "expected a missing-process error"
    Err(failure) => assert failure.message == "process does not exist"
  }
  test.error_kind(process.stats(0), "pid-range")
  test.error_kind(process.stats(2147483648), "pid-range")
}

test test_process_command_argv_requires_argv0 { |ctx|
  test.expect(
    ctx,
    """let command = process.command_argv("echo", [])
""",
    status: 2,
    stderr: ["check.process-argv-empty"],
  )?
}

# Busybox, Alpine's /bin/sh, selects its applet from argv[0], so the probe is xsh reading its own argv[0] from the process table.
proc argv0_probe(ctx: TestContext) [fs, error] -> Result[Path] {
  test.temp_file(ctx, name: "argv0-probe.xsh", contents: bytes.from_text(r"""proc main(...argv: List[Str]) [fs, io, process, error] {
  if argv.len() > 0 and argv[0] == "--stdin" { io.write_stdout(io.stdin_text()?) }
  io.write_stdout((process.threads(process.current_pid()?)? |> collect())[0].argv0)
  if argv.len() > 0 and argv[0] != "--stdin" {
    io.flush_stdout()?
    Path(argv[0]).write("")?
  }
}
"""))
}

test test_process_run_gives_the_child_the_plan_argv0 { |ctx|
  let probe = argv0_probe(ctx)?
  let inherited = test.expect(ctx, r"""proc main(...argv: List[Str]) [process, error] {
  let _ = process.run(process.command_argv(Path(argv[0]), ["argv0-probe", Path(argv[1])]))?
}
""", status: 0, args: [ctx.xsh_bin, probe])?
  assert inherited.stdout == "argv0-probe"

  let root = test.temp_dir(ctx, name: "run-argv0")?
  let captured = fp"{root}/captured"
  let plan = process.command_argv(ctx.xsh_bin, ["argv0-probe", probe, "--stdin"], stdin: b"input:", stdout: captured)
  assert process.run(plan)?.ok
  assert captured.read_text()? == "input:argv0-probe"
}

test test_spawned_plans_give_the_child_the_plan_argv0 { |ctx|
  let root = test.temp_dir(ctx, name: "spawn-argv0")?
  let probe = argv0_probe(ctx)?
  let owned = fp"{root}/owned"
  let handle = spawn process.command_argv(ctx.xsh_bin, ["argv0-probe", probe], stdout: owned) ?
  assert handle.argv == ["argv0-probe", probe.display()]
  assert wait handle ?.ok
  assert owned.read_text()? == "argv0-probe"

  let released = fp"{root}/released"
  let done = fp"{root}/done"
  let detached = process.command_argv(ctx.xsh_bin, ["argv0-probe", probe, done], stdout: released, detach: true, new_session: true)
  let spawned = process.spawn(detached)?
  assert spawned.argv.starts_with("argv0-probe ")
  wait until done.exists() within 30s every 10ms
  assert released.read_text()? == "argv0-probe"
}

test test_process_command_builder_block_is_rejected_before_execution { |ctx|
  for entries in ["", "run true", "timeout = 1s\nrun true", "run true | run true"] {
    for source in [
      "let command = process.command {\n" + entries + "\n}\n",
      "proc unused() [process, error] {\nlet command = process.command {\n" + entries + "\n}\n}\n",
    ] {
      let output = test.expect(ctx, "print \"started\"\n" + source, status: 2, stderr: ["parse.builder-block"])?
      assert output.stdout == "", output.stdout
    }
  }
}

test test_process_command_construction_preserves_operand_order { |ctx|
  let output = test.expect(
    ctx,
    r"""proc mark(label: Str, value: Str) [io] -> Str {
  print $label
  return value
}
proc mark_path(label: Str, value: Path) [io] -> Path {
  print $label
  return value
}
let argv = process.command_argv(
  mark("argv-target", "true"),
  [mark("argv-zero", "true"), mark("argv-one", "argument")],
  cwd: mark_path("argv-cwd", Path(".")),
  env: {XSH_COMMAND_VALUE: mark("argv-env", "ready")},
)
print "constructed"
""",
    status: 0,
  )?
  assert output.stdout == """argv-target
argv-zero
argv-one
argv-cwd
argv-env
constructed
""", output.stdout
}

test test_process_command_argv_evaluates_named_operands_in_written_order { |ctx|
  let marker = test.temp_path(ctx, name: "command-argv-must-not-run")
  let output = test.expect(
    ctx,
    r"""proc mark_path(label: Str, value: Path) [io] -> Path {
  print $label
  return value
}
proc mark_duration(label: Str, value: Duration) [io] -> Duration {
  print $label
  return value
}
proc mark_int(label: Str, value: Int) [io] -> Int {
  print $label
  return value
}
let marker = Path(args[0])
let command = process.command_argv(
  "sh",
  ["sh", "-c", "touch \"$1\"", "sh", marker.display()],
  cpu_max: mark_int("cpu-max", 0),
  timeout: mark_duration("timeout", 1s),
  cwd: mark_path("cwd", Path(".")),
)
let _ = process.run(command)?
""",
    status: 3,
    stderr: ["cpu-max"],
    args: [marker],
  )?
  assert output.stdout == """cpu-max
timeout
cwd
""", output.stdout
  assert ! marker.exists()?
}

test test_process_command_construction_supports_forced_frames { |ctx|
  let output = test.expect(
    ctx,
    r"""let argv = process.command_argv(
  "true",
  ["true"],
  cwd: Path("."),
  env: {XSH_COMMAND_VALUE: "ready"},
)
""",
    status: 0,
  )?
  assert output.stdout == "", output.stdout
}

# The message of a rejected argument string, or the empty string when the
# string parsed. `test.error_kind` compares kinds only, so message parity is
# asserted through this.
pure argv_words_message(result: Result[List[Str]]) -> Str {
  match result {
    Ok(_) => ""
    Err(error) => error.message
  }
}

# Every case the native `argv_words` unit test covered, plus whitespace runs,
# empty quoted arguments, and quote concatenation.
test test_process_argv_words_parses_quotes_and_escapes {
  assert process.argv_words("cmd 'two words' \"double quoted\" escaped\\ space 'literal *'")? == [
    "cmd",
    "two words",
    "double quoted",
    "escaped space",
    "literal *",
  ]

  # Whitespace, including runs and leading or trailing whitespace, separates
  # words.
  assert process.argv_words("one")? == ["one"]
  assert process.argv_words("plain words")? == ["plain", "words"]
  assert process.argv_words("""  spaced 	 out 
 lines  """)? == ["spaced", "out", "lines"]

  # Input with no words at all.
  let no_words: List[Str] = []
  assert process.argv_words("")? == no_words
  assert process.argv_words(""" 	\r
 """)? == no_words

  # Explicit empty quotes keep an empty word.
  assert process.argv_words("''")? == [""]
  assert process.argv_words("\"\"")? == [""]
  assert process.argv_words("''''")? == [""]
  assert process.argv_words("a '' b")? == ["a", "", "b"]

  # Quote forms concatenate into one word.
  assert process.argv_words("'a'b\"c\"")? == ["abc"]
  assert process.argv_words("'a b'c")? == ["a bc"]
  assert process.argv_words("\"a\"'b'")? == ["ab"]

  # `\` escapes the next character outside quotes and inside double quotes.
  assert process.argv_words("escaped\\ space")? == ["escaped space"]
  assert process.argv_words("quote\\'inside")? == ["quote'inside"]
  assert process.argv_words("\"a\\\"b\"")? == ["a\"b"]
  assert process.argv_words("\"a\\\\b\"")? == ["a\\b"]
  assert process.argv_words("\"\\$HOME\"")? == ["$HOME"]
  assert process.argv_words("'$HOME'")? == ["$HOME"]

  # A quoted shell syntax character keeps its literal meaning.
  assert process.argv_words("'*'")? == ["*"]
  assert process.argv_words("\"\\*\"")? == ["*"]
  assert process.argv_words("'|'")? == ["|"]
  assert process.argv_words("'`date`'")? == ["`date`"]

  # Every ASCII byte outside the rejected set and the quote forms is an
  # ordinary word byte.
  assert process.argv_words("!#%+,-./0123456789:=@ABCDEFGHIJKLMNOPQRSTUVWXYZ^_abcdefghijklmnopqrstuvwxyz~")? == [
    "!#%+,-./0123456789:=@ABCDEFGHIJKLMNOPQRSTUVWXYZ^_abcdefghijklmnopqrstuvwxyz~",
  ]
}

# Every case the native `argv_words` unit test covered, plus each shell syntax
# character, the rejection messages, and unterminated input.
test test_process_argv_words_rejects_shell_syntax {
  for text in [
    "echo hi | wc",
    "echo $HOME",
    "echo *",
    "echo $(date)",
    "echo `date`",
    "echo > file",
    "unterminated 'quote",
  ] {
    test.error_kind(process.argv_words(text), "argv-words")
  }

  # Every member of the rejected set, as its own word and inside a word.
  for character in [
    "|",
    "<",
    ">",
    ";",
    "&",
    "$",
    "`",
    "*",
    "?",
    "[",
    "]",
    "(",
    ")",
    "{",
    "}",
  ] {
    test.error_kind(process.argv_words(f"echo {character}"), "argv-words")
    test.error_kind(process.argv_words(f"before{character}after"), "argv-words")
  }

  # Escaping a shell syntax character outside quotes is rejected like an
  # unquoted one; inside double quotes `\` escapes it.
  test.error_kind(process.argv_words("echo \\*"), "argv-words")
  test.error_kind(process.argv_words("a\\|b"), "argv-words")
  test.error_kind(process.argv_words("echo \\$HOME"), "argv-words")

  # `$` and `` ` `` are rejected inside double quotes too.
  test.error_kind(process.argv_words("\"$HOME\""), "argv-words")
  test.error_kind(process.argv_words("\"`date`\""), "argv-words")

  # Unterminated quotes and a trailing escape.
  test.error_kind(process.argv_words("unterminated 'quote"), "argv-words")
  test.error_kind(process.argv_words("unterminated \"quote"), "argv-words")
  test.error_kind(process.argv_words("'unterminated \""), "argv-words")
  test.error_kind(process.argv_words("trailing\\"), "argv-words")
  test.error_kind(process.argv_words("\"trailing\\"), "argv-words")

  # The rejection messages name the offending character, and a multi-byte word
  # before it is sliced cleanly.
  assert argv_words_message(process.argv_words("echo hi | wc")) == "shell syntax character `|` is not accepted"
  assert argv_words_message(process.argv_words("echo $HOME")) == "shell syntax character `$` is not accepted"
  assert argv_words_message(process.argv_words("echo `date`")) == "shell syntax character ``` is not accepted"
  assert argv_words_message(process.argv_words("café|thé")) == "shell syntax character `|` is not accepted"
  assert argv_words_message(process.argv_words("unterminated 'quote")) == "unterminated single quote"
  assert argv_words_message(process.argv_words("unterminated \"quote")) == "unterminated double quote"
  assert argv_words_message(process.argv_words("trailing\\")) == "trailing escape"
}

# Unicode text: multi-byte characters stay inside a word, and every character
# the baseline treats as whitespace separates words.
test test_process_argv_words_reads_unicode_text {
  assert process.argv_words("héllo wörld")? == ["héllo", "wörld"]
  assert process.argv_words("'héllo wörld'")? == ["héllo wörld"]
  assert process.argv_words("日本 語")? == ["日本", "語"]
  assert process.argv_words("aé—b")? == ["aé—b"]

  for space in [
    "\u{85}",
    "\u{a0}",
    "\u{1680}",
    "\u{2000}",
    "\u{2003}",
    "\u{200a}",
    "\u{2028}",
    "\u{2029}",
    "\u{202f}",
    "\u{205f}",
    "\u{3000}",
  ] {
    assert process.argv_words(f"a{space}b")? == ["a", "b"]
  }

  let only_space = process.argv_words("\u{2003}\u{205f}")?
  assert only_space.is_empty()

  # A multi-byte word and a multi-byte whitespace run together.
  assert process.argv_words("α\u{3000}β γ")? == ["α", "β", "γ"]
}

test test_process_command_redirections { |ctx|
  let root = test.temp_dir(ctx, name: "process-redirections")?
  let input = fp"{root}/input.txt"
  let log = fp"{root}/combined.log"
  input.write("from-stdin")

  let command = process.command_argv(
    "sh",
    ["sh", "-c", "cat; printf stderr-line >&2"],
    stdin: input,
    stdout: log,
    stderr: log,
  )
  assert process.run(command)?.exited_with(0)
  assert log.read_text()? == "from-stdinstderr-line"

  let builder_log = fp"{root}/builder.log"
  let merged = process.command_argv("sh", ["sh", "-c", "printf builder-out; printf builder-err >&2"], stdout: builder_log, stderr: builder_log)
  assert process.run(merged)?.exited_with(0)
  assert builder_log.read_text()? == "builder-outbuilder-err"
}

test test_process_timeout_errors {
  let command = process.command_argv("sh", ["sh", "-c", "sleep 1"], timeout: 10ms)
  match process.run(command) {
    Err(ProcessError.Timeout {message: message}) => assert "timed out" in message
    Err(is Timeout) => test.fail("timeout facet without nominal variant")
    Err(error) => test.fail(f"unexpected process error: {error.message}")
    Ok(_) => test.fail("timed-out process succeeded")
  }
}

# Parameters keep post-release checks on the runtime path outside local tracking.
proc assert_waited_handle_metadata(handle: ProcessHandle) [process, error] {
  assert handle.pid > 0
  assert handle.command == "true"
  assert handle.argv[0] == "true"
  assert handle.detached == false
}

proc assert_released_handle_wait_fails(handle: ProcessHandle, reason: Str) [process, error] {
  assert wait handle is Err(_), reason
}

test test_process_wait_and_handle_contracts {
  let ok = spawn run true ?
  let ok_status = wait ok?
  let bad = spawn run false ?
  let bad_status = wait bad?
  assert ok_status.ok
  assert ! bad_status.ok
  assert bad_status.exited()
  assert bad_status.exit_code()? == 1

  let handle = spawn run true ?
  let metadata_handle = handle
  let status = wait handle?
  assert_waited_handle_metadata(metadata_handle)
  assert status.ok

  let first = spawn run false ?
  let second = spawn run true ?
  let statuses = wait [first, second]?
  assert statuses[0].exit_code()? == 1
  assert statuses[1].exit_code()? == 0

  let duplicate = spawn run true ?
  match wait [duplicate, duplicate] {
    Err(ProcessError.Unknown {message: message}) => assert "already requested" in message
    Err(error) => test.fail(f"unexpected duplicate wait error: {error.message}")
    Ok(_) => test.fail("duplicate wait succeeded")
  }

  let alias = spawn run true ?
  let alias_copy = alias
  let _ = wait alias?
  match wait alias_copy {
    Err(ProcessError.Unknown {message: message}) => assert "no longer live" in message
    Err(error) => test.fail(f"unexpected alias wait error: {error.message}")
    Ok(_) => test.fail("alias wait succeeded")
  }
}

test test_process_spawn_setup_errors {
  env ({PATH: "/bin:/usr/bin"}) {
    match spawn run xsh-definitely-missing-command {
      Err(ProcessError.NotFound {message: message}) => assert "not found" in message
      Err(error) => test.fail(f"unexpected spawn error: {error.message}")
      Ok(_) => test.fail("missing command spawned")
    }
  }

  match spawn run true > /definitely/missing/xsh-spawn-output {
    Err(ProcessError.Redirection {message: message}) => assert message != ""
    Err(error) => test.fail(f"unexpected redirection error: {error.message}")
    Ok(_) => test.fail("invalid redirection succeeded")
  }
}

proc process_handle_from_proc() [process, error] -> Result[ProcessHandle] {
  spawn run true ?
}

proc process_handle_from_record() [process, error] -> Result[Record] {
  let nested = spawn run true ?
  {nested}
}

proc process_handle_from_ok() [process, error] -> Result[ProcessHandle] {
  let nested = spawn run true ?
  nested
}

proc process_handle_from_list() [process, error] -> Result[List[ProcessHandle]] {
  let nested = spawn run true ?
  [nested]
}

test test_process_spawn_timeout_and_return_transfer {
  let command = process.command_argv("sh", ["sh", "-c", "sleep 1"], timeout: 10ms)
  let handle = spawn command?
  time.sleep(50ms)
  match wait handle {
    Err(ProcessError.Timeout {message: message}) => assert "timed out" in message
    Err(error) => test.fail(f"unexpected spawn timeout error: {error.message}")
    Ok(_) => test.fail("spawn timeout did not expire")
  }

  let first = process_handle_from_proc()?
  let first_status = wait first?
  let bundle = process_handle_from_record()?
  let nested: ProcessHandle = bundle.nested.require()?
  let bundle_status = wait nested?
  let ok = process_handle_from_ok()?
  let ok_status = wait ok?
  let list = process_handle_from_list()?
  let list_status = wait list?
  assert first_status.ok
  assert bundle_status.ok
  assert ok_status.ok
  assert list_status[0].ok
}

test test_process_spawn_traces { |ctx|
  let source = """\nlet h = spawn run sh -c "exit 7" ?
let status = wait h?
let c = spawn run sleep 1 ?
c.cancel(signal: "TERM", kill_after: 0ms)?
print \${status.exit_code()?}
"""
  let text_trace = test.run_xsht_trace(ctx, source, ["--trace", "--raw"])?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = text_trace
    assert assertion_condition, assertion_message
  }
  assert text_trace.stdout == """7
"""
  for kind in [
    "kind=spawn.start",
    "kind=spawn.ready",
    "kind=wait.start",
    "kind=wait.end",
    "kind=spawn.cancel",
  ] {
    assert kind in text_trace.stderr
  }

  assert "b\"exit 7\"" in text_trace.stderr
  assert "status={kind:exit success:false code:7}" in text_trace.stderr
  assert "signal=b\"TERM\"" in text_trace.stderr
  assert "handle_id=1" in text_trace.stderr
  assert "handle_id=2" in text_trace.stderr

  let json_trace = test.run_xsht_trace(
    ctx,
    source,
    ["--trace", "--raw", "--trace-format", "jsonl"],
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = json_trace
    assert assertion_condition, assertion_message
  }
  assert json_trace.stdout == """7
"""
  assert "\"kind\":\"spawn.start\"" in json_trace.stderr
  assert "\"kind\":\"wait.end\"" in json_trace.stderr
  assert "\"kind\":\"spawn.cancel\"" in json_trace.stderr
  assert "\"handle_id\":1" in json_trace.stderr
  assert "\"handle_id\":2" in json_trace.stderr
  assert "\"code\":7" in json_trace.stderr
}

test test_bytes_stdin_redirection_is_exact_and_explicit {
  let payload = b"a\0\xff\n"
  let echoed = run.bytes cat < $payload
  assert echoed == payload
  assert (run.bytes cat < b"")? == b""
  let text = "text without a newline"
  assert (run.text cat < bytes.from_text(text))? == text
}

test test_capture_pumps_large_binary_stdin_while_draining_stdout {
  let payload = bytes.concat([b"\0\xff", bytes.zero(2999997)?, b"\n"])
  let echoed = run.capture --bytes --timeout=30s cat < $payload
  assert echoed.status.ok
  assert echoed.stderr.is_empty()
  assert echoed.stdout == payload
}

test test_capture_bytes_stdin_preserves_stderr_and_nonzero_status {
  let payload = b"a\0\xff"
  let result = run.capture --bytes --timeout=10s sh -c "printf note >&2; cat; exit 7" < $payload
  assert result.status.exited_with(7)
  assert result.stderr == b"note"
  assert result.stdout == payload
}

test test_bytes_stdin_rejects_invalid_targets_and_sources { |ctx|
  for source in [
    """run cat > b"output"
""",
    """run cat < b"first" < b"second"
""",
    """run cat | run cat < b"second"
""",
    """let payload: Result[Bytes] = Ok(b"input")
run cat < (payload)
""",
    """let command = process.command_argv("cat", ["cat"], stdout: b"output")
""",
  ] {
    let checked = test.run_xsh(ctx, source)?
    {
      let assertion_actual = checked.status
      let assertion_expected = 2
      let assertion_message = checked.stderr
      assert assertion_actual == assertion_expected, assertion_message
    }
  }
}

test test_bytes_stdin_path_strings_and_once_only_expression { |ctx|
  let root = test.temp_dir(ctx, name: "bytes-stdin-path")?
  let input = fp"{root}/input"
  input.write("file content")
  let file_name = input.display()
  assert run.text cat < $file_name? == "file content"
  let result = test.run_script(
    ctx,
    r"""proc payload() [io] -> Bytes {print preparing; return b"content"}
let copied = run.bytes cat < (payload()) ?
print ${copied.utf8()?}
""",
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  assert result.stdout == """preparing
content
"""
}

test test_bytes_stdin_trace_does_not_include_payload { |ctx|
  let result = test.run_xsht_trace(
    ctx,
    r"""let copied = run.bytes cat < b"private-input-payload" ?
print ${copied.len()}
""",
    ["--trace", "--raw", "--trace-format", "jsonl"],
  )?
  {
    let {success: assertion_condition, stderr: assertion_message, ..} = result
    assert assertion_condition, assertion_message
  }
  {
    let assertion_condition = "private-input-payload" not in result.stderr
    let assertion_message = result.stderr
    assert assertion_condition, assertion_message
  }
}

test test_bytes_stdin_empty_payload_closes_input_without_reading_inherited_stdin { |ctx|
  let output = test.expect(
    ctx,
    r"""let empty = run.bytes cat < b""
print ${empty.len()}
io.write_stdout_bytes(io.stdin_bytes()?)?
""",
    status: 0,
    stdin: b"inherited",
  )?
  assert output.stdout == "0\ninherited"
}

test test_bytes_stdin_reaches_command_plans_spawned_commands_and_streams { |ctx|
  let source = r"""let payload = b"cmd\0\xff"
let command = process.command_argv("cat", ["cat"], stdin: payload)
let _ = process.run(command)?
let explicit = process.command_argv("cat", ["cat"], stdin: payload)
let handle = spawn explicit?
let status = wait handle?
if status.ok == false { error.fail("command failed")? }
let streamed = run.stream --bytes cat < b"stream\n"
for chunk in streamed { io.write_stdout_bytes(chunk)? }
"""
  let script = test.temp_file(ctx, name: "bytes-stdin-routes.xsh", contents: bytes.from_text(source))?
  let output = run.capture --bytes ${ctx.xsh_bin} $script
  assert output.status.ok, output.stderr as Str
  assert output.stdout == b"cmd\0\xffcmd\0\xffstream\n"
}

# Starts a child that never reads the megabyte offered on its standard input
# and lets the handle go out of scope.
proc abandon_unread_input() [process, error] -> Int {
  let payload = bytes.zero(1048576)?
  let handle = spawn run sleep 30 < $payload ?
  handle.pid
}

test test_bytes_stdin_scope_cleanup_reaps_a_child_that_never_read_its_input {
  let pid = abandon_unread_input()
  test.error_kind(process.kill(pid, signal: "0"), "process-missing")
}

test test_argv_words_become_a_command_that_runs_with_those_arguments { |ctx|
  let output = test.expect(
    ctx,
    r"""let words = process.argv_words("sh -c 'printf \"<%s>\\n\" \"$@\"' ignored 'two words' escaped\\ space")?
let status = process.run(process.command_argv("sh", words))?
let env_command = process.command_argv("printenv", ["printenv", "XSH_PLAN"], Path("."), {XSH_PLAN: "ready"})
let env_status = process.run(env_command)?
let false_status = process.run(process.command_argv("false", ["false"]))?
print ${status.ok} ${env_status.ok} ${false_status.exited_with(1)}
""",
    status: 0,
  )?
  assert output.stdout == "<two words>\n<escaped space>\nready\ntrue true true\n"
}

# Polls until `marker` exists, for at most three seconds.
proc appears(marker: Path) [fs, time, error] -> Bool {
  var tries = 0
  while ! marker.exists() and tries < 300 {
    time.sleep(10ms)
    tries += 1
  }

  marker.exists()?
}

# A child that would create `marker` after 300 ms unless it is stopped first.
proc slow_toucher(marker: Path) [] -> Command {
  process.command_argv("sh", ["sh", "-c", r"sleep 0.3; touch $1", "sh", marker])
}

test test_process_handle_cancel_stops_the_child { |ctx|
  let root = test.temp_dir(ctx, name: "spawn-cancel")?
  let marker = fp"{root}/marker"
  let handle = spawn slow_toucher(marker)?
  handle.cancel(kill_after: 0ms)
  time.sleep(600ms)
  assert ! marker.exists()?
}

proc spawn_detached_and_drop(marker: Path) [process, error] {
  let command = process.command_argv(
    "sh",
    ["sh", "-c", r"sleep 0.1; touch $1", "sh", marker],
    detach: true,
  )
  let _ = spawn command?
}

test test_dropped_detached_process_keeps_running { |ctx|
  let root = test.temp_dir(ctx, name: "spawn-detached")?
  let marker = fp"{root}/marker"
  spawn_detached_and_drop(marker)
  assert appears(marker)
}

test test_process_spawn_options_and_kill_are_observable { |ctx|
  let root = test.temp_dir(ctx, name: "spawn-options")?
  let marker = fp"{root}/ready"
  let command = process.command_argv("sh", ["sh", "-c", "printf ready > $1; exec sleep 10", "sh", marker], detach: true, new_session: true, ignore_hup: true)

  let spawned = process.spawn(command)?
  assert appears(marker)
  process.kill(spawned.pid, signal: "TERM")
  assert spawned.detach
  assert spawned.new_session
  assert spawned.ignore_hup
  test.error_kind(process.kill(2147483647, signal: "0"), "process-missing")
}

test test_process_spawn_applies_file_redirections { |ctx|
  let root = test.temp_dir(ctx, name: "spawn redirections")?
  let input = fp"{root}/in put.txt"
  let out = fp"{root}/std out.txt"
  let err = fp"{root}/std err.txt"
  let done = fp"{root}/done"
  input.write("from-stdin")

  let command = process.command_argv(
    "sh",
    ["sh", "-c", r"cat; printf stderr-line >&2; : > $1", "sh", done],
    stdin: input,
    stdout: out,
    stderr: err,
  )
  let _ = process.spawn(command)?
  assert appears(done)
  assert out.read_text()? == "from-stdin"
  assert err.read_text()? == "stderr-line"

  let combined = fp"{root}/com bined.log"
  let combined_done = fp"{root}/combined-done"
  let merged = process.command_argv("sh", ["sh", "-c", "cat; printf builder-err >&2; : > $1", "sh", combined_done], stdin: b"bytes-in", stdout: combined, stderr: combined)
  let _ = process.spawn(merged)?
  assert appears(combined_done)
  assert combined.read_text()? == "bytes-inbuilder-err"
}

test test_process_spawn_redirection_failure_prevents_launch { |ctx|
  let root = test.temp_dir(ctx, name: "spawn-redirection-failure")?
  let marker = fp"{root}/started"
  let command = process.command_argv(
    "sh",
    ["sh", "-c", r": > $1", "sh", marker],
    stdout: fp"{root}/missing/out.txt",
  )
  test.error_kind(process.spawn(command), "redirection")
  time.sleep(200ms)
  assert ! marker.exists()?
}

# A parent that ignores SIGCHLD passes that disposition through exec. The
# runtime must still observe the exit status of the commands it runs.
test test_children_are_waited_for_when_sigchld_is_inherited_ignored { |ctx|
  let root = test.temp_dir(ctx, name: "sigchld-ignored")?
  let inner = fp"{root}/inner.xsh"
  let outer = fp"{root}/outer.xsh"
  let out = fp"{root}/stdout"
  let xsh = ctx.xsh_bin.display()
  inner.write(r"""let status = process.run(process.command_argv("sh", ["sh", "-c", "exit 7"]))?
print ${status.exited_with(7)}
""")
  outer.write(f"""process.set_signal_action("CHLD", "ignore")?
unix.exec(process.command_argv("{xsh}", ["{xsh}", "{inner}"]))?
""")
  let command = process.command_argv(ctx.xsh_bin, [xsh, outer], stdout: out)
  assert process.run(command)?.exited_with(0)
  assert out.read_text()? == "true\n"
}

# `same_group` keeps the child in the caller's process group. Cancelling it
# must signal only that pid: a group signal would also terminate this test.
test test_spawn_same_group_stays_in_the_callers_group_and_cancels_only_the_child { |_|
  let own = process.group_id()?
  let leader_plan = process.command_argv("sleep", ["sleep", "10"])
  let leader = spawn leader_plan?
  assert process.group_id(leader.pid)? == leader.pid
  leader.cancel(signal: "KILL", kill_after: 0ms)

  let shared_plan = process.command_argv("sleep", ["sleep", "10"], same_group: true)
  let shared = spawn shared_plan?
  assert process.group_id(shared.pid)? == own
  let shared_pid = shared.pid
  shared.cancel(signal: "TERM", kill_after: 0ms)
  test.error_kind(process.kill(shared_pid, signal: "0"), "process-missing")
}

test test_spawn_same_group_conflicts_with_a_new_group_or_session { |_|
  let with_detach = process.command_argv("sleep", ["sleep", "10"], detach: true, same_group: true)
  test.error_kind(spawn with_detach, "spawn-options")
  let with_session = process.command_argv("sleep", ["sleep", "10"], new_session: true, same_group: true)
  test.error_kind(spawn with_session, "spawn-options")
}

# A scope cancels and reaps the non-detached children it still owns before its
# deferred actions run: each child here would write its marker after 300 ms,
# and the action looks 600 ms later, past the moment a surviving child would
# have written it.
test test_dropped_process_handle_is_cancelled_before_the_scope_defers_run { |ctx|
  let root = test.temp_dir(ctx, name: "dropped-handle")?
  let source = r"""proc observe(marker: Path) [fs, time, error] -> Result[Unit] {
  time.sleep(600ms)?
  print ${marker.exists()? == false}
  return Ok()
}

proc scoped(marker: Path) [process, fs, time, error] -> Result[Unit] {
  let command = process.command_argv("sh", ["sh", "-c", f"sleep 0.3; touch {marker}"])
  let h = spawn command?
  defer observe(marker)
  return Ok()
}

proc in_block(marker: Path) [process, fs, time, error] -> Result[Unit] {
  if true {
    let command = process.command_argv("sh", ["sh", "-c", f"sleep 0.3; touch {marker}"])
    let h = spawn command?
    defer observe(marker)
  }

  return Ok()
}

scoped(Path("ROOT/call"))?
in_block(Path("ROOT/block"))?
"""
  test.expect(ctx, source.replace("ROOT", with: root.display()), status: 0, stdout: ["true\ntrue\n"])?
}

# Cancelling is idempotent: a handle whose child is already gone has nothing
# left to stop, whoever consumed it. Waiting on it afterwards still fails.
test test_cancel_of_a_cancelled_handle_is_a_successful_no_op {
  let child = spawn run sh -c "sleep 10" ?
  let released_child = child
  child.cancel(kill_after: 0ms)
  assert child.cancel() == Ok()
  assert child.cancel(signal: "KILL", kill_after: 0ms) == Ok()
  assert_released_handle_wait_fails(released_child, "a cancelled handle has no status left to wait for")
}

test test_cancel_of_a_waited_handle_is_a_successful_no_op {
  let child = spawn run sh -c "exit 3" ?
  let released_child = child
  let status = wait child?
  assert status.exit_code()? == 3
  assert child.cancel() == Ok()
  assert_released_handle_wait_fails(released_child, "a second wait still fails")
}

test test_cancel_of_a_handle_with_an_unknown_signal_still_fails {
  let child = spawn run sh -c "exit 0" ?
  let _ = wait child?
  assert child.cancel(signal: "NOT-A-SIGNAL") is Err(_)
}

# A scope releases the handles it owns before its deferred actions run, so a
# deferred cancel of such a handle finds it already reaped and succeeds.
test test_deferred_cancel_of_a_handle_its_scope_released_succeeds { |ctx|
  let source = r"""proc in_call() [process, error] -> Result[Unit] {
  let child = spawn run sh -c "sleep 10" ?
  defer child.cancel(signal: "TERM", kill_after: 0ms)
  print "call"
  return Ok()
}

proc in_block() [process, error] -> Result[Unit] {
  if true {
    let child = spawn run sh -c "sleep 10" ?
    defer child.cancel()
    print "block"
  }

  return Ok()
}

in_call()?
in_block()?
let top = spawn run sh -c "sleep 10" ?
defer top.cancel()
print "top"
"""
  test.expect(ctx, source, status: 0, stdout: ["call\nblock\ntop\n"], stderr: [])?
}

test test_spawn_output_fifo_wait_exits_on_term_and_int { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  for signal in ["TERM", "INT"] {
    let root = test.temp_dir(ctx, name: f"spawn-output-fifo-{signal}")?
    let fifo = fp"{root}/pipe"
    let ready = fp"{root}/opening"
    let ran = fp"{root}/ran"
    let script = fp"{root}/spawn.xsh"
    let stderr = fp"{root}/stderr"
    fs.mkfifo(fifo, 0o600)
    script.write(r"""
let fifo = Path(args[0])
let ready = Path(args[1])
let ran = Path(args[2])
let child = spawn run sh -c "printf yes > \"$1\"" sh $ran 2> $ready > $fifo ?
let _ = wait child?
""")
    let launcher = spawn process.command_argv(
      ctx.xsh_bin, [ctx.xsh_bin, script, fifo, ready, ran], root, {}, b"", fp"{root}/stdout", stderr,
    )?
    defer {
      if let Ok(_) = process.kill(launcher.pid, signal: "0") {
        launcher.cancel(signal: "KILL", kill_after: 0ms)
      }
    }
    # The first redirect proves the launcher has entered redirect setup.
    within 5s {
      while ! ready.exists() { time.sleep(2ms) }
    }
    process.kill(launcher.pid, signal:)
    let finished = process.wait_timeout([launcher], 5s)?
    if let child = finished {
      assert child.status.shell_code()? == 3, stderr.read_text()?
    } else {
      test.fail(f"{signal} did not stop the launcher waiting on a FIFO")
    }
    assert ! ran.exists()?
    assert fs.stat(fifo)?.kind == "fifo"
  }
}

test test_spawn_output_fifo_uses_blocking_writes_after_reader_opens { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  let root = test.temp_dir(ctx, name: "spawn-output-fifo-transfer")?
  let fifo = fp"{root}/pipe"
  let source = fp"{root}/source"
  let received = fp"{root}/received"
  fs.mkfifo(fifo, 0o600)
  let payload = bytes.concat([bytes.zero(131072)?, b"tail"])
  source.write(payload)
  let reader = spawn run sh -c "cat < \"$1\" > \"$2\"" sh $fifo $received ?
  defer {
    if let Ok(_) = process.kill(reader.pid, signal: "0") {
      reader.cancel(signal: "KILL", kill_after: 0ms)
    }
  }
  within 5s {
    let writer = spawn run cat $source >> $fifo ?
    assert (wait writer?).ok
    assert (wait reader?).ok
  }
  assert received.read_bytes()? == payload
}

type FifoLaunch = {code: Int?, stdout: Str, stderr: Str}

# A signal of "" lets the script end by itself.
proc launch_on_idle_fifo(xsh_bin: Path, root: Path, source: Str, signal: Str) [fs, process, error, time, env] -> Result[FifoLaunch, Error] {
  root.mkdir()
  let fifo = fp"{root}/pipe"
  let ready = fp"{root}/ready"
  let script = fp"{root}/launch.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  fs.mkfifo(fifo, 0o600)
  script.write("let fifo = Path(args[0])\nlet ready = Path(args[1])\n" + source)
  let launcher = spawn process.command_argv(
    xsh_bin, [xsh_bin, script, fifo, ready], root, {}, b"", stdout, stderr,
  )?
  defer {
    if let Ok(_) = process.kill(launcher.pid, signal: "0") {
      launcher.cancel(signal: "KILL", kill_after: 0ms)
    }
  }
  if signal != "" {
    within 10s {
      while ! ready.exists() { time.sleep(2ms) }
    }
    time.sleep(50ms)
    process.kill(launcher.pid, signal:)
  }
  let finished = process.wait_timeout([launcher], 5s)?
  let code = if let child = finished { child.status.shell_code()? } else { null }
  Ok({code, stdout: stdout.read_text()?, stderr: stderr.read_text()?})
}

test test_fifo_redirect_waits_end_at_a_deadline { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  let root = test.temp_dir(ctx, name: "fifo-deadline")?
  let results = FIFO_ROUTES |> enumerate() |> par-map(jobs: 4) { |item|
    let source = f"""
let result = within 100ms {{
  let _ = {item.value.body}
  0
}}
print (if result is Err(is Timeout) {{ "timeout" }} else {{ "other" }})
"""
    launch_on_idle_fifo(ctx.xsh_bin, fp"{root}/{item.index}", source, "")?
  } |> collect()
  for index in range(FIFO_ROUTES.len()) {
    assert results[index] == {code: 0, stdout: "timeout\n", stderr: ""}, f"{FIFO_ROUTES[index].name}: {results[index].stdout}{results[index].stderr}"
  }
}

test test_fifo_redirect_waits_end_on_signals_and_run_the_hook { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  let root = test.temp_dir(ctx, name: "fifo-signal")?
  let hooked = FIFO_ROUTES |> enumerate() |> par-map(jobs: 4) { |item|
    let source = f"""
on TERM [io] {{
  print "hook"
  exit 7
}}
ready.write("x")
let result = {item.value.body}
print "after"
"""
    launch_on_idle_fifo(ctx.xsh_bin, fp"{root}/hook-{item.index}", source, "TERM")?
  } |> collect()
  let unhooked = FIFO_ROUTES |> enumerate() |> par-map(jobs: 4) { |item|
    let source = f"""
defer {{ print "cleanup" }}
ready.write("x")
let result = {item.value.body}
print "after"
"""
    launch_on_idle_fifo(ctx.xsh_bin, fp"{root}/plain-{item.index}", source, "INT")?
  } |> collect()
  for index in range(FIFO_ROUTES.len()) {
    let name = FIFO_ROUTES[index].name
    assert hooked[index] == {code: 7, stdout: "hook\n", stderr: ""}, f"{name}: {hooked[index].stdout}{hooked[index].stderr}"
    assert unhooked[index] == {code: 3, stdout: "cleanup\n", stderr: ""}, f"{name}: {unhooked[index].stdout}{unhooked[index].stderr}"
  }
}

test test_waits_for_several_children_end_on_signals_and_deadlines { |ctx|
  let root = test.temp_dir(ctx, name: "wait-several")?
  let waits = ["process.wait_ready([child])?", "process.wait_any([child])?", "process.wait_timeout([child], 20s)?"]
  for index, waiting in waits {
    let plain = f"""
defer {{ print "cleanup" }}
let child = spawn run sleep 20 ?
ready.write("x")
let _ = {waiting}
print "after"
"""
    for signal in ["TERM", "INT"] {
      let ended = launch_on_idle_fifo(ctx.xsh_bin, fp"{root}/{signal}-{index}", plain, signal)?
      assert ended.code == 3, f"{signal} {waiting}: {ended.stdout}{ended.stderr}"
      assert ended.stdout == "cleanup\n", f"{signal} {waiting}: {ended.stdout}"
    }

    let hooked = f"""
on TERM [io] {{
  print "hook"
  exit 7
}}
{plain}"""
    let ended = launch_on_idle_fifo(ctx.xsh_bin, fp"{root}/hook-{index}", hooked, "TERM")?
    assert ended.code == 7, f"{waiting}: {ended.stdout}{ended.stderr}"
    assert ended.stdout == "hook\ncleanup\n", f"{waiting}: {ended.stdout}"

    let bounded = f"""
let result = within 100ms {{
  let child = spawn run sleep 20 ?
  let _ = {waiting}
  0
}}
print (if result is Err(is Timeout) {{ "timeout" }} else {{ "other" }})
"""
    let stopped = launch_on_idle_fifo(ctx.xsh_bin, fp"{root}/deadline-{index}", bounded, "")?
    assert stopped.code == 0, f"{waiting}: {stopped.stdout}{stopped.stderr}"
    assert stopped.stdout == "timeout\n", f"{waiting}: {stopped.stdout}"
  }
}

test test_fifo_redirect_wait_ends_when_a_sibling_fails { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  let root = test.temp_dir(ctx, name: "fifo-sibling")?
  for body in ["run cat < $fifo", "run echo hi | run cat > $fifo"] {
    let source = f"""
proc work(index: Int, fifo: Path) [process, error, time, fs, env] -> Result[Int, Error] {{
  if index == 0 {{
    time.sleep(100ms)
    fail "sibling"
  }}
  let _ = {body}
  Ok(index)
}}
let _ = [0, 1] |> par-map(jobs: 2) {{ |index| work(index, fifo)? }} |> collect()
print "after"
"""
    let result = launch_on_idle_fifo(ctx.xsh_bin, fp"{root}/{body.byte_len()}", source, "")?
    assert result.code == 3 and result.stdout == "" and "sibling" in result.stderr, f"{body}: {result.stdout}{result.stderr}"
  }
}

test test_canceling_a_process_that_waits_on_a_fifo_runs_its_cleanup { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  let root = test.temp_dir(ctx, name: "fifo-cancel")?
  let fifo = fp"{root}/pipe"
  let ready = fp"{root}/ready"
  let script = fp"{root}/launch.xsh"
  let stdout = fp"{root}/stdout"
  fs.mkfifo(fifo, 0o600)
  script.write(r"""
let fifo = Path(args[0])
defer { print "cleanup" }
Path(args[1]).write("x")
run cat < $fifo
""")
  let launcher = spawn process.command_argv(
    ctx.xsh_bin, [ctx.xsh_bin, script, fifo, ready], root, {}, b"", stdout,
  )?
  within 10s {
    while ! ready.exists() { time.sleep(2ms) }
  }
  time.sleep(50ms)
  let _ = launcher.cancel(signal: "TERM", kill_after: 10s)
  assert stdout.read_text()? == "cleanup\n"
}

test test_pipeline_deadline_on_a_fifo_stops_the_started_stages { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  let root = test.temp_dir(ctx, name: "fifo-pipeline-stages")?
  let source = r"""
let stage = Path(args[1])
let result = within 1s {
  run sh -c "echo $$ > \"$1\"; exec sleep 60" sh $stage | run cat > $fifo
  0
}
let pid = stage.read_text()?.trim().parse_int()?
let gone = within 5s {
  while process.kill(pid, signal: "0") is Ok(_) { time.sleep(2ms) }
  true
}
print f"{result is Err(is Timeout)} {gone is Ok(_)}"
"""
  let result = launch_on_idle_fifo(ctx.xsh_bin, root / "run", source, "")?
  assert result == {code: 0, stdout: "true true\n", stderr: ""}, f"{result.stdout}{result.stderr}"
}

test test_fifo_redirects_keep_blocking_transfer_and_append { |ctx|
  if system.uname()?.sysname != "Linux" {
    test.skip("requires Linux FIFO rendezvous")
  }
  let root = test.temp_dir(ctx, name: "fifo-transfer")?
  let fifo = fp"{root}/pipe"
  let source = fp"{root}/source"
  let received = fp"{root}/received"
  fs.mkfifo(fifo, 0o600)
  let payload = bytes.concat([bytes.zero(131072)?, b"tail"])
  source.write(payload)
  within 20s {
    let writer = spawn run sh -c "sleep 0.1; exec > \"$1\"; sleep 0.1; cat \"$2\"" sh $fifo $source ?
    run cat < $fifo > $received
    assert (wait writer?).ok
    assert received.read_bytes()? == payload

    let empty = spawn run sh -c "sleep 0.1; : > \"$1\"" sh $fifo ?
    let nothing = run.text cat < $fifo
    assert nothing == ""
    assert (wait empty?).ok

    let reader = spawn run sh -c "sleep 0.1; exec < \"$1\"; sleep 0.1; cat > \"$2\"" sh $fifo $received ?
    run cat $source | run cat >> $fifo
    assert (wait reader?).ok
    assert received.read_bytes()? == payload
  }
}
