##! The listings of `ip`, laid out as iproute2 prints them, since people and
##! scripts pick fields out of them by position.
use net_state
use nettools

## How a listing is printed. FAMILY is `inet`, `inet6` or empty for both.
## NARROW leaves out the hardware address beside chosen addresses.
export type View = {family: Str, narrow: Bool, brief: Bool, oneline: Bool, stats: Bool, color: Bool}

const NONE_SCOPES = [{number: 0, name: "global"}, {number: 200, name: "site"}, {number: 253, name: "link"}, {number: 254, name: "host"}, {number: 255, name: "nowhere"}]
const ROUTE_TYPES = [
  {number: 1, name: "unicast"}, {number: 2, name: "local"}, {number: 3, name: "broadcast"}, {number: 4, name: "anycast"},
  {number: 5, name: "multicast"}, {number: 6, name: "blackhole"}, {number: 7, name: "unreachable"}, {number: 8, name: "prohibit"},
  {number: 9, name: "throw"}, {number: 10, name: "nat"},
]
const PROTOCOLS = [
  {number: 0, name: "unspec"}, {number: 1, name: "redirect"}, {number: 2, name: "kernel"}, {number: 3, name: "boot"},
  {number: 4, name: "static"}, {number: 9, name: "ra"}, {number: 12, name: "bird"}, {number: 16, name: "dhcp"},
  {number: 18, name: "keepalived"}, {number: 42, name: "babel"}, {number: 186, name: "bgp"}, {number: 187, name: "isis"},
  {number: 188, name: "ospf"}, {number: 189, name: "rip"}, {number: 192, name: "eigrp"},
]
const TABLES = [{number: 253, name: "default"}, {number: 254, name: "main"}, {number: 255, name: "local"}]
const METRICS = [
  {number: 2, name: "mtu"}, {number: 3, name: "window"}, {number: 4, name: "rtt"}, {number: 5, name: "rttvar"}, {number: 6, name: "ssthresh"},
  {number: 7, name: "cwnd"}, {number: 8, name: "advmss"}, {number: 9, name: "reordering"}, {number: 10, name: "hoplimit"},
  {number: 11, name: "initcwnd"}, {number: 13, name: "rto_min"}, {number: 14, name: "initrwnd"}, {number: 15, name: "quickack"},
]
const NEIGHBOUR_STATES = [
  {number: 1, name: "INCOMPLETE"}, {number: 2, name: "REACHABLE"}, {number: 4, name: "STALE"}, {number: 8, name: "DELAY"},
  {number: 16, name: "PROBE"}, {number: 32, name: "FAILED"}, {number: 64, name: "NOARP"}, {number: 128, name: "PERMANENT"},
]
const LINK_FLAGS = [
  {number: 8, name: "LOOPBACK"}, {number: 2, name: "BROADCAST"}, {number: 16, name: "POINTOPOINT"}, {number: 4096, name: "MULTICAST"},
  {number: 128, name: "NOARP"}, {number: 512, name: "ALLMULTI"}, {number: 256, name: "PROMISC"}, {number: 1024, name: "MASTER"},
  {number: 2048, name: "SLAVE"}, {number: 4, name: "DEBUG"}, {number: 32768, name: "DYNAMIC"}, {number: 16384, name: "AUTOMEDIA"},
  {number: 8192, name: "PORTSEL"}, {number: 32, name: "NOTRAILERS"}, {number: 1, name: "UP"}, {number: 65536, name: "LOWER_UP"},
  {number: 131072, name: "DORMANT"}, {number: 262144, name: "ECHO"},
]
const ADDRESS_FLAGS = [
  {number: 2, name: "nodad"}, {number: 4, name: "optimistic"}, {number: 8, name: "dadfailed"}, {number: 16, name: "home"},
  {number: 32, name: "deprecated"}, {number: 64, name: "tentative"}, {number: 128, name: "permanent"}, {number: 256, name: "mngtmpaddr"},
  {number: 512, name: "noprefixroute"}, {number: 1024, name: "autojoin"}, {number: 2048, name: "stable-privacy"},
]
const LINK_TYPES = [
  {number: 1, name: "ether"}, {number: 32, name: "infiniband"}, {number: 512, name: "ppp"}, {number: 768, name: "ipip"},
  {number: 769, name: "tunnel6"}, {number: 772, name: "loopback"}, {number: 776, name: "sit"}, {number: 778, name: "gre"},
  {number: 801, name: "ieee802.11"}, {number: 823, name: "gre6"}, {number: 65534, name: "none"},
]
const OPERATION_STATES = ["UNKNOWN", "NOTPRESENT", "DOWN", "LOWERLAYERDOWN", "TESTING", "DORMANT", "UP"]
const FOREVER = 4294967295

