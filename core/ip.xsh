#!/bin/xsh
use lib.icmp
use lib.ip_show as show
use lib.net_state
use lib.nettools

const USAGE = """Usage: ip [OPTION]... OBJECT [COMMAND]
Show and change network devices, addresses and routes. Objects, commands and
long options may be shortened, as in `ip a` for `ip address show`.

  ip address [show] [[dev] DEVICE] [up] [scope SCOPE] [to PREFIX]
  ip address {add|replace|del} ADDRESS[/LENGTH] dev DEVICE [peer ADDRESS]
             [broadcast {ADDRESS|+}] [scope SCOPE]
  ip address flush [dev] DEVICE
  ip link [show] [[dev] DEVICE] [up] [type TYPE] [master DEVICE]
  ip link set [dev] DEVICE [up|down] [mtu N] [address MAC] [name NAME]
             [master DEVICE|nomaster]
  ip route [show] [PREFIX] [dev DEVICE] [table TABLE] [proto PROTOCOL]
  ip route {add|replace|del} PREFIX [via ADDRESS] [dev DEVICE] [metric N]
             [src ADDRESS] [table TABLE] [proto PROTOCOL] [scope SCOPE]
  ip route get ADDRESS
  ip neighbour [show] [dev DEVICE]
  ip rule [show]

Options:
  -4, -6, -family FAMILY  only IPv4 or only IPv6
  -brief                  one short line for each device
  -oneline                each entry on one line
  -statistics             the counters of each device too
  -color[=WHEN]           color names and addresses
  -help, -Version
"""

const OBJECTS = ["address", "route", "rule", "link", "neighbour", "neighbor", "help"]
const SHOW = ["show", "list", "lst"]
const NEIGHBOUR_HEADER = 12

# A message to print as it stands, and the status to end with.
error IpError = Stop(message: Str, code: Int)

pure stopped(message: Str, code = 1) -> Error { IpError.Stop(message:, code:) }

# The first of NAMES that WORD is the start of, as `ip` lets `a` stand for `address`.
pure whole_word(word: Str, names: List[Str]) -> Str? {
  return null when word == ""
  for name in names { return name when name.starts_with(word) }
  null
}

pure chosen(object: Str, word: Str, names: List[Str]) -> Result[Str, Error] {
  if let name = whole_word(word, names) { return if name in SHOW { "show" } else { name } }
  Err(stopped(f"Command \"{word}\" is unknown, try \"ip {object} help\".", 255))
}

# The word after KEY at AT, which has to be there.
pure value_after(words: List[Str], at: Int) -> Result[Str, Error] {
  if at + 1 >= words.len() { return Err(stopped("Command line is not complete. Try option \"help\"", 255)) }
  words[at + 1]
}

pure numbered(word: Str, what: Str, number: Int?) -> Result[Int, Error] {
  if let value = number { return value }
  Err(stopped(f"Error: argument \"{word}\" is wrong: invalid {what}"))
}

proc observed() [process, env, error] -> Result[LinuxNetworkDump, Error] {
  let dump = linux.network_dump() ?? { |failure|
    # The typed observation names the reason better than the raw call does.
    let _ = net_state.observe()?
    return Err(failure)
  }
  let _ = net_state.project(dump)?
  Ok(dump)
}

pure link_index(links: List[LinuxNetworkLink], name: Str) -> Result[Int, Error] {
  for link in links {
    return link.ifindex when link.name == name
    for properties in [item.data for item in link.attributes if item.kind.bit_and(16383) == 52] {
      for property in nettools.attributes_of(properties, 0) {
        return link.ifindex when property.kind == 53 and property.data == bytes.concat([bytes.from_text(name), b"\0"])
      }
    }
  }
  Err(stopped(f"Device \"{name}\" does not exist."))
}

pure has_family(view: show.View, family: Str) -> Bool { view.family == "" or view.family == family }

pure raw_address(family: Str, text: Str) -> Bytes? {
  if family == "inet6" { nettools.ipv6_parse(text) } else { nettools.ipv4_parse(text) }
}

