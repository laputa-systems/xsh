##! DNS messages (RFC 1035 and the record types that followed): one encoder for
##! questions and one checking decoder for answers. Nothing here touches a
##! socket. Names are absolute text that ends in a dot, with the characters
##! that mean something in a zone file escaped as other DNS programs do.
use lib.nettools

## Why a datagram could not be read as a DNS message.
export error MessageError = Malformed(detail: Str) : Generic | BadName(name: Str) : Generic

## One resource record. `data` is its presentation text, `parts` the fields of
## that text for the types that have more than one.
export type ResourceRecord = {name: Str, kind: Int, class: Int, ttl: Int, data: Str, parts: List[Str]}
## The question that a message repeats.
export type Question = {name: Str, kind: Int, class: Int}
## The EDNS (RFC 6891) pseudo-record: the sender's version, flags and the
## largest datagram it takes.
export type Edns = {version: Int, dnssec: Bool, payload: Int}
## One decoded message. `edns` is null when the message carried none.
export type Message = {
  id: Int,
  flags: Int,
  rcode: Int,
  questions: List[Question],
  answers: List[ResourceRecord],
  authority: List[ResourceRecord],
  additional: List[ResourceRecord],
  edns: Edns?,
  size: Int,
}
## What to ask, and how.
export type Query = {id: Int, name: Str, kind: Int, class: Int, recurse: Bool, edns: Edns?}

type NameAt = {name: Str, next: Int}
type Number = {name: Str, value: Int}

## The answer was too long for a datagram.
export const TRUNCATED = 512
## The server answers for the zone itself.
export const AUTHORITATIVE = 1024

## Type numbers that callers name.
export const TYPE_A = 1
## Name server.
export const TYPE_NS = 2
## Alias.
export const TYPE_CNAME = 5
## Start of a zone.
export const TYPE_SOA = 6
## Name of an address.
export const TYPE_PTR = 12
## Mail exchanger.
export const TYPE_MX = 15
## Text.
export const TYPE_TXT = 16
## IPv6 address.
export const TYPE_AAAA = 28
## Every type.
export const TYPE_ANY = 255

const TYPE_OPT = 41
const MAX_RECORDS = 4096

const TYPES: List[Number] = [
  {name: "A", value: 1},
  {name: "NS", value: 2},
  {name: "CNAME", value: 5},
  {name: "SOA", value: 6},
  {name: "PTR", value: 12},
  {name: "HINFO", value: 13},
  {name: "MX", value: 15},
  {name: "TXT", value: 16},
  {name: "RP", value: 17},
  {name: "AAAA", value: 28},
  {name: "LOC", value: 29},
  {name: "SRV", value: 33},
  {name: "NAPTR", value: 35},
  {name: "CERT", value: 37},
  {name: "DNAME", value: 39},
  {name: "OPT", value: 41},
  {name: "DS", value: 43},
  {name: "SSHFP", value: 44},
  {name: "RRSIG", value: 46},
  {name: "NSEC", value: 47},
  {name: "DNSKEY", value: 48},
  {name: "NSEC3", value: 50},
  {name: "NSEC3PARAM", value: 51},
  {name: "TLSA", value: 52},
  {name: "SMIMEA", value: 53},
  {name: "CDS", value: 59},
  {name: "CDNSKEY", value: 60},
  {name: "OPENPGPKEY", value: 61},
  {name: "SVCB", value: 64},
  {name: "HTTPS", value: 65},
  {name: "SPF", value: 99},
  {name: "IXFR", value: 251},
  {name: "AXFR", value: 252},
  {name: "ANY", value: 255},
  {name: "URI", value: 256},
  {name: "CAA", value: 257},
]

const CLASSES: List[Number] = [{name: "IN", value: 1}, {name: "CH", value: 3}, {name: "HS", value: 4}, {name: "ANY", value: 255}]

const RCODES = ["NOERROR", "FORMERR", "SERVFAIL", "NXDOMAIN", "NOTIMP", "REFUSED", "YXDOMAIN", "YXRRSET", "NXRRSET", "NOTAUTH", "NOTZONE"]
const OPCODES = ["QUERY", "IQUERY", "STATUS", "RESERVED3", "NOTIFY", "UPDATE"]
const SVCB_KEYS = ["mandatory", "alpn", "no-default-alpn", "port", "ipv4hint", "ech", "ipv6hint", "dohpath"]