type Named = {number: Int, name: Str}
type Attribute = {kind: Int, data: Bytes}

pure name_of(names: List[Named], number: Int) -> Str {
  for entry in names { return entry.name when entry.number == number }
  f"{number}"
}

pure number_of(names: List[Named], word: Str) -> Int? {
  for entry in names { return entry.number when entry.name == word }
  nettools.decimal(word)
}

## The number of a scope, routing table or route protocol given by name or number.
export pure scope_number(word: Str) -> Int? { number_of(NONE_SCOPES, word) }
## The number of a routing table given by name or number.
export pure table_number(word: Str) -> Int? { number_of(TABLES, word) }
## The number of a route protocol given by name or number.
export pure protocol_number(word: Str) -> Int? { number_of(PROTOCOLS, word) }

pure painted(view: View, code: Str, text: Str) -> Str {
  if view.color and text != "" { f"\x1b[{code}m{text}\x1b[0m" } else { text }
}
pure device_name(view: View, text: Str) -> Str { painted(view, "36", text) }
pure address_text(view: View, family: Str, text: Str) -> Str { painted(view, if family == "inet6" { "34" } else { "35" }, text) }

pure data_of(attributes: List[Attribute], kind: Int) -> Bytes? {
  # The two highest bits of a kind only say how its data is packed.
  for entry in attributes { return entry.data when entry.kind.bit_and(16383) == kind }
  null
}
pure number_in(attributes: List[Attribute], kind: Int) -> Int? {
  guard let data = data_of(attributes, kind) else { return null }
  bytes.unpack_le(data, if data.len() < 4 { data.len() } else { 4 }) ?? 0
}
pure text_in(attributes: List[Attribute], kind: Int) -> Str? {
  guard let data = data_of(attributes, kind) else { return null }
  data[0..data.find(b"\0") ?? data.len()].utf8() ?? "?"
}

pure hardware(raw: Bytes) -> Str { nettools.address_text(raw, raw.len(), ":", false) }

pure link_flags(link: LinuxNetworkLink, links: List[LinuxNetworkLink]) -> Str {
  let {flags, ..} = link
  let names = [entry.name for entry in LINK_FLAGS if flags.bit_and(entry.number) != 0]
  let carrier = if flags.bit_and(1) != 0 and flags.bit_and(64) == 0 { ["NO-CARRIER"] } else { [] }
  # The device below is in this listing too, unless it is in another namespace.
  let below = if data_of(link.attributes, 37) == null { [other for other in links if other.ifindex == link.lower_ifindex and other.flags.bit_and(1) == 0] } else { [] }
  [@carrier, @names, @if below.is_empty() { [] } else { ["M-DOWN"] }].join(",")
}

## The name of each link by its index.
export pure link_names(links: List[LinuxNetworkLink]) -> Map[Int, Str] {
  {link.ifindex: link.name ?? "?" for link in links}
}

# The link that LINK sits on or is paired with, as `@NAME`. An index of another
# network namespace has no name here.
pure lower_name(link: LinuxNetworkLink, names: Map[Int, Str]) -> Str {
  guard let lower = link.lower_ifindex else { return "" }
  return "@NONE" when lower == 0
  return f"@if{lower}" when data_of(link.attributes, 37) != null
  f"@{names.get(lower) ?? f"if{lower}"}"
}

pure state_text(view: View, link: LinuxNetworkLink) -> Str {
  let state = link.operstate ?? 0
  let name = OPERATION_STATES.get(state) ?? f"{state}"
  if name == "UP" { painted(view, "32", name) } else if name == "DOWN" { painted(view, "31", name) } else { name }
}

