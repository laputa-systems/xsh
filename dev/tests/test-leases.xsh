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
