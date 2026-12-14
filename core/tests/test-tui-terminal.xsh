use core.lib.tui_terminal as terminal
use support.requires

test test_tui_terminal_cleanup_sequence_closes_every_mode {
  assert terminal.cleanup_sequences() == "\u{1b}[0m\u{1b}[?2026l\u{1b}[?2004l\u{1b}[?25h\u{1b}[?1049l"
}

test test_tui_terminal_hand_off_writes_pending_bytes_to_the_parent_descriptor { |ctx|
  let source = """
use core.lib.tui_input as input
use core.lib.tui_terminal as terminal
let prefix = bytes.from_ints([27, 91]) ?? b""
let decoded = input.push(input.initial(), prefix, 10)
let pending = input.unconsumed(decoded.state)
assert pending == prefix
assert terminal.hand_off(pending)?
"""
  let output = test.run_xsh(
    ctx,
    source,
    env: {
      XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}",
      XSH_TUI_INPUT_FD: "1",
    },
    name: "tui-handoff.xsh",
  )?
  assert output.success, output.stderr
  assert output.stdout_bytes == b"\x1b["
}

test test_tui_terminal_hand_off_without_a_parent_descriptor_is_a_no_op { |ctx|
  let source = """
use core.lib.tui_terminal as terminal
assert terminal.hand_off(b"x")? == false
"""
  let output = test.run_xsh(
    ctx,
    source,
    env: {
      XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}",
      XSH_TUI_INPUT_FD: "",
    },
    name: "tui-handoff-unset.xsh",
  )?
  assert output.success, output.stderr
  assert output.stdout_bytes == b""
}

test test_tui_terminal_rejects_an_invalid_parent_descriptor { |ctx|
  let source = """
use core.lib.tui_terminal as terminal
assert terminal.hand_off(b"x") is Err(_)
"""
  let output = test.run_xsh(
    ctx,
    source,
    env: {
      XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}",
      XSH_TUI_INPUT_FD: "not-a-number",
    },
    name: "tui-handoff-invalid.xsh",
  )?
  assert output.success, output.stderr
}

# Runs `source`, saved under `root`, with its stdin on the replica of `pty`,
# its stdout in `stdout` and its stderr in `stderr`.
proc run_on_pty(ctx: TestContext, pty: UnixPty, source: Str, root: Path, stdout: Path, stderr: Path, name: Str) [fs, process, error] -> Result[Status] {
  let script = fp"{root}/{name}"
  script.write(source)
  let module_path = f"{ctx.core_dir}:{ctx.core_dir.parent()}"
  let status = run.status env XSH_MODULE_PATH=$module_path sh -c "exec \"$0\" \"$1\" < \"$2\" > \"$3\" 2> \"$4\"" ${ctx.xsh_bin} $script ${pty.name} $stdout $stderr
  Ok(status)
}

test test_tui_terminal_enter_and_leave_restore_the_saved_attributes { |ctx|
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let before = unix.tty_attrs(pty.replica)?
  let root = test.temp_dir(ctx, name: "tui-enter-leave")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  # Darwin sets PENDIN when canonical mode returns and clears it at the next read. It marks input
  # to retype, not a terminal mode, so the saved attributes are compared without it.
  let source = """
use core.lib.tui_terminal as terminal
let pending = if system.uname()?.sysname == "Darwin" { 536870912 } else { 0 }
let saved = unix.tty_attrs(0)?
let session = terminal.enter()?
assert session.attrs == saved
assert unix.tty_attrs(0)? == unix.tty_mode(saved, "raw")?
assert unix.tty_attrs(0)? != saved
terminal.leave(session)?
let restored = unix.tty_attrs(0)?
assert restored.lflag.clear_bits(pending) == saved.lflag.clear_bits(pending)
assert {...restored, lflag: saved.lflag} == saved
"""
  let status = run_on_pty(ctx, pty, source, root, out, err, "tui-enter-leave.xsh")?
  assert status.exited_with(0), err.read_text()?
  assert out.read_text()? == "\u{1b}[?1049h\u{1b}[?25l\u{1b}[?2004h\u{1b}[2J\u{1b}[H" + terminal.cleanup_sequences()
  let pending = if system.uname()?.sysname == "Darwin" { 536870912 } else { 0 }
  let after = unix.tty_attrs(pty.replica)?
  assert after.lflag.clear_bits(pending) == before.lflag.clear_bits(pending)
  assert {...after, lflag: before.lflag} == before
}

test test_tui_terminal_restore_attempts_every_step_and_returns { |ctx|
  requires.host_path(p"/dev/full", "/dev/full is not available")
  let pty = unix.open_pty()?
  defer unix.close_fd(pty.master)
  defer unix.close_fd(pty.replica)
  let before = unix.tty_attrs(pty.replica)?
  let root = test.temp_dir(ctx, name: "tui-restore")?
  let err = fp"{root}/stderr"
  let source = """
use core.lib.tui_terminal as terminal
let session = terminal.Session(attrs: unix.tty_attrs(0)?)
unix.set_tty_attrs(unix.tty_mode(session.attrs, "raw")?, fd: 0)?
terminal.restore(session)
io.write_stderr("after\\n")
"""
  # The write step fails on /dev/full; the attribute step before it still runs.
  let status = run_on_pty(ctx, pty, source, root, p"/dev/full", err, "tui-restore-full.xsh")?
  assert status.exited_with(0), err.read_text()?
  assert err.read_text()? == "after\n"
  assert unix.tty_attrs(pty.replica)? == before
}

test test_tui_terminal_restore_writes_the_sequences_when_the_attributes_fail { |ctx|
  let root = test.temp_dir(ctx, name: "tui-restore-pipe")?
  let input = test.temp_file(ctx, name: "tui-restore-input", contents: b"")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let source = """
use core.lib.tui_terminal as terminal
let pty = unix.open_pty()?
let session = terminal.Session(attrs: unix.tty_attrs(pty.replica)?)
terminal.restore(session)
io.write_stderr("after\\n")
"""
  let script = fp"{root}/tui-restore-pipe.xsh"
  script.write(source)
  let module_path = f"{ctx.core_dir}:{ctx.core_dir.parent()}"
  # Standard input is a regular file, so the attribute step fails.
  let status = run.status env XSH_MODULE_PATH=$module_path sh -c "exec \"$0\" \"$1\" < \"$2\" > \"$3\" 2> \"$4\"" ${ctx.xsh_bin} $script $input $out $err
  assert status.exited_with(0), err.read_text()?
  assert out.read_text()? == terminal.cleanup_sequences()
  assert err.read_text()? == "after\n"
}
