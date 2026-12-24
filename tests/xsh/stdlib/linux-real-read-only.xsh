##! Real Linux host-surface contract ported from tests/runtime/linux.rs.
##! Use the real Linux provider, not linux_fake. Writable paths belong to the
##! private scratch directory. The final network requests have invalid names
##! or addresses and cannot alter a real interface or route.

test test_linux_real_read_only_surfaces_work_in_container { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires the real Linux provider")
    return
  }
  test.timeout(ctx, 10s)
  tempdir root {
    let source = fp"{root}/source.bin"
    let dest = fp"{root}/dest.bin"
    let copy = fp"{root}/copy.bin"
    source.write(b"abcdef")
    copy.write(b"------")

    linux.read_device(source, dest, bytes: 3)
    linux.write_device(copy, source)
    assert dest.read_bytes()? == b"abc"
    assert copy.read_bytes()? == b"abcdef"
    assert linux.meminfo()?.total > 0
    let modules = linux.modules()?.collect()
    assert modules.len() >= 0
    assert linux.is_mountpoint(p"/")?
    assert linux.disk_usage(p"/")?.collect()[0].total > 0
    let all_usage = linux.disk_usage()?.collect()
    assert ! all_usage.is_empty()
    assert linux.root_device()?.trim() != ""
    let sysctl_value = linux.sysctl_get("kernel.ostype")?
    assert sysctl_value != ""
    match linux.loop_list() {
      Ok(loops) => {
        assert (loops |> count()) >= 0
      }
      Err(err) => {
        test.error_kind(err, "linux-loop")
      }
    }
    let open_files = linux.open_files(process.current_pid()?)?.collect()
    assert (open_files |> count()) >= 0

    match linux.file_attrs(source) {
      Ok(attrs) => {
        match linux.set_file_attrs(source, attrs.flags) {
          Ok(_) => {}
          Err(err) => {
            test.error_kind(err, "linux-file-attrs")
          }
        }
      }
      Err(err) => {
        test.error_kind(err, "linux-file-attrs")
      }
    }

    match linux.file_version(source) {
      Ok(version) => {
        match linux.set_file_version(source, version) {
          Ok(_) => {}
          Err(err) => {
            test.error_kind(err, "linux-file-version")
          }
        }
      }
      Err(err) => {
        test.error_kind(err, "linux-file-version")
      }
    }

    test.error_kind(linux.link_up("bad/interface"), "linux-link-up")
    test.error_kind(linux.set_ipv4_address("lo", "not-an-ip", "255.255.255.0"), "linux-set-ipv4-address")
    test.error_kind(linux.add_default_ipv4_route("not-an-ip"), "linux-add-default-ipv4-route")
  }
}
