# Loopback-only tests of the Linux socket, netlink, and ioctl boundary. Every
# socket lives in this process's own network namespace and nothing here
# reconfigures an interface.

use core.lib.net_state

pure errno_of(result: Result[Any, Error]) -> Int {
  if let Err(failure) = result {
    return failure.errno ?? -1
  } else {
    return 0
  }
}

proc loopback_udp() [process, net, error] -> Result[Int, Error] {
  let c = linux.net_constants()
  let fd = linux.socket(c.AF_INET, c.SOCK_DGRAM)?
  linux.bind(fd, {family: "inet", address: "127.0.0.1", port: 0})
  Ok(fd)
}

type Attribute = {kind: Int, data: Bytes}

# Splits netlink attributes that follow a fixed header of `start` bytes.
proc attributes(payload: Bytes, start: Int) [error] -> Result[List[Attribute]] {
  var offset = start
  let found: List[Attribute] = collect {
    while offset + 4 <= payload.len() {
      let length = bytes.unpack_le(payload, 2, offset)?
      let kind = bytes.unpack_le(payload, 2, offset + 2)?
      break when length < 4 or offset + length > payload.len()
      yield {kind: kind, data: payload[offset + 4..offset + length]}
      offset += (length + 3) / 4 * 4
    }
  }
  Ok(found)
}

# The host's own netlink snapshot, retried because a loaded or sandboxed
# kernel can refuse part of a multi-request dump; the comparisons below need
# a snapshot taken without a failed object.
proc settled_dump() [process, error] -> Result[LinuxNetworkDump] {
  var attempt = 0
  while attempt < 20 {
    let dump = linux.network_dump()?
    return Ok(dump) when dump.state == "complete"
    attempt += 1
  }
  test.skip("linux.network_dump never completed on this host")
  Ok(linux.network_dump()?)
}

proc interface_names(replies: List[LinuxNetlinkMessage]) [error] -> Result[List[Str]] {
  let names = collect {
    for reply in replies {
      for attribute in attributes(reply.payload, 16)? {
        yield attribute.data.slice(0, attribute.data.len() - 1) as Str when attribute.kind == 3
      }
    }
  }
  Ok(names)
}

# A `struct ifreq` name field: the interface name padded to IFNAMSIZ.
proc ifname(name: Str) [error] -> Result[Bytes] {
  bytes.concat([bytes.from_text(name), bytes.zero(16 - name.byte_len())?])
}

test test_net_constants_name_the_kernel_abi {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  assert c.AF_INET == 2 and c.AF_INET6 == 10 and c.AF_NETLINK == 16
  assert c.SOCK_STREAM == 1 and c.SOCK_DGRAM == 2 and c.SOCK_RAW == 3
  assert c.SOCK_CLOEXEC == 0o2000000 and c.SOCK_NONBLOCK == 0o4000
  assert c.NLM_F_DUMP == c.NLM_F_ROOT.bit_or(c.NLM_F_MATCH)
  assert c.SIOCGIFFLAGS == 35091 and c.SIOCETHTOOL == 35142
  assert c.IFREQ_SIZE == 40 and c.ARPREQ_SIZE == 68
  assert c.ICMP_FILTER == 1 and c.TCP_NODELAY == 1 and c.IPV6_V6ONLY == 26
}