pure number_named(table: List[Number], prefix: Str, text: Str) -> Int? {
  let wanted = text.upper()
  for item in table {
    return item.value when item.name == wanted
  }
  if wanted.starts_with(prefix) {
    let value = nettools.decimal(wanted.byte_slice(prefix.byte_len()))
    return value when value != null and value <= 65535
  }
  null
}

pure name_numbered(table: List[Number], prefix: Str, value: Int) -> Str {
  for item in table {
    return item.name when item.value == value
  }
  f"{prefix}{value}"
}

## The number of a record type given as a name or as TYPE257, in any case.
export pure type_number(text: Str) -> Int? {
  number_named(TYPES, "TYPE", text)
}

## The name of a record type, TYPE and its number when it has none here.
export pure type_name(value: Int) -> Str {
  name_numbered(TYPES, "TYPE", value)
}

## The number of a class given as a name or as CLASS3, in any case.
export pure class_number(text: Str) -> Int? {
  let wanted = text.upper()
  return 3 when wanted == "CHAOS"
  return 4 when wanted == "HESIOD"
  number_named(CLASSES, "CLASS", text)
}

## The name of a class.
export pure class_name(value: Int) -> Str {
  name_numbered(CLASSES, "CLASS", value)
}

## The name of a response code.
export pure rcode_name(value: Int) -> Str {
  if value < RCODES.len() { RCODES[value] } else if value == 16 { "BADVERS" } else { f"RESERVED{value}" }
}

## The name of the operation in a message's flags.
export pure opcode_name(flags: Int) -> Str {
  let value = flags / 2048 % 16
  if value < OPCODES.len() { OPCODES[value] } else { f"RESERVED{value}" }
}

## The name that holds the PTR record of an address, or null when the text is
## not an address.
export pure reverse_name(address: Str) -> Str? {
  if let raw = nettools.ipv4_parse(address) {
    let octets = [f"{raw.byte_at(3 - index) ?? 0}" for index in range(4)]
    return octets.join(".") + ".in-addr.arpa."
  }
  guard let raw = nettools.ipv6_parse(address) else { return null }
  let hex = raw.hex()
  let digits = [hex.byte_slice(31 - index, length: 1) for index in range(32)]
  digits.join(".") + ".ip6.arpa."
}

pure label_bytes(name: Str) -> Result[List[Bytes], Error] {
  var labels = []
  var label = []
  let raw = bytes.from_text(name)
  var at = 0
  while at < raw.len() {
    let byte = raw.byte_at(at) ?? 0
    at += 1
    if byte == 46 {
      return Err(MessageError.BadName(name)) when label.is_empty()
      labels = [@labels, bytes.from_ints(label)?]
      label = []
      continue
    }
    if byte == 92 {
      let digits = [(raw.byte_at(at + index) ?? 0) - 48 for index in range(3)]
      let numeric = [digit for digit in digits if digit >= 0 and digit <= 9].len() == 3
      if numeric {
        let value = digits[0] * 100 + digits[1] * 10 + digits[2]
        return Err(MessageError.BadName(name)) when value > 255
        label = [@label, value]
        at += 3
      } else {
        guard let plain = raw.byte_at(at) else { return Err(MessageError.BadName(name)) }
        label = [@label, plain]
        at += 1
      }
      continue
    }
    label = [@label, byte]
  }
  if !label.is_empty() { labels = [@labels, bytes.from_ints(label)?] }
  Ok(labels)
}

## The wire form of a name. Text beyond ASCII goes out as the bytes it has.
export pure encode_name(name: Str) -> Result[Bytes, Error] {
  return Ok(b"\x00") when name == "." or name == ""
  var parts = []
  var total = 1
  for label in label_bytes(name)? {
    return Err(MessageError.BadName(name)) when label.len() > 63
    total += label.len() + 1
    parts = [@parts, bytes.pack_be(label.len(), 1)?, label]
  }
  return Err(MessageError.BadName(name)) when total > 255
  Ok(bytes.concat([@parts, b"\x00"]))
}