type Prefix = {family: Str, raw: Bytes, length: Int}
pure prefix_of(word: Str, preferred: Str) -> Result[Prefix, Error] {
  if word in ["default", "any", "all"] { return {family: if preferred == "inet6" { "inet6" } else { "inet" }, raw: b"", length: 0} }
  let parts = word.split("/", 1)
  let family = if ":" in parts[0] { "inet6" } else { "inet" }
  let longest = if family == "inet6" { 128 } else { 32 }
  let length = if parts.len() == 1 { longest } else { nettools.decimal(parts[1]) ?? -1 }
  if let raw = raw_address(family, parts[0]) {
    return {family, raw, length} when length >= 0 and length <= longest
  }
  Err(stopped(f"Error: any valid prefix is expected rather than \"{word}\"."))
}

# Whether RAW lies in the network of WANTED.
pure inside(wanted: Prefix, raw: Bytes) -> Bool {
  return false when wanted.length > 0 and raw.len() != wanted.raw.len()
  let whole = wanted.length / 8
  return false when raw[0..whole] != wanted.raw[0..whole]
  let rest = wanted.length % 8
  return true when rest == 0
  let step = [1, 128, 64, 32, 16, 8, 4, 2][rest]
  (raw.byte_at(whole) ?? 0) / step == (wanted.raw.byte_at(whole) ?? 0) / step
}

type LinkChoice = {name: Str?, up: Bool, kind: Str?, master: Str?, scope: Int?, to: Prefix?, temporary: Str?}
pure link_choice(words: List[Str], view: show.View, addresses: Bool) -> Result[LinkChoice, Error] {
  var found: LinkChoice = LinkChoice(name: null, up: false, kind: null, master: null, scope: null, to: null, temporary: null)
  var at = 0
  while at < words.len() {
    let word = words[at]
    if word == "up" { found.up = true; at += 1; continue }
    if addresses and word in ["dynamic", "permanent", "secondary", "primary", "deprecated", "tentative"] { found.temporary = word; at += 1; continue }
    if word in ["dev", "type", "master"] or (addresses and word in ["scope", "to"]) {
      let value = value_after(words, at)?
      match word {
        "dev" => { found.name = value }
        "type" => { found.kind = value }
        "master" => { found.master = value }
        "scope" => { found.scope = numbered(value, "\"scope\" value", show.scope_number(value))? }
        else => { found.to = prefix_of(value, view.family)? }
      }
      at += 2
      continue
    }
    if found.name != null { return Err(stopped(f"Error: either \"dev\" is duplicate, or \"{word}\" is a garbage.", 255)) }
    found.name = word
    at += 1
  }
  found
}

pure keeps_flag(item: LinuxNetworkAddress, word: Str?) -> Bool {
  match word {
    "dynamic" => item.flags.bit_and(128) == 0
    "permanent" => item.flags.bit_and(128) != 0
    "secondary" => item.flags.bit_and(1) != 0
    "primary" => item.flags.bit_and(1) == 0
    "deprecated" => item.flags.bit_and(32) != 0
    "tentative" => item.flags.bit_and(64) != 0
    else => true
  }
}

pure keeps_address(view: show.View, item: LinuxNetworkAddress, choice: LinkChoice) -> Bool {
  return false when ! has_family(view, item.family) or ! keeps_flag(item, choice.temporary)
  if let scope = choice.scope { return false when item.scope != scope }
  if let wanted = choice.to {
    let raw = raw_address(item.family, item.local ?? item.address ?? "") ?? b""
    return false when item.family != wanted.family or ! inside(wanted, raw)
  }
  true
}

proc show_links(view: show.View, words: List[Str], addresses: Bool) [process, env, error] {
  let choice = link_choice(words, view, addresses)?
  let dump = observed()?
  let only = if let name = choice.name { link_index(dump.links, name)? } else { null }
  let master = if let name = choice.master { link_index(dump.links, name)? } else { null }
  # A listing of one family or prefix leaves out the devices without such an
  # address, and one by scope or flag only those that have just other addresses.
  let narrow = view.family != "" or choice.to != null
  for link in dump.links |> sort-by .ifindex {
    continue when only != null and link.ifindex != only
    continue when choice.up and link.flags.bit_and(1) == 0
    continue when choice.kind != null and link.kind != choice.kind
    continue when master != null and link.master_ifindex != master
    if ! addresses { print show.link_entry(view, link, dump.links); continue }
    let kept = [item for item in dump.addresses if item.ifindex == link.ifindex and keeps_address(view, item, choice)]
    continue when kept.is_empty() and (narrow or ! [item for item in dump.addresses if item.ifindex == link.ifindex].is_empty())
    for line in show.address_entry({...view, narrow}, link, kept, dump.links) { print $line }
  }
}