test test_tcp_echo_over_loopback {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let server = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(server)
  linux.setsockopt_int(server, c.SOL_SOCKET, c.SO_REUSEADDR, 1)
  assert linux.getsockopt_int(server, c.SOL_SOCKET, c.SO_REUSEADDR)? == 1
  assert linux.getsockopt_int(server, c.SOL_SOCKET, c.SO_ACCEPTCONN)? == 0
  linux.bind(server, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(server, 4)
  assert linux.getsockopt_int(server, c.SOL_SOCKET, c.SO_ACCEPTCONN)? == 1
  let local = linux.getsockname(server)?
  assert local.family == "inet" and local.address == "127.0.0.1"
  assert local.port > 0
  assert local.raw.len() == 16

  let client = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(client)
  linux.setsockopt_int(client, c.IPPROTO_TCP, c.TCP_NODELAY, 1)
  linux.connect(client, local)
  assert linux.getpeername(client)? == local

  let accepted = linux.accept(server)?
  defer unix.close_fd(accepted.fd)
  assert accepted.fd > 2
  assert accepted.peer == linux.getsockname(client)?

  assert unix.write_fd(client, bytes.from_text("hello, socket"))? == 13
  assert unix.poll_fd(accepted.fd, ["readable"], 1000)? == ["readable"]
  let request = unix.read_fd(accepted.fd, 64)?
  assert request == bytes.from_text("hello, socket")
  assert linux.sendto(accepted.fd, request)? == 13

  let reply = linux.recvfrom(client, 64)?
  assert reply.data == request
  assert reply.address.family == "unspec"
  assert reply.control == []

  linux.shutdown(client, c.SHUT_WR)
  assert unix.read_fd(accepted.fd, 64)?.is_empty()
}

test test_udp_exchange_reports_sender_truncation_and_ttl {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let receiver = loopback_udp()?
  defer unix.close_fd(receiver)
  let sender = loopback_udp()?
  defer unix.close_fd(sender)
  linux.setsockopt_int(receiver, c.SOL_IP, c.IP_RECVTTL, 1)
  linux.setsockopt_int(sender, c.SOL_IP, c.IP_TTL, 17)
  assert linux.getsockopt_int(sender, c.SOL_IP, c.IP_TTL)? == 17

  let target = linux.getsockname(receiver)?
  assert linux.sendto(sender, bytes.from_text("datagram"), target)? == 8
  assert unix.poll_fd(receiver, ["readable"], 1000)? == ["readable"]
  let got = linux.recvfrom(receiver, 4)?
  assert got.data == bytes.from_text("data")
  assert got.flags.bit_and(c.MSG_TRUNC) != 0
  assert got.address == linux.getsockname(sender)?

  let ttl = [m for m in got.control if m.level == c.SOL_IP and m.type == c.IP_TTL]
  assert ttl.len() == 1
  assert bytes.unpack_le(ttl[0].data, 4)? == 17

  # Without MSG_TRUNC in the buffer the whole datagram arrives untruncated.
  assert linux.sendto(sender, bytes.from_text("whole"), target)? == 5
  let whole = linux.recvfrom(receiver, 64)?
  assert whole.data == bytes.from_text("whole")
  assert whole.flags.bit_and(c.MSG_TRUNC) == 0
}

test test_unix_datagram_send_control_preserves_sender_descriptors { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("Linux Unix datagram controls required")
    return
  }
  let c = linux.net_constants()
  let pid = process.current_pid()?
  let server = linux.socket(c.AF_UNIX, c.SOCK_DGRAM.bit_or(c.SOCK_NONBLOCK))?
  defer unix.close_fd(server)
  let target = {family: "unix", address: f"@xsh-send-control-{pid}"}
  linux.bind(server, target)
  let client = linux.socket(c.AF_UNIX, c.SOCK_DGRAM)?
  defer unix.close_fd(client)

  assert linux.sendto(client, b"plain", target, rights: [], credentials: false)? == 5
  let plain = linux.recvfrom(server, 32)?
  assert plain.data == b"plain" and plain.control.is_empty()
  linux.setsockopt_int(server, c.SOL_SOCKET, c.SO_PASSCRED, 1)
  let root = test.temp_dir(ctx, name: "sent-rights")?
  let path = fp"{root}/ordinary"
  path.write("owned")
  let fd = unix.open_fd(path)?
  defer unix.close_fd(fd)
  assert linux.sendto(client, b"rights", target, rights: [fd], credentials: true)? == 6
  let found = linux.recvfrom(server, 32, rights: "close")?
  assert found.data == b"rights" and found.rights_closed == 1
  let credentials = [message for message in found.control if message.level == c.SOL_SOCKET and message.type == c.SCM_CREDENTIALS]
  assert credentials.len() == 1
  let identity = credentials[0].data
  assert bytes.unpack_le(identity, 4, 0)? == pid
  let ids = unix.id()?
  assert bytes.unpack_le(identity, 4, 4)? == ids.uid and bytes.unpack_le(identity, 4, 8)? == ids.gid
  assert unix.read_fd(fd, 16)? == b"owned"
  assert linux.sendto(client, b"not sent", target, rights: [fd for _ in range(254)]) is Err(_)
  let never_open = 2147483647
  assert errno_of(linux.sendto(client, b"not sent", target, rights: [fd, never_open])) == 9
  let datagrams = linux.socket(c.AF_INET, c.SOCK_DGRAM)?
  defer unix.close_fd(datagrams)
  assert errno_of(linux.sendto(datagrams, b"not sent", null, rights: [fd])) == 97
  assert errno_of(linux.recvfrom(server, 32)) == 11
}

test test_unix_stream_names_its_peer_and_hands_over_a_descriptor { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let pid = process.current_pid()?
  let listener = linux.socket(c.AF_UNIX, c.SOCK_STREAM)?
  defer unix.close_fd(listener)
  let address = {family: "unix", address: f"@xsh-seat-{pid}"}
  linux.bind(listener, address)
  linux.listen(listener, 1)
  let client = linux.socket(c.AF_UNIX, c.SOCK_STREAM)?
  defer unix.close_fd(client)
  linux.connect(client, address)
  let accepted = linux.accept(listener)?
  defer unix.close_fd(accepted.fd)

  # struct ucred { pid, uid, gid }
  let peer = linux.getsockopt_bytes(accepted.fd, c.SOL_SOCKET, c.SO_PEERCRED, 12)?
  let ids = unix.id()?
  assert peer.len() == 12
  assert bytes.unpack_le(peer, 4, 0)? == pid
  assert bytes.unpack_le(peer, 4, 4)? == ids.uid and bytes.unpack_le(peer, 4, 8)? == ids.gid

  let path = fp"{test.temp_dir(ctx, name: "handed-over")?}/device"
  path.write("granted")
  let sent = unix.open_fd(path)?
  assert linux.sendto(accepted.fd, b"x", null, rights: [sent])? == 1
  unix.close_fd(sent)
  let message = linux.recvfrom(client, 16)?
  assert message.data == b"x" and message.control.len() == 1
  let rights = message.control[0]
  assert rights.level == c.SOL_SOCKET and rights.type == c.SCM_RIGHTS and rights.data.len() == 4
  let received = bytes.unpack_le(rights.data, 4, 0)?
  defer unix.close_fd(received)
  assert unix.read_fd(received, 16)? == b"granted"
}

