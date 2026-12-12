use core.lib.btop_render as renderer
use core.lib.btop_schedule as collection_schedule
use core.lib.btop_ui as ui
use core.lib.tui_terminal
use core.tests.support.btop as fixture

type CpuStateDump = {state: Str}
type ModelDump = {at_ns: Int, cpu_percent: CpuStateDump}
type ScreenDump = {at_ns: Int, width: Int, height: Int, too_small: Bool, lines: List[Str]}
type CommandRun = {status: Int, stdout: Str, stderr: Str, success: Bool}
type TerminalRun = {status: Int, output: Str, stderr: Str, restored: Bool}

test test_btop_cli_rejects_unknown_options { |ctx|
  let source = fp"{ctx.core_dir}/btop.xsh".read_text()?
  let output = test.run_xsh(
    ctx,
    source,
    [],
    ["--not-an-option"],
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "btop.xsh",
  )?

  assert output.status == 2
  assert "unrecognized option '--not-an-option'" in output.stderr
}

test test_btop_headless_replay_dumps_requested_frames_without_a_terminal { |ctx|
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_bundle(
    bundle,
    [{pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 16384, uid: 1000}],
  )
  let bundle_path = bundle.host_path()?
  let model_path = fp"{bundle_path}/model.jsonl"
  let screen_path = fp"{bundle_path}/screen.jsonl"
  let source = fp"{ctx.core_dir}/btop.xsh".read_text()?
  let output = test.run_xsh(
    ctx,
    source,
    [],
    ["--replay", bundle_path.display(), "--headless", "--frames", "1", "--dump-model", model_path.display(), "--dump-screen", screen_path.display()],
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "btop.xsh",
  )?

  assert output.success, output.stderr
  assert output.stdout == ""
  let model_lines = bundle.read_text(p"model.jsonl")?.split("\n")
  let screen_lines = bundle.read_text(p"screen.jsonl")?.split("\n")
  assert model_lines.len() == 2 and model_lines[1] == ""
  assert screen_lines.len() == 2 and screen_lines[1] == ""
  let model_frame = json.decode(model_lines[0])?.require(ModelDump)?
  let screen_frame = json.decode(screen_lines[0])?.require(ScreenDump)?
  assert model_frame.at_ns == 1000000000
  assert model_frame.cpu_percent.state == "warming"
  assert screen_frame.at_ns == 1000000000
  assert screen_frame.width == 80
  assert screen_frame.height == 24
  assert ! screen_frame.too_small
  assert screen_frame.lines.len() == 24
}

test test_btop_headless_model_dump_encodes_wide_counters_as_decimal_strings { |ctx|
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_bundle(
    bundle,
    [{pid: 42, start_ticks: 9223372036854775807, cpu_ticks: 10, rss_pages: 16384, uid: 1000}],
  )
  bundle.write(
    p"frames/0/proc/net/dev",
    "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets errs drop fifo colls carrier compressed\neth0: 9007199254740992 100 0 0 0 0 0 0 9223372036854775806 100 0 0 0 0 0 0\n",
  )
  bundle.write(
    p"frames/1/proc/net/dev",
    "Inter-| Receive | Transmit\n face |bytes packets errs drop fifo frame compressed multicast|bytes packets errs drop fifo colls carrier compressed\neth0: 9007199254741092 100 0 0 0 0 0 0 9223372036854775807 100 0 0 0 0 0 0\n",
  )
  let bundle_path = bundle.host_path()?
  let model_path = fp"{bundle_path}/model.jsonl"
  let source = fp"{ctx.core_dir}/btop.xsh".read_text()?
  let output = test.run_xsh(
    ctx,
    source,
    [],
    ["--replay", bundle_path.display(), "--headless", "--dump-model", model_path.display()],
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "btop.xsh",
  )?

  assert output.success, output.stderr
  let model_lines = bundle.read_text(p"model.jsonl")?.split("\n")
  let second_frame = json.decode(model_lines[1])?
  let receive = json.get(second_frame, ["network", "rx_bytes"])?.require(Str)?
  let transmit = json.get(second_frame, ["network", "tx_bytes"])?.require(Str)?
  let interface_receive = json.get(second_frame, ["network", "interfaces", 0, "rx_bytes"])?.require(Str)?
  let start_ticks = json.get(second_frame, ["processes", 0, "start_ticks"])?.require(Str)?
  let per_core_state = json.get(second_frame, ["processes", 0, "cpu_percent_per_core", "state"])?.require(Str)?
  assert receive == "9007199254741092"
  assert transmit == "9223372036854775807"
  assert interface_receive == "9007199254741092"
  assert start_ticks == "9223372036854775807"
  assert per_core_state == "observed"
}