type RouteChoice = {to: Prefix?, near: Str, name: Str?, table: Int, protocol: Int?, gateway: Str?, scope: Int?}
proc show_routes(view: show.View, words: List[Str]) [process, env, error] {
  var choice: RouteChoice = RouteChoice(to: null, near: "exact", name: null, table: net_state.TABLE_MAIN, protocol: null, gateway: null, scope: null)
  var at = 0
  while at < words.len() {
    let word = words[at]
    match word {
      "dev" | "oif" => { choice.name = value_after(words, at)? }
      "via" => { choice.gateway = value_after(words, at)? }
      "proto" | "protocol" => { let value = value_after(words, at)?; choice.protocol = numbered(value, "\"protocol\"", show.protocol_number(value))? }
      "scope" => { let value = value_after(words, at)?; choice.scope = numbered(value, "\"scope\"", show.scope_number(value))? }
      "table" => { let value = value_after(words, at)?; choice.table = if value == "all" { 0 } else { numbered(value, "table id value", show.table_number(value))? } }
      "to" if at + 1 < words.len() and words[at + 1] in ["root", "match", "exact"] => { at -= 1 }
      "to" | "exact" => { choice.to = prefix_of(value_after(words, at)?, view.family)? }
      "root" | "match" => { choice.near = word; choice.to = prefix_of(value_after(words, at)?, view.family)? }
      else => { choice.to = prefix_of(word, view.family)?; at -= 1 }
    }
    at += 2
  }
  let dump = observed()?
  let names = show.link_names(dump.links)
  let only = if let name = choice.name { link_index(dump.links, name)? } else { null }
  # `ip route` alone means IPv4; `table all` means every family.
  let family = if view.family != "" { view.family } else if let wanted = choice.to { wanted.family } else if choice.table == 0 { "" } else { "inet" }
  let known: show.Known = show.Known(device: only != null, protocol: choice.protocol != null, table: choice.table != 0, scope: choice.scope != null, gateway: choice.gateway != null)
  for route in dump.routes {
    continue when family != "" and route.family != family
    continue when choice.table != 0 and route.table != choice.table
    # The kernel's cache holds copies of routes for single destinations.
    continue when route.flags.bit_and(512) != 0
    continue when only != null and route.output_ifindex != only
    continue when choice.protocol != null and route.protocol != choice.protocol
    continue when choice.scope != null and route.scope != choice.scope
    continue when choice.gateway != null and route.gateway != choice.gateway
    if let wanted = choice.to {
      let raw = raw_address(route.family, route.destination ?? (if route.family == "inet6" { "::" } else { "0.0.0.0" })) ?? b""
      let length = route.destination_prefix_length
      match choice.near {
        "root" => { continue when length < wanted.length or ! inside(wanted, raw) }
        "match" => { continue when length > wanted.length or ! inside({family: route.family, raw, length}, if wanted.length == 0 { raw } else { wanted.raw }) }
        else => { continue when length != wanted.length or ! inside(wanted, raw) }
      }
    }
    print show.route_entry(view, route, names, known)
  }
}

pure number_attribute(kind: Int, value: Int) -> Bytes { raw_attribute(kind, bytes.pack_le(value, 4) ?? b"") }
pure raw_attribute(kind: Int, data: Bytes) -> Bytes {
  let length = 4 + data.len()
  bytes.concat([bytes.pack_le(length, 2) ?? b"", bytes.pack_le(kind, 2) ?? b"", data, bytes.zero((4 - length % 4) % 4) ?? b""])
}

pure shown_address(raw: Bytes) -> Str? {
  if raw.len() == 4 { nettools.ipv4_text(raw, 0) } else if raw.len() == 16 { icmp.ipv6_text(raw) } else { null }
}

