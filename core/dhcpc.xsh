#!/bin/xsh
use lib.dhcp_client as client
use lib.dhcp_live as live
use lib.dhcp_wire as wire

error DhcpcError = Usage : Usage

pure notify_descriptor(raw: Result[Str, Error]) -> Int? {
  if let Ok(text) = raw {
    if let Ok(descriptor) = text.parse_int() {
      return descriptor
    }
  }
  null
}

## Supervised DHCPv4 client for one interface. It runs in the foreground, takes
## the interface lock, reports readiness on NOTIFY_FD once the interface is
## resolved, the lock is held and its sockets are open, and runs until it is
## stopped. With --once it acquires one lease, configures it and exits; the
## lease is then not renewed and expires unmanaged. The --seconds limit must
## fit in signed milliseconds.
##
## Run one client per interface under a supervisor such as xinit, not as PID 1;
## a second client for the same interface refuses to start. The client changes
## only the addresses and routes it configured and the interface MTU the server
## offered, recorded in a versioned lease file under --lease-dir. It withdraws
## them route by route, and restores the earlier MTU unless something else has
## changed it since. Its resolver
## contribution under --run-dir is merged with --static-file into
## --resolv-dir/--resolv-name; a file there that it did not write, or a
## symlink, is reported and never replaced. It publishes its state as JSON in
## RUN_DIR/INTERFACE.status, with counters and the last trouble, and takes
## down, up or stop on the datagram socket RUN_DIR/INTERFACE.control.
cli main(
  interface: Str,
  lease_dir = p"/var/lib/dhcpc",
  run_dir = p"/run/dhcpc",
  resolv_dir = p"/etc",
  resolv_name = "resolv.conf",
  static_file = p"/etc/dhcpc/resolv.static",
  metric: UInt = 100,
  once = false,
  seconds: UInt = 10,
) [fs, process, net, env, time, error, io] {
  let settings = {...live.default_settings(interface), lease_dir: lease_dir, run_dir: run_dir, resolv_dir: resolv_dir, resolv_name: resolv_name, static_path: static_file, metric: metric}
  if once {
    return Err(DhcpcError.Usage("--seconds is too large to represent in milliseconds")) when seconds > 9223372036854775807 / 1000
    let session = live.supervise(settings, .OneShot(seconds * 1000), null)?
    guard let lease = session.machine.lease else { return }
    print f"address={wire.ip_text(lease.address)}/{lease.prefix} server={wire.ip_text(lease.server)} lease={lease.lease_secs}s"
  } else {
    let notify = notify_descriptor(e"NOTIFY_FD")
    let _ = live.supervise(settings, .Supervised, notify)?
  }
}