## The bytes of one question.
export pure encode(query: Query) -> Result[Bytes, Error] {
  let flags = if query.recurse { 256 } else { 0 }
  var parts = [
    bytes.pack_be(query.id, 2)?,
    bytes.pack_be(flags, 2)?,
    bytes.pack_be(1, 2)?,
    bytes.pack_be(0, 4)?,
    bytes.pack_be(if query.edns == null { 0 } else { 1 }, 2)?,
    encode_name(query.name)?,
    bytes.pack_be(query.kind, 2)?,
    bytes.pack_be(query.class, 2)?,
  ]
  if let edns = query.edns {
    parts = [
      @parts,
      b"\x00",
      bytes.pack_be(TYPE_OPT, 2)?,
      bytes.pack_be(edns.payload, 2)?,
      bytes.pack_be(edns.version * 65536 + (if edns.dnssec { 32768 } else { 0 }), 4)?,
      bytes.pack_be(0, 2)?,
    ]
  }
  Ok(bytes.concat(parts))
}

pure number(raw: Bytes, width: Int, at: Int) -> Result[Int, Error] {
  guard let value = bytes.read_be(raw, width, at) else {
    return Err(MessageError.Malformed("message ends early"))
  }
  Ok(value)
}

pure escaped(raw: Bytes, special: Str) -> Str {
  var out = ""
  for index in range(raw.len()) {
    let byte = raw.byte_at(index) ?? 0
    if byte < 32 or byte > 126 {
      out += f"\\{byte:03}"
      continue
    }
    let letter = raw.slice(index, length: 1).decode_lossy()
    if letter in special { out += "\\" }
    out += letter
  }
  out
}

pure name_at(raw: Bytes, start: Int) -> Result[NameAt, Error] {
  var at = start
  var next = -1
  var limit = start
  var out = ""
  var length = 0
  loop {
    let size = number(raw, 1, at)?
    if size == 0 {
      if next < 0 { next = at + 1 }
      break
    }
    if size >= 192 {
      let target = number(raw, 2, at)? - 49152
      if next < 0 { next = at + 2 }
      # A pointer goes back, so a message can't send the reader in circles.
      return Err(MessageError.Malformed("bad compression pointer")) when target >= limit
      limit = target
      at = target
      continue
    }
    return Err(MessageError.Malformed("bad label")) when size > 63 or at + 1 + size > raw.len()
    length += size + 1
    return Err(MessageError.Malformed("name too long")) when length > 254
    out += escaped(raw.slice(at + 1, length: size), ".;\\\"()@$ ") + "."
    at += size + 1
  }
  Ok({name: if out == "" { "." } else { out }, next})
}

pure character_strings(raw: Bytes) -> Result[List[Str], Error] {
  var out = []
  var at = 0
  while at < raw.len() {
    let size = number(raw, 1, at)?
    return Err(MessageError.Malformed("bad text")) when at + 1 + size > raw.len()
    out = [@out, "\"" + escaped(raw.slice(at + 1, length: size), "\"\\") + "\""]
    at += size + 1
  }
  Ok(out)
}

# Long hexadecimal and base64 values are cut into words of 56 characters.
pure wrapped(text: Str) -> Str {
  var words = []
  var at = 0
  while at < text.byte_len() {
    words = [@words, text.byte_slice(at, length: 56)]
    at += 56
  }
  words.join(" ")
}

pure address6(raw: Bytes) -> Str {
  let groups = [raw.slice(index * 2, length: 2).hex() for index in range(8)]
  nettools.compress_ipv6(groups.join(":"))
}

# Signature times are seconds since 1970 written as YYYYMMDDHHMMSS.
pure signature_time(seconds: Int) -> Str {
  let days = seconds / 86400
  let rest = seconds % 86400
  let shifted = days + 719468
  let era = shifted / 146097
  let day_of_era = shifted % 146097
  let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365
  let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100)
  let month_index = (5 * day_of_year + 2) / 153
  let day = day_of_year - (153 * month_index + 2) / 5 + 1
  let month = if month_index < 10 { month_index + 3 } else { month_index - 9 }
  let year = year_of_era + era * 400 + (if month <= 2 { 1 } else { 0 })
  f"{year:04}{month:02}{day:02}{rest / 3600:02}{rest / 60 % 60:02}{rest % 60:02}"
}

