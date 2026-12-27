use lib.kernel_log as log
use lib.syslog_kmsg as kmsg

type AppletRun = {success: Bool, status: Int, stdout: Str, stderr: Str, stdout_bytes: Bytes, stderr_bytes: Bytes}

proc run_applet(ctx: TestContext, argv: List[Str], log: Path) -> AppletRun {
  test.linux_fake(ctx, {log: log, hwclock_epoch_ms: 0, sysctl_value: "42"})
  test.run_script(ctx, fp"{ctx.core_dir}/dmesg.xsh".read_text()?, argv, {XSH_MODULE_PATH: ctx.core_dir}, b"", "dmesg")?
}

test test_dmesg_uses_native_messages_and_rejects_metadata_options { |ctx|
  let log = test.temp_path(ctx, name: "log")
  let output = run_applet(ctx, [], log)
  assert output.success, output.stderr
  assert output.stdout == "xsh dry-run kernel message\n"
  assert "\"op\":\"dmesg\"" in log.read_text()?
  let rejected = run_applet(ctx, ["--read-clear"], log)
  assert ! rejected.success
  assert "not supported" in rejected.stderr
}


pure plain(clock: log.Clock) -> log.Look { log.Look(clock:, decode: false, raw: false, color: false) }

test test_dmesg_notime_removes_only_a_leading_kernel_timestamp {
  let hidden = plain(.Hidden)
  let shown = plain(.Uptime)
  assert log.line_of(log.entry_of_line("[   12.003000] driver ready"), hidden, 0, null)? == "driver ready"
  assert log.line_of(log.entry_of_line("[   12.003000] driver ready"), shown, 0, null)? == "[   12.003000] driver ready"
  assert log.line_of(log.entry_of_line("driver [12.003] ready"), hidden, 0, null)? == "driver [12.003] ready"
  assert log.line_of(log.entry_of_line("[device] ready"), hidden, 0, null)? == "[device] ready"
}

test test_dmesg_spells_letters_and_no_control_characters {
  let hidden = log.Look(clock: .Hidden, decode: false, raw: false, color: false)
  for case in [
    {raw: "[    1.000000] caf\\xc3\\xa9 a\\x5cb", shown: "café a\\b"},
    {raw: "caf\\xc3\\xa9", shown: "café"},
    {raw: "[    1.000000] \\x1b[2J \\x7f \\xc2\\x9b2J", shown: "\\x1b[2J \\x7f \\xc2\\x9b2J"},
  ] {
    let shown = log.line_of(log.entry_of_line(case.raw), hidden, 0, null)?
    assert shown == case.shown, shown
  }
}

proc lines(look: log.Look) [env, error, time] -> Result[Str] {
  let boot = 1767225600000000000
  var before = null
  var out = ""
  for raw in [
    b"6,339,65140900,-;usb 1-1: new device\n SUBSYSTEM=usb\n",
    b"3,340,75469126,-;ata1: failed command\n",
    b"30,341,3675469126,-;logger: a\\x5cb \\xc3\\xa9 \\x1b\n",
  ] {
    guard let record = kmsg.parse(raw) else { fail "no record" }
    let entry = log.entry_of(record)
    out += f"{log.line_of(entry, look, boot, before)?}\n"
    before = entry.at
  }
  Ok(out)
}

# As util-linux 2.39 prints the same records.
test test_dmesg_shows_times_levels_and_colors {
  assert lines(plain(.Uptime))? == "[   65.140900] usb 1-1: new device\n[   75.469126] ata1: failed command\n[ 3675.469126] logger: a\\b é \\x1b\n"
  assert lines(plain(.UptimeAndDelta))? == "[   65.140900 <    0.000000>] usb 1-1: new device\n[   75.469126 <   10.328226>] ata1: failed command\n[ 3675.469126 < 3600.000000>] logger: a\\b é \\x1b\n"
  env ({TZ: "UTC"}) {
    assert lines(plain(.Calendar))?.starts_with("[Thu Jan  1 00:01:05 2026] usb 1-1: new device\n")
    assert lines(plain(.Relative))? == "[Jan 1 00:01] usb 1-1: new device\n[ +10.328226] ata1: failed command\n[Jan 1 01:01] logger: a\\b é \\x1b\n"
    assert lines(plain(.Iso))?.starts_with("2026-01-01T00:01:05,140900+00:00 usb 1-1: new device\n")
  }
  assert lines(log.Look(clock: .Hidden, decode: true, raw: false, color: false))? == "kern  :info  : usb 1-1: new device\nkern  :err   : ata1: failed command\ndaemon:info  : logger: a\\b é \\x1b\n"
  assert lines(log.Look(clock: .Uptime, decode: false, raw: true, color: false))?.starts_with("<6>[   65.140900] usb 1-1: new device\n<3>[   75.469126] ata1")
  assert "\x1b[32m[   75.469126] \x1b[0m\x1b[33mata1: \x1b[0m\x1b[31mfailed command\x1b[0m\n" in lines(log.Look(clock: .Uptime, decode: false, raw: false, color: true))?
}

test test_dmesg_level_lists_name_a_level_or_all_above_or_below_it {
  assert log.numbers_of("err,warn", log.LEVELS, "level")? == [3, 4]
  assert log.numbers_of("err+", log.LEVELS, "level")? == [0, 1, 2, 3]
  assert log.numbers_of("+info", log.LEVELS, "level")? == [6, 7]
  assert log.numbers_of("daemon", log.FACILITIES, "facility")? == [3]
  assert log.numbers_of("loud", log.LEVELS, "level") is Err(_)
}

# The linux fake always permits the read, so this runs against the real host
# and is only meaningful where an unprivileged reader is denied the buffer.
test test_dmesg_reports_a_denied_kernel_buffer_as_a_diagnostic { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("dmesg needs Linux kernel log and privilege primitives")
    return
  }
  if 34 in linux.privileges()?.effective {
    test.skip("CAP_SYSLOG permits reading the kernel buffer")
  }
  let output = test.run_script(ctx, fp"{ctx.core_dir}/dmesg.xsh".read_text()?, [], {XSH_MODULE_PATH: ctx.core_dir}, b"", "dmesg")?
  if output.success { test.skip("the host permits reading the kernel buffer") }
  assert output.status == 1, output.stderr
  assert output.stderr.ends_with(": read kernel buffer failed: Operation not permitted\n"), output.stderr
  assert "traceback" not in output.stderr and "call path" not in output.stderr, output.stderr
  assert output.stdout == ""
}