# Asks the kernel which route it would take, as sending there does.
proc route_get(view: show.View, words: List[Str]) [process, net, env, error] {
  if words.is_empty() { return Err(stopped("Command line is not complete. Try option \"help\"", 255)) }
  let given = if words[0] == "to" { value_after(words, 0)? } else { words[0] }
  let wanted = prefix_of(given, view.family)?
  let rest = words[if words[0] == "to" { 2 } else { 1 }..]
  let dump = observed()?
  let names = show.link_names(dump.links)
  var extra = b""
  var at = 0
  while at < rest.len() {
    let value = value_after(rest, at)?
    match rest[at] {
      "from" => { extra = bytes.concat([extra, raw_attribute(2, prefix_of(value, wanted.family)?.raw)]) }
      "oif" | "dev" => { extra = bytes.concat([extra, number_attribute(4, link_index(dump.links, value)?)]) }
      "iif" => { extra = bytes.concat([extra, number_attribute(3, link_index(dump.links, value)?)]) }
      else => { return Err(stopped(f"Error: argument \"{rest[at]}\" is wrong: not known to \"route get\"")) }
    }
    at += 2
  }
  let c = linux.net_constants()
  let number = if wanted.family == "inet6" { c.AF_INET6 } else { c.AF_INET }
  let header = bytes.concat([bytes.from_ints([number, wanted.raw.len() * 8, 0, 0, 0, 0, 0, 0])?, bytes.zero(4)?])
  let fd = linux.netlink_open(c.NETLINK_ROUTE)?
  defer unix.close_fd(fd)
  # RTM_GETROUTE is the request two after RTM_NEWROUTE.
  let replies = linux.netlink_request(fd, c.RTM_NEWROUTE + 2, c.NLM_F_REQUEST, bytes.concat([header, raw_attribute(1, wanted.raw), extra])) ?? { |failure|
    return Err(stopped(f"RTNETLINK answers: {net_state.errno_text(failure.errno ?? 0)}", 2))
  }
  for reply in replies {
    continue when reply.payload.len() < 12
    let raw = reply.payload
    let attributes = [{kind: item.kind, data: item.data} for item in nettools.attributes_of(raw, 12)]
    var route: LinuxNetworkRoute = {
      family: wanted.family, destination_prefix_length: raw.byte_at(1) ?? 0, source_prefix_length: raw.byte_at(2) ?? 0,
      destination: null, source: null, gateway: null, preferred_source: null, output_ifindex: null, input_ifindex: null,
      table: raw.byte_at(4) ?? 0, tos: raw.byte_at(3) ?? 0, priority: null, route_type: raw.byte_at(7) ?? 0,
      protocol: raw.byte_at(5) ?? 0, scope: raw.byte_at(6) ?? 0, flags: 0, nexthops: [], attributes,
    }
    for item in attributes {
      match item.kind {
        1 => { route.destination = shown_address(item.data) }
        2 => { route.source = shown_address(item.data) }
        4 => { route.output_ifindex = bytes.unpack_le(item.data, 4)? }
        5 => { route.gateway = shown_address(item.data) }
        6 => { route.priority = bytes.unpack_le(item.data, 4)? }
        7 => { route.preferred_source = shown_address(item.data) }
        else => {}
      }
    }
    print show.found_route(view, route, names, unix.id()?.euid)
  }
}

proc show_neighbours(view: show.View, words: List[Str]) [process, net, env, error] {
  var name = null
  var at = 0
  while at < words.len() {
    if words[at] == "dev" { name = value_after(words, at)?; at += 2; continue }
    return Err(stopped(f"Error: argument \"{words[at]}\" is wrong: only \"dev\" is known here"))
  }
  let dump = observed()?
  let names = show.link_names(dump.links)
  let only = if let wanted = name { link_index(dump.links, wanted)? } else { null }
  let c = linux.net_constants()
  let fd = linux.netlink_open(c.NETLINK_ROUTE)?
  defer unix.close_fd(fd)
  for reply in linux.netlink_request(fd, c.RTM_GETNEIGH, c.NLM_F_REQUEST.bit_or(c.NLM_F_DUMP), bytes.zero(NEIGHBOUR_HEADER)?)? {
    let raw = reply.payload
    continue when reply.type != c.RTM_NEWNEIGH or raw.len() < NEIGHBOUR_HEADER
    let number = raw.byte_at(0) ?? 0
    let family = if number == c.AF_INET { "inet" } else if number == c.AF_INET6 { "inet6" } else { "" }
    var entry: show.Neighbour = show.Neighbour(family:, address: "", ifindex: bytes.unpack_le(raw, 4, 4)?, hardware: b"", state: bytes.unpack_le(raw, 2, 8)?, flags: raw.byte_at(10) ?? 0)
    # Entries that need no resolving, such as those for multicast, are left out as `ip` does.
    continue when family == "" or ! has_family(view, family) or entry.state.bit_and(64) != 0 or (only != null and entry.ifindex != only)
    for item in nettools.attributes_of(raw, NEIGHBOUR_HEADER) {
      if item.kind == 1 { entry.address = shown_address(item.data) ?? "" } else if item.kind == 2 { entry.hardware = item.data }
    }
    print show.neighbour_entry(view, entry, names, {device: only != null, protocol: false, table: false, scope: false, gateway: false})
  }
}