test test_unix_datagram_size_distinguishes_empty_from_truncated_and_stream_eof {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let pid = process.current_pid()?
  let server = linux.socket(c.AF_UNIX, c.SOCK_DGRAM.bit_or(c.SOCK_NONBLOCK))?
  defer unix.close_fd(server)
  let target = {family: "unix", address: f"@xsh-recvfrom-size-{pid}"}
  linux.bind(server, target)
  let client = linux.socket(c.AF_UNIX, c.SOCK_DGRAM)?
  defer unix.close_fd(client)

  assert linux.sendto(client, b"", target)? == 0
  let empty = linux.recvfrom(server, 8)?
  assert empty.data == b"" and empty.size == 0
  assert empty.flags.bit_and(c.MSG_TRUNC) == 0 and empty.rights_closed == 0

  for length in [8, 9, 65536] {
    assert linux.sendto(client, bytes.zero(length)?, target)? == length
    let got = linux.recvfrom(server, 8)?
    assert got.data.len() == 8 and got.size == length
    let truncated = got.flags.bit_and(c.MSG_TRUNC) != 0
    assert truncated == (length > 8)
  }
  assert linux.sendto(client, bytes.zero(8)?, target)? == 8
  let exact = linux.recvfrom(server, 8)?
  assert exact.data.len() == 8 and exact.size == 8 and exact.flags.bit_and(c.MSG_TRUNC) == 0
  assert errno_of(linux.recvfrom(server, 8)) == 11

  let listener = linux.socket(c.AF_UNIX, c.SOCK_STREAM)?
  defer unix.close_fd(listener)
  linux.bind(listener, {family: "unix", address: f"@xsh-recvfrom-stream-{pid}"})
  linux.listen(listener, 1)
  let streamer = linux.socket(c.AF_UNIX, c.SOCK_STREAM)?
  defer unix.close_fd(streamer)
  linux.connect(streamer, {family: "unix", address: f"@xsh-recvfrom-stream-{pid}"})
  let accepted = linux.accept(listener)?
  defer unix.close_fd(accepted.fd)
  assert unix.write_fd(streamer, b"abcdef")? == 6
  let chunk = linux.recvfrom(accepted.fd, 4)?
  assert chunk.data == b"abcd" and chunk.size == 4
  linux.shutdown(streamer, c.SHUT_WR)
  let rest = linux.recvfrom(accepted.fd, 4)?
  assert rest.data == b"ef" and rest.size == 2
  let eof = linux.recvfrom(accepted.fd, 4)?
  assert eof.data == b"" and eof.size == 0
}

test test_recvfrom_rejects_an_unknown_rights_policy {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let receiver = loopback_udp()?
  defer unix.close_fd(receiver)
  test.error_kind(linux.recvfrom(receiver, 8, 0, "own"), "invalid-argument")
  assert errno_of(linux.recvfrom(receiver, 8, c.MSG_DONTWAIT, "close")) == 11
}

test test_udp_error_queue_reports_the_icmp_origin {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let probe = linux.socket(c.AF_INET, c.SOCK_DGRAM)?
  defer unix.close_fd(probe)
  linux.setsockopt_int(probe, c.SOL_IP, c.IP_RECVERR, 1)
  {
    let reserved = loopback_udp()?
    defer unix.close_fd(reserved)
    let destination = linux.getsockname(reserved)?
    linux.connect(probe, destination)
    assert linux.getsockname(probe)?.port != destination.port
  }
  var events = []
  var attempts = 0
  while "error" not in events and attempts < 25 {
    assert linux.sendto(probe, bytes.from_text("x"))? == 1
    events = unix.poll_fd(probe, [], 200)?
    attempts += 1
  }
  assert "error" in events

  let queued = linux.recvfrom(probe, 64, c.MSG_ERRQUEUE)?
  assert queued.data == bytes.from_text("x")
  assert queued.flags.bit_and(c.MSG_ERRQUEUE) != 0
  let errors = [m for m in queued.control if m.level == c.SOL_IP and m.type == c.IP_RECVERR]
  assert errors.len() == 1
  let extended = errors[0].data
  assert bytes.unpack_le(extended, 4)? == 111
  assert extended.byte_at(4) == c.SO_EE_ORIGIN_ICMP
  assert extended.byte_at(5) == 3 and extended.byte_at(6) == 3
}

test test_icmp_echo_over_a_datagram_socket {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  match linux.socket(c.AF_INET, c.SOCK_DGRAM, c.IPPROTO_ICMP) {
    Err(failure) => {
      assert failure.errno == 13 or failure.errno == 93
      test.skip("ICMP datagram sockets are not permitted for this group")
    }
    Ok(fd) => {
      defer unix.close_fd(fd)
      linux.set_socket_timeout(fd, c.SO_RCVTIMEO, 2000)
      # type 8 (echo request), code 0, checksum and identifier filled by the kernel
      let request = bytes.concat(
        [bytes.from_ints([8, 0, 0, 0, 0, 0, 0, 1])?, bytes.from_text("xsh-echo")],
      )
      let _ = linux.sendto(fd, request, {family: "inet", address: "127.0.0.1"})?
      let reply = linux.recvfrom(fd, 128)?
      assert reply.address.address == "127.0.0.1"
      assert reply.data.byte_at(0) == 0 and reply.data.byte_at(1) == 0
      assert bytes.unpack_be(reply.data, 2, 6)? == 1
      assert reply.data[8..] == bytes.from_text("xsh-echo")
    }
  }
}

# The RFC 1071 checksum of an ICMP message with a zeroed checksum field.
pure icmp_checksum(message: Bytes) -> Int {
  var sum = 0
  var offset = 0
  while offset < message.len() {
    let high = message.byte_at(offset) ?? 0
    let low = message.byte_at(offset + 1) ?? 0
    sum += high * 256 + low
    offset += 2
  }
  while sum > 65535 {
    sum = sum.bit_and(65535) + sum / 65536
  }
  65535 - sum
}