test test_btop_headless_replay_syscall_trace_has_no_child_or_sleep { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("xsht trace --syscalls requires Linux")
    return
  }
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_bundle(
    bundle,
    [{pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 16384, uid: 1000}],
  )
  let source = fp"{ctx.core_dir}/btop.xsh".read_text()?
  let output = test.run_xsht_trace(
    ctx,
    source,
    ["--syscalls", "--trace-top-syscalls", "128"],
    ["--replay", bundle.host_path()?.display(), "--headless"],
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "btop.xsh",
  )?

  assert output.success, output.stderr
  assert "syscall summary" in output.stderr
  assert ! ("execve" in output.stderr)
  assert ! ("fork" in output.stderr)
  assert ! ("vfork" in output.stderr)
  assert ! ("clock_nanosleep" in output.stderr)
  assert ! ("kill" in output.stderr)
  assert ! ("nanosleep" in output.stderr)
}

test test_btop_live_source_syscall_trace_has_no_child_process { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("xsht trace --syscalls requires Linux")
    return
  }
  let source = """
use core.lib.btop_source as source
let root = fs.open_root(p"/")?
defer root.close()
let units = system.execution_units()?
let observation = source.capture(root, "live-trace", time.monotonic()?, units.page_size_bytes, units.clock_ticks_per_second)?
assert observation.source_id == "live-trace"
"""
  let output = test.run_xsht_trace(
    ctx,
    source,
    ["--syscalls", "--trace-top-syscalls", "128"],
    [],
    env: {XSH_MODULE_PATH: ctx.core_dir.parent()},
    name: "btop-live-source-trace.xsh",
  )?

  assert output.success, output.stderr
  assert "syscall summary" in output.stderr
  assert ! ("execve" in output.stderr)
  assert ! ("fork" in output.stderr)
  assert ! ("vfork" in output.stderr)
  assert ! ("kill" in output.stderr)
}

proc run_btop(ctx: TestContext, args: List[Str]) [fs, process, env, error] -> Result[CommandRun, Error] {
  let output = test.run_xsh(
    ctx,
    fp"{ctx.core_dir}/btop.xsh".read_text()?,
    [],
    args,
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "btop.xsh",
  )?
  Ok({status: output.status, stdout: output.stdout, stderr: output.stderr, success: output.success})
}

test test_btop_help_lists_options_and_every_key_binding { |ctx|
  let help = run_btop(ctx, ["--help"])?
  assert help.success, help.stderr
  assert help.stderr == ""
  assert help.stdout.starts_with("usage: btop [--frames N] [--replay BUNDLE")
  for form in ["--frames N", "--replay BUNDLE", "--headless", "--dump-model FILE", "--dump-screen FILE", "-h, --help"] {
    assert f"  {form}" in help.stdout, form
  }

  assert "-- OPTION" in help.stdout
  assert "requires --replay" in help.stdout
  assert "requires --headless" in help.stdout
  assert "schema 3 replay bundle" in help.stdout
  assert ui.key_help() in help.stdout
  for binding in ui.KEY_BINDINGS {
    assert f"  {binding.names}" in help.stdout, binding.names
    assert f" {binding.action}\n" in help.stdout, binding.action
  }

  assert f"{renderer.MIN_COLS}x{renderer.MIN_ROWS}" in help.stdout
  assert f"every {collection_schedule.interval(.Counters) / 1000000000} s" in help.stdout
  assert f"every {collection_schedule.interval(.Gauges) / 1000000000} s" in help.stdout
  assert f"every {collection_schedule.interval(.Inventory) / 1000000000} s" in help.stdout
  assert "no configuration file" in help.stdout

  let short = run_btop(ctx, ["-h", "--not-an-option"])?
  assert short.success, short.stderr
  assert short.stdout == help.stdout
}

