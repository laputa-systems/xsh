use tests.support.dhcp_scenario as scenario

test test_namespace_setup_refusal_requires_exact_spawn_diagnostic {
  for text in [
    "write failed /proc/self/setgroups: Permission denied",
    "unshare failed: Operation not permitted",
    "unshare failed: Permission denied",
  ] {
    assert scenario.namespace_setup_refused(true, text)
    assert ! scenario.namespace_setup_refused(false, text)
    assert ! scenario.namespace_setup_refused(true, text + ": unrelated")
  }
  assert ! scenario.namespace_setup_refused(true, "cannot find scenario input")
  assert ! scenario.namespace_setup_refused(true, "Operation not permitted")
}

test test_dhcp_scenario_driver_failure_is_not_a_namespace_skip { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("DHCP scenarios require Linux namespaces"); return }
  let root = test.temp_dir(ctx, name: "dhcp-driver-failure")?
  let log = fp"{root}/driver.log"
  let plan = process.command_argv("sh", ["sh", "-c", "printf 'cannot find scenario input\\n'; exit 3"], root, {LC_ALL: "C"}, b"", log, log, timeout: 5s)
  let outcome = linux.run_in_namespaces(plan, unshare: ["user", "mnt", "net"], map_root_user: true)
  if let Err(failure) = outcome {
    assert scenario.namespace_setup_refused(failure is ProcessError.Spawn, failure.message), failure.message
    test.skip("the kernel refuses user, mount and network namespaces")
    return
  }
  assert log.read_text()? == "cannot find scenario input\n"
  if let Err(failure) = scenario.classify_driver("broken-input", root, log, outcome) {
    assert failure.message == "scenario broken-input failed (3): cannot find scenario input\n", failure.message
  } else {
    assert false, "a failed driver was accepted or skipped"
  }
  if let Err(failure) = scenario.classify_driver("broken-input", root, log, outcome, aborted: true) {
    assert failure.message == "scenario broken-input was not killed (3): cannot find scenario input\n", failure.message
  } else {
    assert false, "a failed abort driver was accepted or skipped"
  }
}

test test_dhcp_route_netlink_probe_reports_only_its_actual_socket_refusal { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("DHCP scenarios require Linux namespaces"); return }
  let root = test.temp_dir(ctx, name: "dhcp-probe-receipt")?
  let out = fp"{root}/probe.out"
  let err = fp"{root}/probe.err"
  let probe_file = fp"{ctx.core_dir}/tests/support/dhcp_route_probe.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, probe_file], root, {LC_ALL: "C"}, b"", out, err, timeout: 5s)
  let outcome = linux.run_in_namespaces(plan, unshare: ["user", "mnt", "net"], map_root_user: true)
  let reason = scenario.route_netlink_unavailable(ctx, true)?
  match outcome {
    Err(failure) => {
      assert scenario.namespace_setup_refused(failure is ProcessError.Spawn, failure.message), failure.message
      assert reason == "the kernel refuses user, mount and network namespaces"
    }
    Ok(status) => {
      let output = out.read_text()?
      let diagnostics = err.read_text()?
      if status.exited_with(0) {
        assert output == "" and diagnostics == ""
        assert reason == null
      } else {
        assert scenario.route_probe_refused(status, output, diagnostics), output + diagnostics
        assert reason == "the kernel refuses route netlink sockets"
      }
    }
  }

  let fake = process.run(process.command_argv("sh", ["sh", "-c", "exit 92"], root, {LC_ALL: "C"}, b"", out, err))?
  let success = process.run(process.command_argv("true", ["true"], root, {LC_ALL: "C"}, b"", out, err))?
  let receipt = "DHCP route netlink refused\n"
  assert scenario.route_probe_refused(fake, receipt, "")
  assert ! scenario.route_probe_refused(success, receipt, "")
  assert ! scenario.route_probe_refused(fake, receipt + "unrelated\n", "")
  assert ! scenario.route_probe_refused(fake, "", "")
  assert ! scenario.route_probe_refused(fake, receipt, "Operation not permitted")

  # Reserved probe text is not special in the ordinary scenario driver.
  out.write(receipt)
  if let Err(failure) = scenario.classify_driver("unexpected", root, out, Ok(fake)) {
    assert failure.message == "scenario unexpected failed (92): " + receipt, failure.message
  } else {
    assert false, "a driver impersonated the capability probe"
  }
}

test test_dhcp_scenario_namespace_launch_classifies_actual_setup_results { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("DHCP scenarios require Linux namespaces"); return }
  let root = test.temp_dir(ctx, name: "dhcp-launch-refusal")?
  let log = fp"{root}/driver.log"
  let plan = process.command_argv("true", ["true"], root, {LC_ALL: "C"}, b"", log, log, timeout: 5s)
  let outcome = linux.run_in_namespaces(plan, unshare: ["mnt", "net"])
  match outcome {
    Err(failure) => {
      assert scenario.namespace_setup_refused(failure is ProcessError.Spawn, failure.message), failure.message
      match scenario.classify_driver("refused", root, log, outcome)? {
        scenario.Unavailable(_) => {}
        scenario.Ran(_) => assert false, "a refused setup was accepted"
      }
    }
    Ok(status) => {
      assert status.exited_with(0)
      match scenario.classify_driver("capable", root, log, outcome)? {
        scenario.Ran(_) => {}
        scenario.Unavailable(_) => assert false, "a capable setup was skipped"
      }
    }
  }
  let invalid = linux.run_in_namespaces(plan, unshare: ["bogus"])
  for aborted in [false, true] {
    test.error_kind(scenario.classify_driver("invalid", root, log, invalid, aborted:), "invalid-argument")
  }
}