test test_raw_icmp_socket_filters_and_checks_replies {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  match linux.socket(c.AF_INET, c.SOCK_RAW, c.IPPROTO_ICMP) {
    Err(failure) => {
      assert failure.errno == 1 or failure.errno == 13
      test.skip("raw sockets need CAP_NET_RAW")
    }
    Ok(fd) => {
      defer unix.close_fd(fd)
      # struct icmp_filter: a set bit blocks that type, so only echo replies pass.
      let mask = bytes.pack_le(4294967294, 4)?
      linux.setsockopt_bytes(fd, c.SOL_RAW, c.ICMP_FILTER, mask)
      assert linux.getsockopt_bytes(fd, c.SOL_RAW, c.ICMP_FILTER, 4)? == mask
      linux.set_socket_timeout(fd, c.SO_RCVTIMEO, 2000)

      let body = bytes.concat([bytes.from_ints([8, 0, 0, 0, 18, 52, 0, 7])?, bytes.from_text("raw")])
      let sum = icmp_checksum(body)
      let request = bytes.concat([body[..2], bytes.pack_be(sum, 2)?, body[4..]])
      let _ = linux.sendto(fd, request, {family: "inet", address: "127.0.0.1"})?
      let reply = linux.recvfrom(fd, 256)?
      # Raw sockets deliver the IP header; its length is the low nibble in words.
      let header = (reply.data.byte_at(0) ?? 0).bit_and(15) * 4
      assert header >= 20
      assert reply.data.byte_at(header) == 0
      assert bytes.unpack_be(reply.data, 2, header + 4)? == 4660
      assert bytes.unpack_be(reply.data, 2, header + 6)? == 7
      assert reply.data[header + 8..] == bytes.from_text("raw")
      assert icmp_checksum(reply.data[header..]) == 0
    }
  }
}

test test_socket_options_move_bytes_and_timeouts {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let fd = loopback_udp()?
  defer unix.close_fd(fd)

  # struct linger { int l_onoff; int l_linger }
  let linger = bytes.concat([bytes.pack_le(1, 4)?, bytes.pack_le(5, 4)?])
  linux.setsockopt_bytes(fd, c.SOL_SOCKET, c.SO_LINGER, linger)
  assert linux.getsockopt_bytes(fd, c.SOL_SOCKET, c.SO_LINGER, 8)? == linger
  assert linux.getsockopt_bytes(fd, c.SOL_SOCKET, c.SO_LINGER, 64)?.len() == 8

  linux.set_socket_timeout(fd, c.SO_RCVTIMEO, 60)
  let timeout = linux.getsockopt_bytes(fd, c.SOL_SOCKET, c.SO_RCVTIMEO, 16)?
  assert bytes.unpack_le(timeout, 8, 0)? == 0
  assert bytes.unpack_le(timeout, 8, 8)? == 60000
  assert errno_of(linux.recvfrom(fd, 16)) == 11

  test.error_kind(linux.set_socket_timeout(fd, c.SO_REUSEADDR, 10), "invalid-argument")
  test.error_kind(linux.set_socket_timeout(fd, c.SO_RCVTIMEO, -1), "invalid-argument")
  test.error_kind(linux.getsockopt_bytes(fd, c.SOL_SOCKET, c.SO_LINGER, 0), "invalid-argument")
  assert errno_of(linux.getsockopt_int(fd, c.SOL_SOCKET, 9999)) == 92
}

test test_failures_carry_the_kernel_errno {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let closed = loopback_udp()?
  let dead = linux.getsockname(closed)?
  unix.close_fd(closed)

  let tcp = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  assert errno_of(linux.connect(tcp, dead)) == 111
  assert errno_of(linux.getpeername(tcp)) == 107
  unix.close_fd(tcp)
  # A descriptor number no process of this size holds open: EBADF, not a
  # reused number a closed socket might have left behind.
  assert errno_of(linux.getsockname(99999)) == 9
  assert errno_of(linux.setsockopt_int(99999, c.SOL_SOCKET, c.SO_REUSEADDR, 1)) == 9
  assert errno_of(linux.accept(99999)) == 9
  # AF_UNSPEC reaches the kernel's unsupported-family error; a container
  # syscall policy can reject out-of-range families before the kernel does.
  assert errno_of(linux.socket(c.AF_UNSPEC, c.SOCK_STREAM)) == 97
  test.error_kind(linux.recvfrom(-1, 16), "invalid-argument")

  let datagram = loopback_udp()?
  defer unix.close_fd(datagram)
  test.error_kind(linux.bind(datagram, {family: "inet", address: "not-an-ip"}), "invalid-argument")
  test.error_kind(linux.bind(datagram, {family: "carrier-pigeon", address: ""}), "invalid-argument")
  test.error_kind(linux.bind(datagram, {family: "inet", address: "127.0.0.1", port: 70000}), "invalid-argument")
  test.error_kind(linux.bind(datagram, b"\x02"), "invalid-argument")
  test.error_kind(linux.recvfrom(datagram, 0), "invalid-argument")
  test.error_kind(linux.recvfrom(datagram, 8, 1099511627776), "invalid-argument")
}