proc show_rules(view: show.View) [process, env, error] {
  for rule in observed()?.rules { print show.rule_entry(view, rule) when rule.family == (if view.family == "" { "inet" } else { view.family }) }
}

proc observe() [process, env, error] -> Result[net_state.State, Error] {
  net_state.observe()?
}

proc change(request: net_state.Change) [process, net, error] {
  net_state.apply(request)
}

pure device(state: net_state.State, name: Str) -> Result[net_state.Link, Error] {
  for link in state.links {
    return Ok(link) when link.name == name
  }
  fail f"cannot find device \"{name}\""
}

pure family_of(text: Str) -> net_state.Family {
  if text.find(":") == null { .Inet } else { .Inet6 }
}

pure host_length(family: net_state.Family) -> Int {
  if family == .Inet { 32 } else { 128 }
}

type HostPrefix = {host: Str, family: net_state.Family, prefix: Int}

pure parsed_prefix(word: Str) -> Result[HostPrefix, Error] {
  guard let slash = word.find("/") else {
    let family = family_of(word)
    return Ok({host: word, family, prefix: host_length(family)})
  }
  let host = word.byte_slice(0, length: slash)
  let family = family_of(host)
  guard let prefix = nettools.decimal(word.byte_slice(slash + 1)) else { fail f"invalid prefix \"{word}\"" }
  fail f"invalid prefix \"{word}\"" when prefix > host_length(family)
  Ok({host, family, prefix})
}

proc link_set(words: List[Str]) [process, env, net, error] {
  let rest = if words.get(0) == Ok("dev") { words[1..] } else { words }
  if rest.len() < 2 { return Err(stopped("Command line is not complete. Try option \"help\"", 255)) }
  let state = observe()?
  let link = device(state, rest[0])?
  let changes: List[Bytes] = collect {
    var at = 1
    while at < rest.len() {
      let word = rest[at]
      if word in ["up", "down"] { at += 1; continue }
      if word == "nomaster" { yield number_attribute(10, 0); at += 1; continue }
      let value = value_after(rest, at)?
      match word {
        "mtu" => { yield number_attribute(4, numbered(value, "\"mtu\" value", nettools.decimal(value))?) }
        "txqueuelen" | "txqlen" | "qlen" => { yield number_attribute(13, numbered(value, "\"txqueuelen\" value", nettools.decimal(value))?) }
        "name" => { yield raw_attribute(3, bytes.concat([bytes.from_text(value), b"\0"])) }
        "master" => { yield number_attribute(10, device(state, value)?.ifindex) }
        "address" => {
          guard let mac = nettools.ether_parse(value) else { fail f"\"{value}\" is not a hardware address" }
          yield raw_attribute(1, mac)
        }
        else => { fail f"expected up or down, not \"{word}\"" }
      }
      at += 2
    }
  }
  # The kernel renames only a device that is down, so `down` goes first and `up` last.
  change(.LinkDown(link.ifindex)) when "down" in rest
  if ! changes.is_empty() {
    let c = linux.net_constants()
    let payload = bytes.concat([bytes.zero(4)?, bytes.pack_le(link.ifindex, 4)?, bytes.zero(8)?, @changes])
    let answer = linux.netlink_route_request(c.RTM_NEWLINK, c.NLM_F_REQUEST.bit_or(c.NLM_F_ACK), payload, net_state.CHANGE_TIMEOUT_MS)?
    return Err(net_state.ChangeFailure.Refused(errno: answer.errno, message: net_state.errno_text(answer.errno))) when answer.errno != 0
  }
  change(.LinkUp(link.ifindex)) when "up" in rest
  Ok()
}