pure type_bitmap(raw: Bytes) -> Result[Str, Error] {
  var names = []
  var at = 0
  while at < raw.len() {
    let window = number(raw, 1, at)?
    let size = number(raw, 1, at + 1)?
    for offset in range(size) {
      let byte = number(raw, 1, at + 2 + offset)?
      for bit in range(8) {
        if byte.bit_and([128, 64, 32, 16, 8, 4, 2, 1][bit]) != 0 {
          names = [@names, type_name(window * 256 + offset * 8 + bit)]
        }
      }
    }
    at += 2 + size
  }
  Ok(names.join(" "))
}

pure service_parameters(raw: Bytes) -> Result[List[Str], Error] {
  var out = []
  var at = 0
  while at < raw.len() {
    let key = number(raw, 2, at)?
    let size = number(raw, 2, at + 2)?
    let value = raw.slice(at + 4, length: size)
    return Err(MessageError.Malformed("bad service parameter")) when value.len() != size
    at += 4 + size
    let name = if key < SVCB_KEYS.len() { SVCB_KEYS[key] } else { f"key{key}" }
    let text = match key {
      0 => [service_key(number(value, 2, index * 2)?) for index in range(size / 2)].join(",")
      1 => service_protocols(value)?
      3 => f"{number(value, 2, 0)?}"
      4 => [nettools.ipv4_text(value, index * 4) for index in range(size / 4)].join(",")
      5 => value.base64()
      6 => [address6(value.slice(index * 16, length: 16)) for index in range(size / 16)].join(",")
      else => "\"" + escaped(value, "\"\\") + "\""
    }
    out = [@out, if size == 0 { name } else if key == 1 { f"{name}=\"{text}\"" } else { f"{name}={text}" }]
  }
  Ok(out)
}

pure service_key(key: Int) -> Str {
  if key < SVCB_KEYS.len() { SVCB_KEYS[key] } else { f"key{key}" }
}

pure service_protocols(raw: Bytes) -> Result[Str, Error] {
  var out = []
  var at = 0
  while at < raw.len() {
    let size = number(raw, 1, at)?
    out = [@out, escaped(raw.slice(at + 1, length: size), "\"\\,")]
    at += size + 1
  }
  Ok(out.join(","))
}