test test_unix_sockets_use_paths_and_abstract_names {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let pid = process.current_pid()?
  # sun_path holds 107 bytes, which a test's scratch directory can exceed.
  let socket_path = f"{env.get_or("TMPDIR", "/tmp") ?? "/tmp"}/xsh-unix-{pid}"
  var names = [f"@xsh-linux-net-{pid}"]
  if socket_path.byte_len() < 100 {
    names += [socket_path]
  }
  for name in names {
    let server = linux.socket(c.AF_UNIX, c.SOCK_STREAM)?
    defer unix.close_fd(server)
    linux.bind(server, {family: "unix", address: name})
    defer fp"{socket_path}".remove()
    linux.listen(server)
    let bound = linux.getsockname(server)?
    assert bound.family == "unix" and bound.address == name

    let client = linux.socket(c.AF_UNIX, c.SOCK_STREAM)?
    defer unix.close_fd(client)
    linux.connect(client, bound)
    let accepted = linux.accept(server, nonblock: true)?
    defer unix.close_fd(accepted.fd)
    assert unix.write_fd(client, bytes.from_text("over unix"))? == 9
    assert unix.read_fd(accepted.fd, 32)? == bytes.from_text("over unix")
    assert accepted.peer.family == "unix"
  }
  test.error_kind(linux.bind(0, {family: "unix", address: ["x" for _ in range(200)].join("")}), "invalid-argument")
}

test test_netlink_link_dump_matches_network_dump {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let nl = linux.netlink_open(c.NETLINK_ROUTE)?
  defer unix.close_fd(nl)
  let dump_flags = c.NLM_F_REQUEST.bit_or(c.NLM_F_DUMP)
  let replies = linux.netlink_request(nl, c.RTM_GETLINK, dump_flags, bytes.zero(16)?)?
  assert replies.len() >= 1
  assert [r for r in replies if r.type == c.RTM_NEWLINK].len() == replies.len()
  assert replies[0].flags.bit_and(c.NLM_F_MULTI) != 0
  assert replies[0].seq > 0 and replies[0].pid != 0

  let names = interface_names(replies)?
  assert "lo" in names
  let known = [link.name ?? "" for link in settled_dump()?.links]
  assert names.len() == known.len()
  for name in known {
    assert name in names
  }
}

test test_netlink_address_and_route_dumps_match_network_dump {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let nl = linux.netlink_open(c.NETLINK_ROUTE)?
  defer unix.close_fd(nl)
  let dump_flags = c.NLM_F_REQUEST.bit_or(c.NLM_F_DUMP)
  let dump = settled_dump()?

  # struct ifaddrmsg is 8 bytes and struct rtmsg 12; zero asks for every family.
  let addresses = linux.netlink_request(nl, c.RTM_GETADDR, dump_flags, bytes.zero(8)?)?
  assert [a for a in addresses if a.type == c.RTM_NEWADDR].len() == addresses.len()
  assert addresses.len() == dump.addresses.len()
  let lengths = [a.payload.byte_at(1) ?? -1 for a in addresses]
  for address in dump.addresses {
    assert address.prefix_length in lengths
  }

  let routes = linux.netlink_request(nl, c.RTM_GETROUTE, dump_flags, bytes.zero(12)?)?
  assert [r for r in routes if r.type == c.RTM_NEWROUTE].len() == routes.len()
  assert routes.len() == dump.routes.len()
}

test test_netlink_error_replies_become_errno {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let nl = linux.netlink_open(c.NETLINK_ROUTE)?
  defer unix.close_fd(nl)
  # ifinfomsg for an interface index that does not exist.
  let missing = bytes.concat(
    [bytes.zero(4)?, bytes.pack_le(999999, 4)?, bytes.zero(8)?],
  )
  let failed = linux.netlink_request(nl, c.RTM_GETLINK, c.NLM_F_REQUEST, missing)
  assert errno_of(failed) == 19
  test.error_kind(failed, "linux-netlink-request")

  # The socket stays usable after a refused request.
  let ok = linux.netlink_request(nl, c.RTM_GETLINK, c.NLM_F_REQUEST.bit_or(c.NLM_F_DUMP), bytes.zero(16)?)?
  assert ok.len() >= 1
  test.error_kind(linux.netlink_request(nl, 70000, 1, b""), "invalid-argument")
  assert errno_of(linux.netlink_open(9999)) == 93
}

test test_netlink_acknowledgement_ends_a_request {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let nl = linux.netlink_open(c.NETLINK_ROUTE)?
  defer unix.close_fd(nl)
  # A lookup with NLM_F_ACK returns its data and then waits for the ack, so
  # no unread acknowledgement stays behind for the next request.
  let loopback = bytes.concat([bytes.zero(4)?, bytes.pack_le(1, 4)?, bytes.zero(8)?])
  let flags = c.NLM_F_REQUEST.bit_or(c.NLM_F_ACK)
  let first = linux.netlink_request(nl, c.RTM_GETLINK, flags, loopback)?
  assert first.len() == 1
  assert interface_names(first)? == ["lo"]
  let second = linux.netlink_request(nl, c.RTM_GETLINK, flags, loopback)?
  assert second.len() == 1
  assert second[0].seq != first[0].seq
}

test test_netlink_route_request_returns_the_kernel_refusal_as_data {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  # ifinfomsg for an interface index that does not exist.
  let missing = bytes.concat([bytes.zero(4)?, bytes.pack_le(999999, 4)?, bytes.zero(8)?])
  let first = linux.netlink_route_request(c.RTM_GETLINK, 0, missing, 1000)?
  assert first.errno == 19
  assert first.request_type == c.RTM_GETLINK
  assert first.sequence > 0 and first.port_id > 0
  let second = linux.netlink_route_request(c.RTM_GETLINK, 0, missing, 1000)?
  assert second.errno == 19
  assert second.sequence != first.sequence
}

