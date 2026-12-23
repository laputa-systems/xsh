##! Skips for native tests whose fixture needs a host facility macOS or a
##! restricted Linux host lacks. Each skip names the missing facility.

## Skips the calling test where the filesystem refuses file names that are
## not valid UTF-8 (EILSEQ, as APFS does).
export proc raw_filenames(ctx: TestContext) [fs, error] -> Result[Unit, Error] {
  let dir = test.temp_dir(ctx, name: "raw-filename-probe")?
  let probe = bytes.concat([dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
  }
}

## Skips the calling test on a host whose kernel is not Linux.
export proc linux_kernel(reason: Str) [env, error] -> Result[Unit, Error] {
  if system.uname()?.sysname != "Linux" { test.skip(reason) }
}

## Skips the calling test where the host lacks `required`.
export proc host_path(required: Path, reason: Str) [fs, error] -> Result[Unit, Error] {
  if ! required.exists() { test.skip(reason) }
}

## Skips the calling test where the filesystem does not keep an explicit
## access time on a recently written file or changes it when the file is
## written again, as APFS does.
export proc stable_atime(ctx: TestContext) [fs, time, error] -> Result[Unit, Error] {
  let dir = test.temp_dir(ctx, name: "atime-probe")?
  let recently_written = fp"{dir}/recently-written"
  let rewritten = fp"{dir}/rewritten"
  let expected_atime = 1420115640000000000
  let expected_mtime = 1420202040000000000
  recently_written.write("initial")
  rewritten.write("initial")
  fs.set_times(recently_written, atime_ns: expected_atime, mtime_ns: expected_mtime)
  fs.set_times(rewritten, atime_ns: expected_atime, mtime_ns: expected_mtime)
  rewritten.write("modified")
  var rewritten_changed = false
  for _ in range(300) {
    time.sleep(5ms)
    if fs.stat(recently_written)?.atime_ns != expected_atime {
      assert fs.stat(recently_written)?.mtime_ns == expected_mtime, "the probe's modification time also changed"
      return test.skip("the filesystem replaces an explicit access time on a recently written file")
    }
    if fs.stat(rewritten)?.atime_ns != expected_atime {
      rewritten_changed = true
    }
  }
  if rewritten_changed {
    assert fs.stat(rewritten)?.mtime_ns != expected_mtime, "writing the probe did not change its modification time"
    return test.skip("the filesystem changes access time when a file is written")
  }
  Ok(())
}

## The namespace API reports a failed setup as a typed spawn error. Its
## current contract includes the failed step in the message, but has no
## separate step/errno fields. Never interpret a launched child's exit
## status or output as an unavailable namespace.
export pure mapped_user_namespace_refused(outcome: Result[Status, Error]) -> Bool {
  if let Err(failure) = outcome {
    return failure is ProcessError.Spawn and failure.message in [
      "write failed /proc/self/setgroups: Permission denied",
      "unshare failed: Operation not permitted",
      "unshare failed: Permission denied",
    ]
  }

  false
}

## Probe the mapped user namespace used by `unshare -r` without running
## the applet under test. On a capable host an applet failure must fail.
export proc mapped_user_namespace(ctx: TestContext) [fs, process, env, error] -> Result[Bool, Error] {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("the kernel refuses unprivileged user namespaces")
    return false
  }
  let root = test.temp_dir(ctx, name: "mapped-user-namespace")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let plan = process.command_argv("true", ["true"], root, {LC_ALL: "C"}, b"", out, err, timeout: 20s)
  let outcome = linux.run_in_namespaces(plan, unshare: ["user"], map_root_user: true, propagation: "unchanged")
  if mapped_user_namespace_refused(outcome) {
    test.skip("the kernel refuses unprivileged user namespaces")
    return false
  }

  let status = outcome?
  assert status.exited_with(0) and out.read_text()? == "" and err.read_text()? == "", f"mapped user namespace probe failed ({status.shell_code()?}): {out.read_text()?}{err.read_text()?}"
  true
}