pure data_parts(raw: Bytes, kind: Int, at: Int, size: Int) -> Result[List[Str], Error] {
  let end = at + size
  let data = raw.slice(at, length: size)
  Ok(match kind {
    1 if size == 4 => [nettools.ipv4_text(data, 0)]
    28 if size == 16 => [address6(data)]
    2 | 5 | 12 | 39 => [name_at(raw, at)?.name]
    6 => {
      let origin = name_at(raw, at)?
      let mail = name_at(raw, origin.next)?
      return Err(MessageError.Malformed("bad SOA record")) when mail.next + 20 > end
      [origin.name, mail.name, @[f"{number(raw, 4, mail.next + index * 4)?}" for index in range(5)]]
    }
    13 | 16 | 99 => character_strings(data)?
    15 => [f"{number(raw, 2, at)?}", name_at(raw, at + 2)?.name]
    17 => {
      let mail = name_at(raw, at)?
      [mail.name, name_at(raw, mail.next)?.name]
    }
    33 => [@[f"{number(raw, 2, at + index * 2)?}" for index in range(3)], name_at(raw, at + 6)?.name]
    35 => {
      var next = at + 4
      var fields = [f"{number(raw, 2, at)?}", f"{number(raw, 2, at + 2)?}"]
      for _ in range(3) {
        let length = number(raw, 1, next)?
        fields = [@fields, @character_strings(raw.slice(next, length: length + 1))?]
        next += length + 1
      }
      [@fields, name_at(raw, next)?.name]
    }
    43 | 59 => [f"{number(raw, 2, at)?}", f"{number(raw, 1, at + 2)?}", f"{number(raw, 1, at + 3)?}", wrapped(data.slice(4).hex().upper())]
    44 => [f"{number(raw, 1, at)?}", f"{number(raw, 1, at + 1)?}", wrapped(data.slice(2).hex().upper())]
    46 => {
      let signer = name_at(raw, at + 18)?
      [
        type_name(number(raw, 2, at)?),
        f"{number(raw, 1, at + 2)?}",
        f"{number(raw, 1, at + 3)?}",
        f"{number(raw, 4, at + 4)?}",
        signature_time(number(raw, 4, at + 8)?),
        signature_time(number(raw, 4, at + 12)?),
        f"{number(raw, 2, at + 16)?}",
        signer.name,
        wrapped(raw.slice(signer.next, length: end - signer.next).base64()),
      ]
    }
    47 => {
      let after = name_at(raw, at)?
      [after.name, type_bitmap(raw.slice(after.next, length: end - after.next))?]
    }
    48 | 60 => [f"{number(raw, 2, at)?}", f"{number(raw, 1, at + 2)?}", f"{number(raw, 1, at + 3)?}", wrapped(data.slice(4).base64())]
    51 => {
      let salt = data.slice(5).hex().upper()
      [f"{number(raw, 1, at)?}", f"{number(raw, 1, at + 1)?}", f"{number(raw, 2, at + 2)?}", if salt == "" { "-" } else { salt }]
    }
    52 | 53 => [@[f"{number(raw, 1, at + index)?}" for index in range(3)], wrapped(data.slice(3).hex().upper())]
    64 | 65 => {
      let target = name_at(raw, at + 2)?
      [f"{number(raw, 2, at)?}", target.name, @service_parameters(raw.slice(target.next, length: end - target.next))?]
    }
    257 => {
      let length = number(raw, 1, at + 1)?
      [f"{number(raw, 1, at)?}", escaped(data.slice(2, length:), "\"\\ "), "\"" + escaped(data.slice(2 + length), "\"\\") + "\""]
    }
    else => if size == 0 { ["\\#", "0"] } else { ["\\#", f"{size}", wrapped(data.hex().upper())] }
  })
}

## Reads one message whole, or says why it is not one.
export pure decode(raw: Bytes) -> Result[Message, Error] {
  let id = number(raw, 2, 0)?
  let flags = number(raw, 2, 2)?
  let counts = [number(raw, 2, 4 + index * 2)? for index in range(4)]
  let total = counts[0] + counts[1] + counts[2] + counts[3]
  return Err(MessageError.Malformed("too many records")) when total > MAX_RECORDS
  var at = 12
  let questions = collect {
    for _ in range(counts[0]) {
      let name = name_at(raw, at)?
      yield {name: name.name, kind: number(raw, 2, name.next)?, class: number(raw, 2, name.next + 2)?}
      at = name.next + 4
    }
  }
  var sections = [[], [], []]
  var edns = null
  var rcode = flags % 16
  for section in range(3) {
    var records = []
    for _ in range(counts[section + 1]) {
      let name = name_at(raw, at)?
      let kind = number(raw, 2, name.next)?
      let class = number(raw, 2, name.next + 2)?
      let ttl = number(raw, 4, name.next + 4)?
      let size = number(raw, 2, name.next + 8)?
      let start = name.next + 10
      return Err(MessageError.Malformed("record ends early")) when start + size > raw.len()
      at = start + size
      if kind == TYPE_OPT {
        rcode = rcode + ttl / 16777216 * 16
        edns = {version: ttl / 65536 % 256, dnssec: ttl.bit_and(32768) != 0, payload: class}
        continue
      }
      let parts = data_parts(raw, kind, start, size)?
      records = records + [{name: name.name, kind, class, ttl, data: parts.join(" "), parts}]
    }
    sections[section] = records
  }
  Ok({
    id,
    flags,
    rcode,
    questions,
    answers: sections[0],
    authority: sections[1],
    additional: sections[2],
    edns,
    size: raw.len(),
  })
}