test test_btop_cli_rejects_invalid_option_combinations { |ctx|
  for case in [
    {args: ["--frames", "0"], message: "btop: --frames requires a positive integer"},
    {args: ["--frames", "x"], message: "btop: --frames requires a positive integer"},
    {args: ["--headless"], message: "btop: --headless requires --replay"},
    {args: ["--replay", "missing-bundle", "--dump-model", "model.jsonl"], message: "btop: dumps require --headless"},
    {args: ["extra"], message: "btop: unexpected operand"},
  ] {
    let output = run_btop(ctx, case.args)?
    assert output.status == 2, case.message
    assert output.stdout == ""
    assert case.message in output.stderr, output.stderr
  }
}

test test_btop_headless_screen_dump_marks_a_terminal_below_the_minimum { |ctx|
  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_bundle(
    bundle,
    [{pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 16384, uid: 1000}],
  )
  let manifest = bundle.read_text(p"manifest.json")?
  assert "\"rows\":24" in manifest
  bundle.write(p"manifest.json", manifest.replace("\"rows\":24", with: f"\"rows\":{renderer.MIN_ROWS - 1}"))
  let bundle_path = bundle.host_path()?
  let screen_path = fp"{bundle_path}/screen.jsonl"
  let output = run_btop(ctx, ["--replay", bundle_path.display(), "--headless", "--frames", "1", "--dump-screen", screen_path.display()])?
  assert output.success, output.stderr
  let screen = json.decode(bundle.read_text(p"screen.jsonl")?.split("\n")[0])?.require(ScreenDump)?
  assert screen.too_small
  assert screen.height == renderer.MIN_ROWS - 1
  assert screen.width == renderer.MIN_COLS
  assert screen.lines.len() == 1
  assert screen.lines[0].trim() == f"btop: terminal too small (minimum {renderer.MIN_COLS}x{renderer.MIN_ROWS})"
}

proc run_btop_on_terminal(ctx: TestContext, args: List[Str], stdout_terminal: Bool) [fs, process, env, net, error] -> Result[TerminalRun, Error] {
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  unix.set_window_size(24, 80, fd: pty.replica)
  let before = unix.tty_attrs(pty.replica)?
  let root = test.temp_dir(ctx, name: "btop-terminal")?
  let stdout = if stdout_terminal { fp"{pty.name}" } else { fp"{root}/stdout" }
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/btop.xsh".display(), "--"].extend(args)
  let plan = process.command_argv(
    ctx.xsh_bin,
    argv,
    root,
    {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}", TERM: "xterm-256color", LC_ALL: "C.UTF-8"},
    fp"{pty.name}",
    stdout,
    fp"{root}/stderr",
    timeout: 60s,
  )
  let status = process.run(plan)?
  let chunks = collect {
    while "readable" in unix.poll_fd(pty.master, ["readable"], timeout_ms: 200)? {
      let chunk = unix.read_fd(pty.master, 65536)?
      break when chunk.is_empty()
      yield chunk
    }
  }

  let after = unix.tty_attrs(pty.replica)?
  Ok({
    status: status.exit_code()?,
    output: bytes.concat(chunks) as Str,
    stderr: fp"{root}/stderr".read_text()?,
    restored: after == before,
  })
}

test test_btop_interactive_replay_enters_and_restores_the_terminal { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("pseudo-terminal replay is checked on Linux")
    return
  }

  let bundle = fs.tempdir()?
  defer bundle.close()
  fixture.write_b3_bundle(
    bundle,
    [{pid: 42, start_ticks: 1000, cpu_ticks: 10, rss_pages: 16384, uid: 1000}],
  )
  let terminal_run = run_btop_on_terminal(ctx, ["--replay", bundle.host_path()?.display(), "--frames", "1"], true)?
  assert terminal_run.status == 0, terminal_run.stderr
  assert terminal_run.output.starts_with("\u{1b}[?1049h"), terminal_run.output
  assert "CPU" in terminal_run.output
  assert terminal_run.output.ends_with(tui_terminal.cleanup_sequences()), terminal_run.output
  assert terminal_run.restored

  let piped = run_btop_on_terminal(ctx, ["--replay", bundle.host_path()?.display(), "--frames", "1"], false)?
  assert piped.status != 0
  assert "btop requires interactive stdin and stdout terminals" in piped.stderr, piped.stderr
  assert "\u{1b}[?1049h" not in piped.output
  assert piped.restored
}

test test_btop_live_mode_is_refused_off_linux { |ctx|
  guard system.uname()?.sysname != "Linux" else {
    test.skip("live collection runs on Linux")
    return
  }

  let output = run_btop(ctx, [])?
  assert output.status == 1
  assert "btop: live collection is supported on Linux only" in output.stderr
}