# The last address of the network of LOCAL, which `broadcast +` stands for.
pure last_address(local: Str, prefix: Int) -> Str? {
  guard let raw = nettools.ipv4_parse(local) else { return null }
  let mask = nettools.prefix_mask(prefix)
  let last = [(raw.byte_at(at) ?? 0).bit_or(255 - (mask.byte_at(at) ?? 0)) for at in range(4)]
  nettools.ipv4_text(bytes.from_ints(last) ?? b"", 0)
}

type AddressWords = {address: Str, name: Str?, broadcast: Str?, peer: Str?, scope: Int?}
pure address_words(words: List[Str]) -> Result[AddressWords, Error] {
  var found: AddressWords = AddressWords(address: "", name: null, broadcast: null, peer: null, scope: null)
  var at = 0
  while at < words.len() {
    match words[at] {
      "dev" => { found.name = value_after(words, at)? }
      "broadcast" | "brd" => { found.broadcast = value_after(words, at)? }
      "peer" | "remote" => { found.peer = value_after(words, at)? }
      "local" => { found.address = value_after(words, at)? }
      "scope" => { let value = value_after(words, at)?; found.scope = numbered(value, "\"scope\" value", show.scope_number(value))? }
      else => {
        guard found.address == "" else { return Err(stopped(f"Error: either \"local\" is duplicate, or \"{words[at]}\" is a garbage.", 255)) }
        found.address = words[at]
        at -= 1
      }
    }
    at += 2
  }
  if found.name == null { return Err(stopped("Not enough information: \"dev\" argument is required.", 255)) }
  if found.address == "" { return Err(stopped("Command line is not complete. Try option \"help\"", 255)) }
  found
}

proc address_change(action: Str, words: List[Str]) [process, env, net, error] {
  let given = address_words(words)?
  let word = given.address
  let state = observe()?
  let name = given.name ?? ""
  let link = device(state, name)?
  let wanted = parsed_prefix(word)?
  if action == "del" {
    let matches = [item for item in net_state.addresses_of(state, link.ifindex) if item.family == wanted.family and item.local == wanted.host and (item.prefix == wanted.prefix or "/" not in word)]
    fail f"{word} is not an address of {name}" when matches.is_empty()
    return change(.RemoveAddress(matches[0]))
  }
  # With a peer, the prefix length belongs to the peer's network.
  let far = if let peer = given.peer { parsed_prefix(peer)? } else { null }
  let prefix = far?.prefix ?? wanted.prefix
  let broadcast = if given.broadcast == "+" { last_address(wanted.host, prefix) } else if given.broadcast == "-" { null } else { given.broadcast }
  let scope = given.scope ?? (if wanted.host.starts_with("127.") { 254 } else { 0 })
  let item: net_state.Address = net_state.Address(ifindex: link.ifindex, family: wanted.family, local: wanted.host, prefix:, peer: far?.host, broadcast:, scope:, flags: 0, lifetimes: null)
  change(if action == "add" { .AddAddress(item) } else { .ReplaceAddress(item) })
}

proc address_flush(view: show.View, words: List[Str]) [process, env, net, error] {
  let rest = if words.get(0) == Ok("dev") { words[1..] } else { words }
  fail "Flush requires arguments." when rest.is_empty()
  let choice = link_choice(rest, view, true)?
  let state = observe()?
  let link = device(state, choice.name ?? "")?
  let doomed = [item for item in observed()?.addresses if item.ifindex == link.ifindex and keeps_address(view, item, choice)]
  for item in doomed {
    # Removing a first address can take the others of its network with it.
    for present in net_state.addresses_of(observe()?, link.ifindex) {
      change(.RemoveAddress(present)) when present.local == item.local and present.prefix == item.prefix_length
    }
  }
}

type RouteWords = {destination: Str, gateway: Str?, device: Str?, metric: Int, source: Str?, table: Int, protocol: Int?, scope: Int?}