test test_netlink_route_request_rejects_a_reply_that_is_not_an_acknowledgement {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let loopback = bytes.concat([bytes.zero(4)?, bytes.pack_le(1, 4)?, bytes.zero(8)?])
  test.error_kind(linux.netlink_route_request(c.RTM_GETLINK, 0, loopback, 1000), "linux-netlink-malformed-reply")
}

test test_sock_diag_finds_a_tcp_listener {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let listener = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(listener)
  linux.bind(listener, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(listener)
  let port = linux.getsockname(listener)?.port

  let nl = linux.netlink_open(c.NETLINK_SOCK_DIAG)?
  defer unix.close_fd(nl)
  # struct inet_diag_req_v2: family, protocol, ext, pad, states, then a
  # struct inet_diag_sockid whose cookie of all ones means "any socket".
  let request = bytes.concat(
    [
      bytes.from_ints([c.AF_INET, c.IPPROTO_TCP, 0, 0])?,
      bytes.pack_le(1024, 4)?, # 1 << TCP_LISTEN
      bytes.zero(40)?,
      bytes.from_ints([255, 255, 255, 255, 255, 255, 255, 255])?,
    ],
  )
  let replies = linux.netlink_request(
    nl,
    c.SOCK_DIAG_BY_FAMILY,
    c.NLM_F_REQUEST.bit_or(c.NLM_F_DUMP),
    request,
  )?
  let ours = [r for r in replies if bytes.unpack_be(r.payload, 2, 4)? == port]
  assert ours.len() == 1
  let message = ours[0].payload
  assert message.byte_at(0) == c.AF_INET
  assert message.byte_at(1) == c.TCP_LISTEN
  assert message[8..12] == bytes.from_ints([127, 0, 0, 1])?
}

test test_generic_netlink_resolves_family_ids {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  assert linux.genl_family_id("nlctrl")? == 16
  assert errno_of(linux.genl_family_id("xsh-no-such")) == 2
  test.error_kind(linux.genl_family_id(""), "invalid-argument")
  test.error_kind(linux.genl_family_id("a-name-longer-than-fifteen"), "invalid-argument")

  # The same id answers a CTRL_CMD_GETFAMILY on a socket the script owns.
  let nl = linux.netlink_open(c.NETLINK_GENERIC)?
  defer unix.close_fd(nl)
  let name = bytes.concat([bytes.from_text("nlctrl"), bytes.zero(1)?])
  let attribute = bytes.concat(
    [bytes.pack_le(4 + name.len(), 2)?, bytes.pack_le(c.CTRL_ATTR_FAMILY_NAME, 2)?, name, bytes.zero(1)?],
  )
  let payload = bytes.concat([bytes.from_ints([c.CTRL_CMD_GETFAMILY, 1, 0, 0])?, attribute])
  let replies = linux.netlink_request(nl, c.GENL_ID_CTRL, c.NLM_F_REQUEST, payload)?
  assert replies.len() == 1
  let ids = [a for a in attributes(replies[0].payload, 4)? if a.kind == c.CTRL_ATTR_FAMILY_ID]
  assert bytes.unpack_le(ids[0].data, 2)? == 16
}

test test_ioctl_reads_loopback_interface_state {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let fd = linux.socket(c.AF_INET, c.SOCK_DGRAM)?
  defer unix.close_fd(fd)

  let flags = linux.ioctl(fd, c.SIOCGIFFLAGS, ifname("lo")?, 40)?
  assert flags.len() == 40
  assert flags[..2] == bytes.from_text("lo")
  let word = bytes.unpack_le(flags, 2, 16)?
  assert word.bit_and(c.IFF_UP) != 0
  assert word.bit_and(c.IFF_LOOPBACK) != 0

  let hardware = linux.ioctl(fd, c.SIOCGIFHWADDR, ifname("lo")?, 24)?
  assert bytes.unpack_le(hardware, 2, 16)? == c.ARPHRD_LOOPBACK
  assert hardware[18..24] == bytes.zero(6)?

  let index = linux.ioctl(fd, c.SIOCGIFINDEX, ifname("lo")?, 20)?
  assert bytes.unpack_le(index, 4, 16)? == 1
  let mtu = linux.ioctl(fd, c.SIOCGIFMTU, ifname("lo")?, 20)?
  assert bytes.unpack_le(mtu, 4, 16)? > 0

  let address = linux.ioctl(fd, c.SIOCGIFADDR, ifname("lo")?, 40)?
  assert bytes.unpack_le(address, 2, 16)? == c.AF_INET
  assert address[20..24] == bytes.from_ints([127, 0, 0, 1])?
  assert errno_of(linux.ioctl(fd, c.SIOCGIFFLAGS, ifname("xsh-no-such0")?, 40)) == 19
}

test test_ioctl_ethtool_passes_a_payload_pointer {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let fd = linux.socket(c.AF_INET, c.SOCK_DGRAM)?
  defer unix.close_fd(fd)
  # ETHTOOL_GLINK: struct ethtool_value { cmd, data } returns link state.
  let glink = bytes.concat([bytes.pack_le(c.ETHTOOL_GLINK, 4)?, bytes.zero(4)?])
  let input = bytes.concat([ifname("lo")?, glink])
  let answer = linux.ioctl(fd, c.SIOCETHTOOL, input, 8)?
  assert bytes.unpack_le(answer, 4, 0)? == c.ETHTOOL_GLINK
  assert bytes.unpack_le(answer, 4, 4)? == 1
}

test test_ioctl_is_guarded {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let fd = linux.socket(c.AF_INET, c.SOCK_DGRAM)?
  defer unix.close_fd(fd)
  # TCGETS is a real ioctl, but not one of the admitted structures.
  test.error_kind(linux.ioctl(fd, 21505, bytes.zero(40)?, 40), "invalid-argument")
  test.error_kind(linux.ioctl(fd, c.SIOCGIFFLAGS, bytes.zero(41)?, 40), "invalid-argument")
  test.error_kind(linux.ioctl(fd, c.SIOCGIFFLAGS, ifname("lo")?, 41), "invalid-argument")
  test.error_kind(linux.ioctl(fd, c.SIOCGIFFLAGS, b"lo", -1), "invalid-argument")
  test.error_kind(linux.ioctl(fd, c.SIOCETHTOOL, ifname("lo")?, 0), "invalid-argument")
  test.error_kind(linux.ioctl(-1, c.SIOCGIFFLAGS, b"lo", 40), "invalid-argument")

  let devnull = unix.open_fd(p"/dev/null")?
  defer unix.close_fd(devnull)
  assert errno_of(linux.ioctl(devnull, c.SIOCGIFFLAGS, ifname("lo")?, 40)) == 25
}

# Reports the one open_files row of descriptor `fd`.
proc descriptor_row(pid: Int, fd: Int) [process, error] -> Result[LinuxOpenFile] {
  let rows = linux.open_files(pid)? |> where .fd == fd |> collect
  assert rows.len() == 1, f"descriptor {fd} must have exactly one row"
  Ok(rows[0])
}

test test_open_files_describes_each_socket_and_a_locked_file_by_its_own_type { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.open_files reads live Linux process descriptors")
    return
  }
  let c = linux.net_constants()
  let pid = process.current_pid()?

  # A connection that closed on this side first leaves a TIME_WAIT row with
  # inode 0 in the TCP table; no descriptor may be matched to it.
  let listener = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(listener)
  linux.bind(listener, {family: "inet", address: "127.0.0.1", port: 0})
  linux.listen(listener, 4)
  let tcp_address = linux.getsockname(listener)?
  let first = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  linux.connect(first, tcp_address)
  let first_peer = linux.accept(listener)?
  unix.close_fd(first_peer.fd)
  unix.close_fd(first)

  let client = linux.socket(c.AF_INET, c.SOCK_STREAM)?
  defer unix.close_fd(client)
  linux.connect(client, tcp_address)
  let accepted = linux.accept(listener)?
  defer unix.close_fd(accepted.fd)
  let client_address = linux.getsockname(client)?

  let datagram = loopback_udp()?
  defer unix.close_fd(datagram)
  let datagram_address = linux.getsockname(datagram)?

  let unix_name = f"@xsh-open-files-{pid}"
  let local_server = linux.socket(c.AF_UNIX, c.SOCK_STREAM)?
  defer unix.close_fd(local_server)
  linux.bind(local_server, {family: "unix", address: unix_name})
  linux.listen(local_server)

  let netlink = linux.netlink_open(c.NETLINK_ROUTE)?
  defer unix.close_fd(netlink)

  let root = test.temp_dir(ctx, name: "open-files-lock")?
  let locked = fp"{root}/locked.txt"
  locked.write("held")
  let lock = fs.lock(locked)?
  defer fs.unlock(lock)

  let listener_row = descriptor_row(pid, listener)?
  assert listener_row.type == "socket" and listener_row.protocol == "tcp"
  assert listener_row.local == f"127.0.0.1:{tcp_address.port}"
  assert listener_row.remote == "0.0.0.0:0"

  let client_row = descriptor_row(pid, client)?
  assert client_row.type == "socket" and client_row.protocol == "tcp"
  assert client_row.local == f"127.0.0.1:{client_address.port}"
  assert client_row.remote == f"127.0.0.1:{tcp_address.port}"

  let accepted_row = descriptor_row(pid, accepted.fd)?
  assert accepted_row.type == "socket" and accepted_row.protocol == "tcp"
  assert accepted_row.local == f"127.0.0.1:{tcp_address.port}"
  assert accepted_row.remote == f"127.0.0.1:{client_address.port}"
  assert listener_row.inode != client_row.inode
  assert client_row.inode != accepted_row.inode

  let datagram_row = descriptor_row(pid, datagram)?
  assert datagram_row.type == "socket" and datagram_row.protocol == "udp"
  assert datagram_row.local == f"127.0.0.1:{datagram_address.port}"

  let unix_row = descriptor_row(pid, local_server)?
  assert unix_row.type == "socket" and unix_row.protocol == "unix"
  assert unix_row.local == unix_name and unix_row.remote == ""

  let netlink_row = descriptor_row(pid, netlink)?
  assert netlink_row.type == "socket" and netlink_row.protocol == "netlink"

  let files = linux.open_files(pid)? |> where .path == locked |> collect
  assert files.len() == 1, "the locked regular file must have one row"
  let locked_row = files[0]
  assert locked_row.type == "file"
  assert locked_row.protocol == "" and locked_row.local == "" and locked_row.remote == ""
  assert locked_row.inode == fs.stat(locked)?.ino

  # No descriptor other than a socket may carry socket attributes.
  for row in linux.open_files(pid)? {
    if row.type != "socket" {
      assert row.protocol == "" and row.local == "" and row.remote == "", f"fd {row.fd} is {row.type}"
    }
  }
}