pure link_head(view: View, link: LinuxNetworkLink, links: List[LinuxNetworkLink], mode: Bool) -> Str {
  let names = link_names(links)
  let parts = collect {
    yield f"{link.ifindex}: {device_name(view, link.name ?? "?")}{lower_name(link, names)}: <{link_flags(link, links)}>"
    if let mtu = link.mtu { yield f"mtu {mtu}" }
    if let queue = text_in(link.attributes, 6) { yield f"qdisc {queue}" }
    if let master = link.master_ifindex { yield f"master {names.get(master) ?? f"if{master}"}" }
    yield f"state {state_text(view, link)}"
    yield f"mode {if number_in(link.attributes, 17) == 1 { "DORMANT" } else { "DEFAULT" }}" when mode
    let group = number_in(link.attributes, 27) ?? 0
    yield f"group {if group == 0 { "default" } else { f"{group}" }}"
    let queued = number_in(link.attributes, 13) ?? 0
    yield f"qlen {queued}" when queued > 0
  }
  parts.join(" ")
}

pure hardware_lines(view: View, link: LinuxNetworkLink) -> List[Str] {
  collect {
    let own = link.address ?? b""
    let broadcast = link.broadcast ?? b""
    let namespace = if let id = number_in(link.attributes, 37) { f" link-netnsid {id}" } else { "" }
    yield f"    link/{name_of(LINK_TYPES, link.hardware_type)} {painted(view, "33", hardware(own))}{if broadcast.is_empty() { "" } else { f" brd {painted(view, "33", hardware(broadcast))}" }}{namespace}"
  }
}

# The other names of a device, which come last in its entry.
pure other_names(link: LinuxNetworkLink) -> List[Str] {
  guard let properties = data_of(link.attributes, 52) else { return [] }
  [f"    altname {text_in([property], 53) ?? ""}" for property in nettools.attributes_of(properties, 0) if property.kind == 53]
}

pure counted(title: Str, names: List[Str], values: List[Int], others: List[Int]) -> List[Str] {
  let widths = collect {
    for index in range(names.len()) {
      let longest = if values[index] > others[index] { values[index] } else { others[index] }
      let needed = f"{longest}".byte_len()
      let least = if index == 0 { 10 } else if index == 2 { 6 } else { 7 }
      yield if needed > least { needed } else { least }
    }
  }
  [f"    {title}{right_aligned(names, widths).byte_slice(3)}           ", f"    {right_aligned([f"{value}" for value in values], widths)} "]
}

pure right_aligned(cells: List[Str], widths: List[Int]) -> Str {
  let shown = collect { for index, cell in cells { yield f"{" ".repeat(widths[index] - cell.byte_len()) ?? ""}{cell}" } }
  shown.join(" ")
}

# rtnl_link_stats64: the counters in the order of its fields.
pure stat_lines(link: LinuxNetworkLink) -> List[Str] {
  let wide = data_of(link.attributes, 23)
  let found = if wide == null { data_of(link.attributes, 7) } else { wide }
  guard let data = found else { return [] }
  let width = if wide == null { 4 } else { 8 }
  let received = [bytes.unpack_le(data, width, index * width) ?? 0 for index in [2, 0, 4, 6, 14, 8]]
  let sent = [bytes.unpack_le(data, width, index * width) ?? 0 for index in [3, 1, 5, 7, 17, 9]]
  counted("RX:", ["bytes", "packets", "errors", "dropped", "missed", "mcast"], received, sent).extend(counted("TX:", ["bytes", "packets", "errors", "dropped", "carrier", "collsns"], sent, received))
}

pure padded(text: Str, width: Int) -> Str {
  let short = width - text.count_chars()
  if short > 0 { f"{text}{" ".repeat(short) ?? ""}" } else { text }
}

pure brief_head(view: View, link: LinuxNetworkLink, names: Map[Int, Str]) -> Str {
  let name = padded(f"{link.name ?? "?"}{lower_name(link, names)}", 16)
  let state = OPERATION_STATES.get(link.operstate ?? 0) ?? "?"
  let shown = padded(state, 14)
  f"{device_name(view, name)} {if state == "UP" { painted(view, "32", shown) } else if state == "DOWN" { painted(view, "31", shown) } else { shown }} "
}

pure joined(view: View, lines: List[Str]) -> Str { lines.join(if view.oneline { "\\" } else { "\n" }) }

## The entry of one link, as `ip link` prints it.
export pure link_entry(view: View, link: LinuxNetworkLink, links: List[LinuxNetworkLink]) -> Str {
  if view.brief { return f"{brief_head(view, link, link_names(links))}{painted(view, "33", hardware(link.address ?? b""))} <{link_flags(link, links)}> " }
  joined(view, [link_head(view, link, links, true), @hardware_lines(view, link), @if view.stats { stat_lines(link) } else { [] }, @other_names(link)])
}

