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