# Decodes an address column of `/proc/net/route`. The kernel prints the four
# network-order bytes of the address as one native integer, so on a
# little-endian host `0100007F` is 127.0.0.1 and `010011AC` is 172.17.0.1.
# This reader is independent of the code under test.
proc proc_route_address(word: Str) [error] -> Result[Str] {
  let pairs = [pair.text for pair in rx"[0-9A-Fa-f]{2}".find(word)]
  guard pairs.len() == 4 else {
    return Err(error.failure(f"malformed /proc/net/route address {word}"))
  }
  let octets = collect {
    for index in [3, 2, 1, 0] {
      let value = f"0x{pairs[index]}" as Int
      yield f"{value}"
    }
  }
  Ok(octets.join("."))
}

pure mask_prefix(mask: Str) -> Int {
  var length = 0
  for octet in mask.split(".") {
    var value = octet.parse_int() ?? 0
    while value > 0 {
      length += value.bit_and(1)
      value = value / 2
    }
  }
  length
}

test test_ipv4_routes_match_the_kernel_table_in_network_byte_order {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  guard system.uname()?.sysname == "Linux" else {
    test.skip("net_state reads the live Linux routing table")
    return
  }
  let table = fp"/proc/net/route"
  guard table.exists() else {
    test.skip("this kernel has no /proc/net/route")
    return
  }
  var header = true
  let expected = collect {
    for line in table.read_lines()? {
      if header {
        header = false
        continue
      }
      let fields = [field.text for field in rx"\S+".find(line)]
      continue when fields.len() < 8
      let destination = proc_route_address(fields[1])?
      let gateway = proc_route_address(fields[2])?
      let prefix = proc_route_address(fields[7])? |> mask_prefix(_)
      let dst = if prefix == 0 { "default" } else { f"{destination}/{prefix}" }
      yield f"{dst} {gateway} {fields[0]}"
    }
  }
  let state = net_state.observe()?
  let actual = collect {
    for route in state.routes {
      continue when route.family != .Inet or route.table != net_state.TABLE_MAIN or net_state.is_cloned(route)
      let dst = if route.prefix == 0 { "default" } else { f"{route.destination ?? "0.0.0.0"}/{route.prefix}" }
      for hop in route.hops {
        let named = [link.name for link in state.links if link.ifindex == (hop.ifindex ?? -1)]
        let dev = if named.is_empty() { "*" } else { named[0] }
        yield f"{dst} {hop.gateway ?? "0.0.0.0"} {dev}"
      }
    }
  }
  let actual_sorted = actual |> sort
  let expected_sorted = expected |> sort
  assert actual_sorted == expected_sorted, f"routes {actual_sorted.join("; ")} differ from /proc/net/route {expected_sorted.join("; ")}"
}