pure lifetime_text(seconds: Int?) -> Str {
  if seconds == null or seconds == FOREVER { "forever" } else { f"{seconds}sec" }
}

# The address with its peer and prefix length, as in `10.0.0.1 peer 10.0.0.2/32`.
pure address_words(view: View, item: LinuxNetworkAddress) -> Str {
  let far = item.address ?? item.local ?? ""
  let own = item.local ?? far
  let peer = if own == far { "" } else { f" peer {address_text(view, item.family, far)}" }
  f"{address_text(view, item.family, own)}{peer}/{item.prefix_length}"
}

pure address_flags(item: LinuxNetworkAddress) -> Str {
  let words = collect {
    yield if item.family == "inet6" { "temporary " } else { "secondary " } when item.flags.bit_and(1) != 0
    for entry in ADDRESS_FLAGS {
      let on = item.flags.bit_and(entry.number) != 0
      if entry.number == 128 {
        yield "dynamic " when ! on
      } else {
        yield f"{entry.name} " when on
      }
    }
  }
  words.join("")
}

pure address_lines(view: View, item: LinuxNetworkAddress) -> List[Str] {
  let broadcast = if let announced = item.broadcast { f"brd {address_text(view, item.family, announced)} " } else { "" }
  let label = if item.family == "inet" { item.label ?? "" } else { "" }
  [
    f"    {item.family} {address_words(view, item)} {broadcast}scope {name_of(NONE_SCOPES, item.scope)} {address_flags(item)}{label}",
    f"       valid_lft {lifetime_text(item.valid_lifetime_seconds)} preferred_lft {lifetime_text(item.preferred_lifetime_seconds)}",
  ]
}

## The entry of one link with ADDRESSES, as `ip addr` prints it: one line for
## each address in the one-line form.
export pure address_entry(view: View, link: LinuxNetworkLink, addresses: List[LinuxNetworkAddress], links: List[LinuxNetworkLink]) -> List[Str] {
  if view.brief { return [f"{brief_head(view, link, link_names(links))}{[f"{address_words(view, item)} " for item in addresses].join("")}"] }
  if view.oneline { return [f"{link.ifindex}: {device_name(view, link.name ?? "?")}{joined(view, address_lines(view, item))}" for item in addresses] }
  let lines = [link_head(view, link, links, false)].extend(if ! view.narrow { hardware_lines(view, link).extend(other_names(link)) } else { [] })
  let own = collect { for item in addresses { yield @address_lines(view, item) } }
  [@lines, @own, @if view.stats { stat_lines(link) } else { [] }]
}

## What a route listing leaves out, since the caller asked for just that.
export type Known = {device: Bool, protocol: Bool, table: Bool, scope: Bool, gateway: Bool}

pure full_length(family: Str) -> Int { if family == "inet6" { 128 } else { 32 } }

## The destination of a route or rule: an address, a prefix, or EMPTY for none.
export pure prefix_text(view: View, family: Str, address: Str?, length: Int, empty: Str) -> Str {
  return empty when length == 0
  let shown = address_text(view, family, address ?? (if family == "inet6" { "::" } else { "0.0.0.0" }))
  if length == full_length(family) { shown } else { f"{shown}/{length}" }
}

pure metric_words(attributes: List[Attribute]) -> List[Str] {
  guard let raw = data_of(attributes, 8) else { return [] }
  [f"{name_of(METRICS, entry.kind)} {number_in([entry], entry.kind) ?? 0}" for entry in nettools.attributes_of(raw, 0)]
}

pure hop_flags(flags: Int) -> List[Str] {
  [entry.name for entry in [{number: 1, name: "dead"}, {number: 4, name: "onlink"}, {number: 16, name: "linkdown"}] if flags.bit_and(entry.number) != 0]
}