proc route_words(words: List[Str]) [process, error] -> Result[RouteWords, Error] {
  fail "expected a route destination" when words.is_empty()
  let first = if words[0] == "to" and words.len() > 1 { 1 } else { 0 }
  var found: RouteWords = RouteWords(destination: words[first], gateway: null, device: null, metric: 0, source: null, table: net_state.TABLE_MAIN, protocol: null, scope: null)
  var at = first + 1
  while at < words.len() {
    fail f"\"{words[at]}\" needs a value" when at + 1 >= words.len()
    let value = words[at + 1]
    match words[at] {
      "via" => { found.gateway = value }
      "dev" => { found.device = value }
      "src" => { found.source = value }
      "table" => { found.table = numbered(value, "table id value", show.table_number(value))? }
      "proto" | "protocol" => { found.protocol = numbered(value, "\"protocol\"", show.protocol_number(value))? }
      "scope" => { found.scope = numbered(value, "\"scope\" value", show.scope_number(value))? }
      "metric" | "priority" | "preference" => {
        guard let metric = nettools.decimal(value) else { fail f"invalid metric \"{value}\"" }
        found.metric = metric
      }
      else => { fail f"unknown route option \"{words[at]}\"" }
    }
    at += 2
  }
  Ok(found)
}

type RouteSelector = {family: net_state.Family, destination: Str?, prefix: Int, gateway: Str?, ifindex: Int?, metric: Int, table: Int}

pure route_matches(item: net_state.Route, wanted: RouteSelector) -> Bool {
  return false when item.family != wanted.family or item.table != wanted.table or item.prefix != wanted.prefix or item.hops.len() != 1
  return false when wanted.prefix > 0 and item.destination != wanted.destination
  return false when wanted.metric != 0 and item.priority != wanted.metric
  let hop = item.hops[0]
  return false when wanted.gateway != null and hop.gateway != wanted.gateway
  wanted.ifindex == null or hop.ifindex == wanted.ifindex
}

pure route_selector(state: net_state.State, words: RouteWords, preferred: Str) -> Result[RouteSelector, Error] {
  let ifindex = if let name = words.device { device(state, name)?.ifindex } else { null }
  let {gateway, metric, table, ..} = words
  if words.destination == "default" {
    let family: net_state.Family = if let via = gateway { family_of(via) } else if preferred == "inet6" { .Inet6 } else { .Inet }
    return Ok({family, destination: null, prefix: 0, gateway, ifindex, metric, table})
  }
  let target = parsed_prefix(words.destination)?
  Ok({family: target.family, destination: target.host, prefix: target.prefix, gateway, ifindex, metric, table})
}

proc route_change(view: show.View, action: Str, words: List[Str]) [process, env, net, error] {
  let state = observe()?
  let given = route_words(words)?
  let wanted = route_selector(state, given, view.family)?
  if action == "del" {
    let matches = [item for item in state.routes if route_matches(item, wanted)]
    fail f"no route matches \"{words.join(" ")}\"" when matches.is_empty()
    return change(.RemoveRoute(matches[0]))
  }
  fail "a route needs dev or via" when wanted.ifindex == null and wanted.gateway == null
  if action == "replace" {
    # The kernel tells routes apart by destination, table and metric.
    for item in state.routes {
      let same = item.family == wanted.family and item.table == wanted.table and item.prefix == wanted.prefix and item.priority == wanted.metric and (wanted.prefix == 0 or item.destination == wanted.destination)
      change(.RemoveRoute(item)) when same and item.hops.len() == 1
    }
  }
  let c = linux.net_constants()
  let near = if wanted.family == .Inet and wanted.gateway == null { c.RT_SCOPE_LINK } else { c.RT_SCOPE_UNIVERSE }
  change(
    .AddRoute({
      family: wanted.family,
      table: wanted.table,
      destination: wanted.destination,
      prefix: wanted.prefix,
      source: null,
      source_prefix: 0,
      preferred_source: given.source,
      tos: 0,
      priority: wanted.metric,
      protocol: given.protocol ?? c.RTPROT_BOOT,
      scope: given.scope ?? near,
      route_type: c.RTN_UNICAST,
      flags: 0,
      hops: [{ifindex: wanted.ifindex, gateway: wanted.gateway}],
      other_attributes: [],
    }),
  )
}

type Parsed = {view: show.View, words: List[Str], action: Str}

