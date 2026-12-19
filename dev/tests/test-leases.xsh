use leases

test test_launch_quarantine_preserves_the_fence_and_clears_after_cleanup { |ctx|
  let root = test.temp_dir(ctx, name: "lease-quarantine")?
  let lease = fp"{root}/native-suite.lock"
  let marker = leases.marker_path(lease)
  let modes: List[leases.QuarantineMode] = [.BoundLease, .FrontendGroup, .LaputaContainer]
  for mode in modes {
    lease.write("")
    let before = fs.stat(lease, follow_symlinks: false)?
    let detail = "owned launch running"
    let expected = f"{leases.UNRESOLVED_PREFIX} util-linux {detail}\n"
    let quarantine = leases.prepare_quarantine(lease, detail, mode)?
    assert lease.read_text()? == expected
    assert marker.read_text()? == expected
    if mode == .BoundLease {
      assert quarantine.lease_dev == before.dev and quarantine.lease_ino == before.ino
    }
    leases.resolve_quarantine(lease, quarantine, mode)
    assert lease.read_text()? == ""
    assert ! marker.exists()?
    assert fs.stat(lease, follow_symlinks: false)?.ino == before.ino
  }
}

test test_prepublication_marker_write_failure_removes_its_sibling { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("requires Linux"); return }
  let root = test.temp_dir(ctx, name: "lease-write-failure")?
  let lease = fp"{root}/native-suite.lock"
  let script = fp"{root}/fail-write.xsh"
  lease.write("")
  script.write(r"""
use leases

let lease = Path(args[0])
match leases.prepare_quarantine(lease, "write limit", .BoundLease) {
  Ok(_) => exit 9
  Err(error) => {
    assert error.errno == 27, error.message
    print "expected file size error"
  }
}
""")
  let dev = ctx.file.parent().parent().resolve()?
  # EFBIG from an ordinary write, rather than termination on SIGXFSZ.
  let wrapper = r"""
trap "" XFSZ && ulimit -f 0 && exec "$@"
"""
  let reply = env ({XSH_MODULE_PATH: dev}) {
    run.capture --text /bin/sh -c $wrapper sh $ctx.xsh_bin $script -- $lease
  }?
  assert reply.status.shell_code()? == 0, reply.stderr
  assert reply.stdout == "expected file size error\n"
  assert reply.stderr.is_empty(), reply.stderr
  assert lease.read_text()? == ""
  assert ! leases.marker_path(lease).exists()?
  let remaining = collect {
    for entry in fs.children(root)? {
      yield entry.path.name()
    }
  }
  assert remaining.len() == 2 and "fail-write.xsh" in remaining and "native-suite.lock" in remaining, remaining.join(", ")
}

test test_marker_conflict_preserves_the_old_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "lease-marker-conflict")?
  let lease = fp"{root}/native-suite.lock"
  let marker = leases.marker_path(lease)
  lease.write("")
  marker.write("previous marker")
  match leases.prepare_quarantine(lease, "new marker", .BoundLease) {
    Ok(_) => test.fail("an existing marker was replaced")
    Err(error) => assert error.errno == 17, error.message
  }
  assert marker.read_text()? == "previous marker"
  assert lease.read_text()? == ""
  assert (fs.children(root)? |> count()) == 2
}


test test_native_cleanup_marker_conflict_preserves_both_locks_and_files { |ctx|
  let root = test.temp_dir(ctx, name: "native-marker-conflict")?
  fp"{root}/.git".mkdir()
  let held = leases.native_lease(root)?
  let marker = leases.marker_path(held.native)
  let identity = fs.lock_identity(held.suite)?
  marker.write("previous marker")
  match leases.mark_cleanup_unresolved(held, "new marker") {
    Ok(_) => test.fail("an existing native marker was replaced")
    Err(failure) => assert failure.errno == 17, failure.message
  }
  assert marker.read_text()? == "previous marker"
  assert held.native.read_text()? == "" and held.performance.path.read_text()? == ""
  assert fs.lock_identity(held.suite)? == identity
  assert fs.lock(held.native, nonblocking: true) is Err(is WouldBlock)
  assert fs.lock(held.performance.path, nonblocking: true) is Err(is WouldBlock)
}