## The entry of one route, as `ip route` prints it.
export pure route_entry(view: View, route: LinuxNetworkRoute, names: Map[Int, Str], known: Known) -> Str {
  # The preference comes last, and nothing follows it.
  var ending = ""
  if let preference = data_of(route.attributes, 20) {
    ending = f"pref {match preference.byte_at(0) ?? 0 { 0 => "medium"; 1 => "high"; 3 => "low"; else => "invalid" }}"
  }
  let words = collect {
    yield name_of(ROUTE_TYPES, route.route_type) when route.route_type != 1
    yield prefix_text(view, route.family, route.destination, route.destination_prefix_length, "default")
    yield f"from {prefix_text(view, route.family, route.source, route.source_prefix_length, "any")}" when route.source_prefix_length > 0
    yield f"tos 0x{hexadecimal(route.tos)}" when route.tos != 0
    if let gateway = route.gateway { yield f"via {address_text(view, route.family, gateway)}" when ! known.gateway }
    if let index = route.output_ifindex { yield f"dev {device_name(view, names.get(index) ?? f"if{index}")}" when ! known.device }
    yield f"table {name_of(TABLES, route.table)}" when route.table != net_state.TABLE_MAIN and ! known.table
    yield f"proto {name_of(PROTOCOLS, route.protocol)}" when route.protocol != 3 and ! known.protocol
    yield f"scope {name_of(NONE_SCOPES, route.scope)}" when route.scope != 0 and ! known.scope
    if let source = route.preferred_source { yield f"src {address_text(view, route.family, source)}" }
    if let metric = route.priority { yield f"metric {metric}" }
    yield @hop_flags(route.flags)
    if let cached = data_of(route.attributes, 12) {
      # The third number of a cache entry is what is left of its time, in hundredths.
      let left = bytes.unpack_le(cached, 4, 8) ?? 0
      yield f"expires {left / 100}sec" when left != 0
    }
    yield @metric_words(route.attributes)
    for hop in route.nexthops {
      let gateway = if let address = hop.gateway { f"via {address_text(view, route.family, address)} " } else { "" }
      yield f"{if view.oneline { "\\" } else { "\n" }}\tnexthop {gateway}dev {device_name(view, names.get(hop.ifindex) ?? f"if{hop.ifindex}")} weight {hop.hops + 1}"
      yield @hop_flags(hop.flags)
    }
  }
  f"{[f"{word} " for word in words].join("")}{ending}"
}

pure hexadecimal(value: Int) -> Str { bytes.from_ints([value])?.hex() }

## One neighbour-table entry.
export type Neighbour = {family: Str, address: Str, ifindex: Int, hardware: Bytes, state: Int, flags: Int}

## The entry of one neighbour, as `ip neigh` prints it.
export pure neighbour_entry(view: View, item: Neighbour, names: Map[Int, Str], known: Known) -> Str {
  let words = collect {
    yield address_text(view, item.family, item.address)
    yield f"dev {device_name(view, names.get(item.ifindex) ?? f"if{item.ifindex}")}" when ! known.device
    yield f"lladdr {painted(view, "33", hardware(item.hardware))}" when ! item.hardware.is_empty()
    yield "router" when item.flags.bit_and(128) != 0
    yield "proxy" when item.flags.bit_and(8) != 0
    for entry in NEIGHBOUR_STATES { yield entry.name when item.state.bit_and(entry.number) != 0 }
  }
  [f"{word} " for word in words].join("")
}

## The entry of one policy rule, as `ip rule` prints it.
export pure rule_entry(view: View, rule: LinuxNetworkRule) -> Str {
  let words = collect {
    yield f"from {prefix_text(view, rule.family, rule.source, rule.source_prefix_length, "all")}"
    yield f"to {prefix_text(view, rule.family, rule.destination, rule.destination_prefix_length, "all")}" when rule.destination_prefix_length > 0
    if let mark = rule.fwmark { yield f"fwmark {mark}" when mark != 0 }
    if let name = rule.input_name { yield f"iif {name}" }
    if let name = rule.output_name { yield f"oif {name}" }
    yield if rule.action == 1 { f"lookup {name_of(TABLES, rule.table)}" } else { name_of(ROUTE_TYPES, rule.action) }
  }
  f"{rule.priority ?? 0}:\t{words.join(" ")}"
}

## The route that the kernel would take, as `ip route get` prints it.
export pure found_route(view: View, route: LinuxNetworkRoute, names: Map[Int, Str], uid: Int) -> Str {
  let known: Known = Known(device: false, protocol: route.family == "inet", table: true, scope: true, gateway: false)
  let shown = route_entry(view, {...route, scope: 0, flags: 0, attributes: [entry for entry in route.attributes if entry.kind in [8, 20]]}, names, known)
  return shown when route.family == "inet6"
  let cached = if route.route_type == 2 { "<local> " } else { "" }
  f"{shown}uid {uid} {if view.oneline { "\\" } else { "\n" }}    cache {cached}"
}