proc parsed_options(argv: List[Str]) [process, error] -> Result[Parsed, Error] {
  var view: show.View = show.View(family: "", narrow: false, brief: false, oneline: false, stats: false, color: false)
  var at = 0
  while at < argv.len() and argv[at].starts_with("-") {
    let word = argv[at].byte_slice(if argv[at].starts_with("--") { 2 } else { 1 })
    at += 1
    if word == "4" { view.family = "inet"; continue }
    if word == "6" { view.family = "inet6"; continue }
    let when_text = word.split("=", 1)
    match whole_word(when_text[0], ["family", "brief", "oneline", "statistics", "stats", "color", "help", "Version"]) {
      "family" => {
        let value = value_after(argv, at - 1)?
        if value not in ["inet", "inet6"] { return Err(stopped(f"Error: argument \"{value}\" is wrong: invalid protocol family", 255)) }
        view.family = value
        at += 1
      }
      "brief" => { view.brief = true }
      "oneline" => { view.oneline = true }
      "statistics" | "stats" => { view.stats = true }
      "color" => {
        let choice = when_text.get(1) ?? "always"
        if choice not in ["always", "auto", "never"] { return Err(stopped(f"Error: argument \"{choice}\" is wrong: use always, auto or never")) }
        view.color = choice == "always" or (choice == "auto" and unix.isatty(1))
      }
      "help" => { return {view, words: [], action: "help"} }
      "Version" => { return {view, words: [], action: "version"} }
      else => { return Err(stopped(f"Option \"{argv[at - 1]}\" is unknown, try \"ip -help\".", 255)) }
    }
  }
  {view, words: argv[at..], action: "run"}
}

proc dispatch(view: show.View, words: List[Str]) [process, env, net, error] {
  return Err(stopped(nettools.chomp(USAGE), 255)) when words.is_empty()
  guard let object = whole_word(words[0], OBJECTS) else { return Err(stopped(f"Object \"{words[0]}\" is unknown, try \"ip help\".")) }
  if object == "help" or words[1..].get(0) == Ok("help") { print nettools.chomp(USAGE); return }
  let rest = words[1..]
  let word = rest.get(0) ?? "show"
  let after = if rest.is_empty() { [] } else { rest[1..] }
  match object {
    "address" => {
      # `ip addr dev eth0` is an old short form of `ip addr show dev eth0`.
      return show_links(view, rest, true) when word == "dev"
      match chosen(object, word, ["add", "change", "chg", "replace", "delete", "show", "list", "lst", "flush"])? {
        "show" => { show_links(view, after, true) }
        "add" => { address_change("add", after) }
        "delete" => { address_change("del", after) }
        "flush" => { address_flush(view, after) }
        else => { address_change("replace", after) }
      }
    }
    "link" => {
      return show_links(view, rest, false) when word == "dev"
      match chosen(object, word, ["set", "show", "list", "lst"])? {
        "set" => { link_set(after) }
        else => { show_links(view, after, false) }
      }
    }
    "route" => {
      match chosen(object, word, ["list", "show", "lst", "get", "add", "replace", "delete"])? {
        "show" => { show_routes(view, after) }
        "get" => { route_get(view, after) }
        "add" => { route_change(view, "add", after) }
        "replace" => { route_change(view, "replace", after) }
        else => { route_change(view, "del", after) }
      }
    }
    "rule" => { let _ = chosen(object, word, SHOW)?; show_rules(view) }
    else => { let _ = chosen(object, word, SHOW)?; show_neighbours(view, after) }
  }
  Ok()
}

proc perform(argv: List[Str]) [process, env, net, error] {
  let parsed = parsed_options(argv)?
  if parsed.action == "help" { print nettools.chomp(USAGE); return }
  if parsed.action == "version" { print "ip utility, XSH core"; return }
  dispatch(parsed.view, parsed.words)
}

proc main(...argv: List[Str]) [process, env, net, error] {
  match perform(argv) {
    Ok(_) => {}
    Err(IpError.Stop {message, code}) => {
      eprint $message
      exit code
    }
    Err(net_state.ChangeFailure.Refused {message, ..}) => {
      eprint f"RTNETLINK answers: {message}"
      exit 2
    }
    Err(failure) => {
      eprint f"ip: {failure.message}"
      exit 1
    }
  }
}
