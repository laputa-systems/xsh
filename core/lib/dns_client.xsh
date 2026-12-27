##! One DNS exchange with one server, and the lists of servers and names that
##! dig, host and nslookup try. The messages come from dns_message.
use lib.dns_message
use lib.nettools

## A server's address and port.
export type Endpoint = {host: Str, port: Int}
## What came back. `truncated` says that the datagram was cut and the answer
## then came over TCP.
export type Reply = {message: dns_message.Message, endpoint: Endpoint, tcp: Bool, truncated: Bool, elapsed_ms: Int}
## Why no server answered: one line for each failed try.
export type Exchange = {reply: Reply?, failures: List[Str]}
## How to ask: the wait for each try, the number of tries, and the transport.
export type Policy = {timeout: Duration, attempts: Int, tcp: Bool, keep_truncated: Bool, family: Int}

## The port that DNS servers listen on.
export const DNS_PORT = 53
## The largest datagram that these programs say they take, small enough to
## cross networks whole.
export const PAYLOAD = 1232

const MAX_ANSWER = 65535

## Splits `ADDRESS`, `ADDRESS:PORT` and `[ADDRESS]:PORT`; `port` is for a text
## that names none.
export pure endpoint_of(server: Str, port: Int) -> Result[Endpoint, Error] {
  if server.starts_with("[") {
    let close = server.find("]")
    guard let end = close else { return Err(dns_message.MessageError.BadName(server)) }
    let host = server.byte_slice(1, length: end - 1)
    let rest = server.byte_slice(end + 1)
    return Ok({host, port}) when rest == ""
    let own = if rest.starts_with(":") { nettools.decimal(rest.byte_slice(1)) } else { null }
    guard let number = own else { return Err(dns_message.MessageError.BadName(server)) }
    return Ok({host, port: number})
  }
  let parts = server.split(":")
  if parts.len() == 2 {
    guard let number = nettools.decimal(parts[1]) else { return Err(dns_message.MessageError.BadName(server)) }
    return Ok({host: parts[0], port: number})
  }
  Ok({host: server, port})
}

pure is_address(host: Str) -> Bool {
  nettools.ipv4_parse(host) != null or nettools.ipv6_parse(host.split("%")[0]) != null
}

## The servers that a name, an address or, for "", resolv.conf stands for.
export proc endpoints(server: Str, port: Int, family = 0) [net, error] -> Result[List[Endpoint], Error] {
  let named = if server == "" {
    [{host: item, port} for item in dns.nameservers() ?? []]
  } else {
    let own = endpoint_of(server, port)?
    if is_address(own.host) {
      [own]
    } else {
      [{host: item.addr, port: own.port} for item in dns.resolve_host(own.host)?]
    }
  }
  # Without any, the resolver of this machine is asked, as everywhere.
  let found = if server == "" and named.is_empty() { [{host: "127.0.0.1", port}] } else { named }
  Ok(
    [item for item in found if family == 0 or family == (if ":" in item.host { 6 } else { 4 })],
  )
}

proc message_id() [fs, time] -> Int {
  let raw = bytes.read_at(p"/dev/urandom", 0, 2) ?? b""
  bytes.read_be(raw, 2) ?? time.now() % 65536
}

pure same_question(message: dns_message.Message, query: dns_message.Query) -> Bool {
  # A server that can't read the question may leave it out.
  return message.rcode == 1 when message.questions.is_empty()
  let asked = message.questions[0]
  asked.kind == query.kind and asked.class == query.class and asked.name.lower() == absolute(query.name).lower()
}

pure absolute(name: Str) -> Str {
  if name.ends_with(".") { name } else { name + "." }
}

# One form for each address, whatever its spelling and without its zone.
pure plain_address(host: Str) -> Str {
  let bare = host.split("%")[0]
  if let raw = nettools.ipv6_parse(bare) {
    # An IPv4 address that a socket for both families shows in IPv6 form.
    if raw[..12] == b"\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xff" { nettools.ipv4_text(raw, 12) } else { raw.hex() }
  } else {
    bare
  }
}

pure from_server(host: Str, server: Str) -> Bool {
  let asked = plain_address(server)
  # What is sent to no address in particular goes to this machine.
  let expected = if asked == "0.0.0.0" { "127.0.0.1" } else if asked == plain_address("::") { plain_address("::1") } else { asked }
  plain_address(host) == expected
}