test test_net_state_links_and_addresses_agree_with_the_netlink_snapshot {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let dump = settled_dump()?
  let state = net_state.project(dump)?
  let listed = [link.name for link in state.links] |> sort
  let known = [link.name ?? "" for link in dump.links] |> sort
  assert listed == known
  for link in state.links {
    let raw = [entry for entry in dump.links if entry.ifindex == link.ifindex][0]
    assert link.mtu == raw.mtu, f"{link.name} mtu"
    let owned = [a for a in dump.addresses if a.ifindex == link.ifindex and (a.family == "inet" or a.family == "inet6")]
    let projected = net_state.addresses_of(state, link.ifindex)
    assert projected.len() == owned.len(), f"{link.name} address count"
    for address in projected {
      let matching = [a for a in owned if (a.local ?? a.address ?? "") == address.local and a.prefix_length == address.prefix]
      assert matching.len() >= 1, f"{link.name} lists {address.local}/{address.prefix}, which the dump does not"
    }
  }
}

test test_netlink_dump_status_in_the_done_message_becomes_errno {
  guard system.uname()?.sysname == "Linux" else {
    test.skip("linux.socket and netlink require Linux")
    return
  }
  let c = linux.net_constants()
  let nl = linux.netlink_open(c.NETLINK_SOCK_DIAG)?
  defer unix.close_fd(nl)
  # No diag handler exists for protocol 253, so the kernel ends the dump with
  # NLMSG_DONE carrying -ENOENT instead of an NLMSG_ERROR or any data.
  # struct inet_diag_req_v2: family, protocol, ext, pad, states, 48-byte sockid.
  let request = bytes.concat([bytes.from_ints([c.AF_INET, 253, 0, 0])?, bytes.pack_le(4294967295, 4)?, bytes.zero(48)?])
  let dumped = linux.netlink_request(nl, c.SOCK_DIAG_BY_FAMILY, c.NLM_F_REQUEST.bit_or(c.NLM_F_DUMP), request)
  assert errno_of(dumped) == 2
  test.error_kind(dumped, "linux-netlink-request")

  # An empty dump that completes cleanly stays a success.
  let tcp = bytes.concat([bytes.from_ints([c.AF_INET, 6, 0, 0])?, bytes.pack_le(0, 4)?, bytes.zero(48)?])
  assert linux.netlink_request(nl, c.SOCK_DIAG_BY_FAMILY, c.NLM_F_REQUEST.bit_or(c.NLM_F_DUMP), tcp)?.len() == 0
}
