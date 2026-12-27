use core.lib.system_control as control

type AppletRun = {success: Bool, status: Int, stdout: Str, stderr: Str, stdout_bytes: Bytes, stderr_bytes: Bytes}

proc run_applet(ctx: TestContext, argv: List[Str], log: Path) -> AppletRun {
  test.linux_fake(ctx, {log: log, hwclock_epoch_ms: 0, sysctl_value: "42"})
  test.run_script(ctx, fp"{ctx.core_dir}/sysctl.xsh".read_text()?, argv, {XSH_MODULE_PATH: ctx.core_dir}, b"", "sysctl")?
}

test test_sysctl_reads_writes_and_loads_configuration_through_native_keys { |ctx|
  let root = test.temp_dir(ctx, name: "sysctl")?
  let log = fp"{root}/log"
  let read = run_applet(ctx, ["-n", "kernel.pid_max"], log)
  assert read.success, read.stderr
  assert read.stdout == "42\n"
  let write = run_applet(ctx, ["-q", "-w", "net.ipv4.ip_forward=1"], log)
  assert write.success, write.stderr
  assert write.stdout == ""
  let config = fp"{root}/config"
  config.write("# comment\nnet.ipv4.ip_forward = 0\n; comment\n-kernel.pid_max = 32768\n")
  let load = run_applet(ctx, ["-p", config.display()], log)
  assert load.success, load.stderr
  assert load.stdout == "net.ipv4.ip_forward = 0\nkernel.pid_max = 32768\n", load.stdout
  assert "\"op\":\"sysctl_set\"" in log.read_text()?
  assert "\"key\":\"kernel.pid_max\"" in log.read_text()?
}

test test_sysctl_bad_assignment_fails_before_any_write { |ctx|
  let log = test.temp_path(ctx, name: "sysctl-invalid")
  let result = run_applet(ctx, ["-w", "valid.key=1", "missing-value"], log)
  assert ! result.success
  assert ! log.exists()?
}


test test_sysctl_preserves_interleaved_operand_order { |ctx|
  let log = test.temp_path(ctx, name: "sysctl-order")
  let result = run_applet(ctx, ["kernel.pid_max=7", "kernel.pid_max"], log)
  assert result.success, result.stderr
  let lines = log.read_lines()?.collect()
  assert "sysctl_set" in lines[0]
  assert "sysctl_get" in lines[1]
}

type RealRun = {status: Int, stdout: Str, stderr: Str}

proc real(ctx: TestContext, argv: List[Str]) -> RealRun {
  let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/sysctl.xsh" -- @(argv)
  {status: result.status.exit_code() ?? -1, stdout: result.stdout, stderr: result.stderr}
}

test test_sysctl_shows_every_setting_and_those_that_match { |ctx|
  guard p"/proc/sys/net/ipv4".exists() else { test.skip("needs Linux's settings"); return }
  let all = real(ctx, ["-a"])
  assert all.status == 0
  # Without the rights of root some settings can't be read, and each is named.
  for line in all.stderr.lines() { assert rx"^sysctl(-[0-9]+)?: permission denied on key ".matches(line), line }
  let ostype = "kernel.ostype = Linux\n"
  assert ostype in all.stdout
  let names = real(ctx, ["-aN"]).stdout.lines().collect()
  assert names == (names |> sort() |> collect())
  assert "net.ipv4.route.flush" not in names, "a setting that can only be written"

  assert real(ctx, ["-a", "-r", "^kernel\\.ostype$"]).stdout == ostype
  assert real(ctx, ["kernel.ost*"]).stdout == ostype
  assert real(ctx, ["kernel/ostype", "-n"]).stdout == "Linux\n"
  let loopback = real(ctx, ["net.ipv4.conf.lo"]).stdout
  assert "net.ipv4.conf.lo.forwarding = " in loopback and "net.ipv4.conf.all" not in loopback, loopback
  assert real(ctx, ["net.ipv4.conf.lo", "-Nr", "\\.forwarding"]).stdout == "net.ipv4.conf.lo.forwarding\n"
}

test test_sysctl_says_which_setting_is_missing_and_goes_on { |ctx|
  guard p"/proc/sys/net/ipv4".exists() else { test.skip("needs Linux's settings"); return }
  let missing = real(ctx, ["no.such", "kernel.ostype"])
  assert missing == {
    status: 1,
    stdout: "kernel.ostype = Linux\n",
    stderr: "sysctl: cannot stat /proc/sys/no/such: No such file or directory\n",
  }
  assert real(ctx, ["-e", "no.such"]) == {status: 0, stdout: "", stderr: ""}
  let broken = real(ctx, ["kernel..x"])
  assert broken.status == 1 and broken.stderr == "sysctl: invalid sysctl key: kernel..x\n", broken.stderr
}

test test_sysctl_applies_wildcards_but_not_over_a_line_of_its_own { |ctx|
  guard p"/proc/sys/net/ipv4".exists() else { test.skip("needs Linux's settings"); return }
  let root = test.temp_dir(ctx, name: "sysctl-wild")?
  let config = fp"{root}/wild.conf"
  config.write("net.ipv4.conf.*.rp_filter = 2\n-net.ipv4.conf.all.rp_filter\nnet.ipv4.conf.lo.rp_filter=1\nbroken\n-no.such = 1\nkernel/domainname = a b\n")
  let shown = real(ctx, ["--dry-run", "-p", config.display(), "-r", "conf.(all|default|lo)|domain|such"])
  assert shown == {
    status: 1,
    stdout: "net.ipv4.conf.default.rp_filter = 2\nnet.ipv4.conf.lo.rp_filter = 1\nkernel.domainname = a b\n",
    stderr: f"sysctl: {config}(4): invalid syntax, continuing...\n",
  }
}

test test_sysctl_names_keep_the_dots_of_an_interface {
  for key in ["net.ipv4.conf.eth0/100.forwarding", "net/ipv4/conf/eth0.100/forwarding"] {
    let path = control.setting_path(key)?
    assert path == "net/ipv4/conf/eth0.100/forwarding"
    assert control.setting_key(path) == "net.ipv4.conf.eth0/100.forwarding"
  }
  for wrong in ["", ".a", "a.", "a..b", "a/../b", "/a"] { assert control.setting_path(wrong) is Err(_), wrong }
}

test test_sysctl_system_files_go_by_name_and_the_first_directory_wins { |ctx|
  let root = test.temp_dir(ctx, name: "sysctl-system")?
  for name in ["etc/sysctl.d/50-own.conf", "etc/sysctl.d/90-both.conf", "usr/lib/sysctl.d/10-first.conf", "usr/lib/sysctl.d/90-both.conf", "usr/lib/sysctl.d/README", "etc/sysctl.conf"] {
    let file = root / name
    file.parent.mkdir()
    file.write("")
  }
  assert [f"{file.relative_to(root)?}" for file in control.system_configuration(root)?] == [
    "usr/lib/sysctl.d/10-first.conf",
    "etc/sysctl.d/50-own.conf",
    "etc/sysctl.d/90-both.conf",
    "etc/sysctl.conf",
  ]
}