proc over_udp(query: dns_message.Query, endpoint: Endpoint, timeout: Duration) [net, time, error] -> Result[dns_message.Message, Error] {
  let socket = net.udp_bind(if ":" in endpoint.host { "::" } else { "0.0.0.0" }, 0)?
  defer socket.close()
  let _ = socket.send_to(dns_message.encode(query)?, endpoint.host, endpoint.port)?
  let started = time.monotonic()?
  loop {
    let spent = (time.monotonic()? - started) / 1000000 * 1ms
    let datagram = socket.recv_from(timeout: if spent < timeout { timeout - spent } else { 0ms })?
    # Anything else on this port is not the answer: keep waiting for it.
    continue when datagram.port != endpoint.port or !from_server(datagram.host, endpoint.host)
    if let Ok(message) = dns_message.decode(datagram.data) {
      return Ok(message) when message.id == query.id and message.flags >= 32768 and same_question(message, query)
    }
  }
}

proc over_tcp(query: dns_message.Query, endpoint: Endpoint, timeout: Duration) [net, error] -> Result[dns_message.Message, Error] {
  let connection = net.connect(endpoint.host, endpoint.port, timeout:)?
  defer connection.close()
  let question = dns_message.encode(query)?
  connection.send(bytes.concat([bytes.pack_be(question.len(), 2)?, question]), timeout:)
  var data = b""
  loop {
    let expected = bytes.read_be(data, 2) ?? MAX_ANSWER
    break when data.len() >= expected + 2
    let more = connection.recv(MAX_ANSWER, timeout:)?
    return Err(dns_message.MessageError.Malformed("end of file")) when more.is_empty()
    data = bytes.concat([data, more])
  }
  let message = dns_message.decode(data.slice(2, length: bytes.read_be(data, 2) ?? 0))?
  return Err(dns_message.MessageError.Malformed("answer to another question")) when message.id != query.id or message.flags < 32768 or !same_question(message, query)
  Ok(message)
}

pure reason(failure: Error) -> Str {
  match failure {
    dns_message.MessageError.Malformed {detail} => detail
    NetError.Timeout | NetError.ConnectTimeout => "timed out"
    NetError.Connect => if "refused" in failure.message { "connection refused" } else { failure.message }
    else => failure.message
  }
}

## How programs write a server: ADDRESS#PORT.
export pure endpoint_text(endpoint: Endpoint) -> Str {
  f"{endpoint.host}#{endpoint.port}"
}

## Asks each server in turn until one answers, as often as `policy` allows.
export proc exchange(query: dns_message.Query, servers: List[Endpoint], policy: Policy) [net, fs, time, error] -> Result[Exchange, Error] {
  # A name that can't be asked for is an error of its own, not of the servers.
  let _ = dns_message.encode(query)?
  var failures = []
  for _ in range(policy.attempts) {
    for endpoint in servers {
      let asked = {...query, id: message_id()}
      let started = time.monotonic()?
      var tcp = policy.tcp
      var truncated = false
      var result = if tcp { over_tcp(asked, endpoint, policy.timeout) } else { over_udp(asked, endpoint, policy.timeout) }
      if let Ok(message) = result {
        if !tcp and !policy.keep_truncated and message.flags.bit_and(dns_message.TRUNCATED) != 0 {
          tcp = true
          truncated = true
          result = over_tcp(asked, endpoint, policy.timeout)
        }
      }
      match result {
        Ok(message) => return Ok({reply: {message, endpoint, tcp, truncated, elapsed_ms: (time.monotonic()? - started) / 1000000}, failures})
        Err(failure) => {
          failures = [@failures, f";; communications error to {endpoint_text(endpoint)}: {reason(failure)}"]
        }
      }
    }
  }
  Ok({reply: null, failures})
}

## The names to try for one that was typed: the name itself when it has as many
## dots as resolv.conf's `ndots` asks for, which is one, and otherwise the
## domains of resolv.conf first. A server's NXDOMAIN leads to the next name.
export proc search_names(name: Str) [fs] -> List[Str] {
  names_to_try(name, p"/etc/resolv.conf".read_text() ?? "")
}

## The names that `search_names` finds with this text of resolv.conf.
export pure names_to_try(name: Str, configuration: Str) -> List[Str] {
  var domains = []
  var dots = 1
  for line in configuration.lines() {
    let words = line.words().collect()
    continue when words.len() < 2
    if words[0] in ["search", "domain"] { domains = words[1..] }
    if words[0] == "options" {
      for option in words[1..] {
        if option.starts_with("ndots:") { dots = option.byte_slice(6).parse_int() ?? dots }
      }
    }
  }
  return [name] when name.ends_with(".") or name.split(".").len() > dots
  let joined = [f"{name}.{if domain.ends_with(".") { domain.byte_slice(0, length: domain.byte_len() - 1) } else { domain }}" for domain in domains if domain != "."]
  [@joined, name]
}
