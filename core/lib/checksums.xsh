##! Shared GNU checksum formatting and verification for the checksum applets.
use gnu
use system
use unix

type Options = {
  binary: Bool, text: Bool, check: Bool, tag: Bool, untagged: Bool,
  zero: Bool, quiet: Bool, status: Bool, warn: Bool, strict: Bool,
  ignore_missing: Bool, algorithm: Str, length: Str, base64: Bool, raw: Bool,
  debug: Bool, help: Bool, version: Bool, files: List[Str],
}
type Numeric = {checksum: Int, size: Int}
type Check = {digest: Str, base64: Bool, path: Bytes, alternate_path: Bytes?, algorithm: Str, length: Int}
type Separator = {close: Int, digest: Int}

# Repeated mode switches obey argument order, including bundled short flags.
pure binary_mode(argv: List[Str]) -> Bool {
  var binary = false
  for arg in argv {
    break when arg == "--"
    if arg == "--binary" { binary = true } else if arg == "--text" { binary = false } else if arg.starts_with("-") and !arg.starts_with("--") {
      for index in range(1, arg.byte_len()) {
        let flag = arg.byte_slice(index, length: 1)
        if flag == "b" { binary = true }
        if flag == "t" { binary = false }
      }
    }
  }
  binary
}

pure tagged_mode(argv: List[Str], cksum: Bool) -> Bool {
  var tag = cksum
  for arg in argv {
    break when arg == "--"
    if arg == "--tag" { tag = true }
    if arg == "--untagged" { tag = false }
  }
  tag
}

pure warning_mode(argv: List[Str]) -> Bool {
  var enabled = false
  for arg in argv {
    break when arg == "--"
    if arg == "--status" { enabled = false } else if arg == "--warn" { enabled = true } else if arg.starts_with("-") and !arg.starts_with("--") {
      for index in range(1, arg.byte_len()) {
        if arg.byte_slice(index, length: 1) == "w" { enabled = true }
      }
    }
  }
  enabled
}

pure feature_aliases(feature: Str) -> List[Str] {
  match feature {
    "avx512" => ["AVX512F", "AVX512BW"]
    "avx2" => ["AVX2"]
    "avx" => ["AVX"]
    "vpclmulqdq" => ["VPCLMULQDQ"]
    "pclmul" => ["PCLMULQDQ"]
    "vmull" => ["PMULL"]
    else => []
  }
}

pure trim_leading_space(value: Str) -> Str {
  var offset = 0
  while offset < value.byte_len() and value.byte_slice(offset, length: 1) in [" ", "\t", "\n", "\r", "\u{b}", "\u{c}"] { offset += 1 }
  value.byte_slice(offset)
}

pure feature_disabled(feature: Str, tunables: Str) -> Bool {
  var disabled = ""
  for setting in tunables.split(":") {
    let fields = setting.split("=", maxsplit: 1)
    if fields.len() == 2 and trim_leading_space(fields[0]) == "glibc.cpu.hwcaps" { disabled = fields[1] }
  }
  let aliases = feature_aliases(feature)
  for token in disabled.split(",") {
    let name = trim_leading_space(token)
    return true when name.starts_with("-") and name.byte_slice(1) in aliases
  }
  false
}

# Vector CRC multiplication needs VPCLMULQDQ; the scalar candidate also
# needs AVX. CPU aggregates alone do not establish those instructions.
proc cpu_feature_debug() [env, process, error] {
  let machine = system.uname()?.machine
  let features = unix.cpu_features()
  let tunables = env.get("GLIBC_TUNABLES") ?? ""
  let names = if machine.starts_with("x86") or (machine.starts_with("i") and machine.ends_with("86")) { ["avx512", "avx2", "pclmul"] } else if machine == "aarch64" { ["vmull"] } else { [] }
  for name in names {
    let required = if name == "avx512" or name == "avx2" { [name, "vpclmulqdq"] } else if name == "pclmul" { [name, "avx"] } else { [name] }
    var enabled = true
    for feature in required {
      if feature not in features or feature_disabled(feature, tunables) { enabled = false }
    }
    let message = if enabled { f"using {name} hardware support" } else { f"{name} support not detected" }
    gnu.error(message)
    break when enabled
  }
}

# The default length is zero, so validation must distinguish an omitted length
# from an explicit zero for SHA2 and SHA3.
pure has_length_option(argv: List[Str]) -> Bool {
  for arg in argv {
    break when arg == "--"
    if arg == "--length" or arg.starts_with("--length=") or arg == "-l" or arg.starts_with("-l=") or arg.starts_with("-l") { return true }
  }
  false
}

pure decimal_text(value: Str) -> Bool {
  ! value.is_empty() and value.translate("0123456789", "") == ""
}

pure padded(value: Int, width: Int, fill: Str) -> Str {
  var result = f"{value}"
  while result.byte_len() < width { result = fill + result }
  result
}

pure label(algorithm: Str, length: Int) -> Str {
  return f"BLAKE2b-{length}" when algorithm == "blake2b" and length != 512
  return "BLAKE2b" when algorithm == "blake2b"
  return f"BLAKE3-{length}" when algorithm == "blake3"
  return f"SHA3-{length}" when algorithm == "sha3"
  return f"SHAKE128-{length}" when algorithm == "shake128"
  return f"SHAKE256-{length}" when algorithm == "shake256"
  algorithm.upper()
}

pure digest_length(algorithm: Str) -> Int {
  match algorithm {
    "md5" => 32
    "sha1" => 40
    "sha224" => 56
    "sha256" => 64
    "sha384" => 96
    "sha512" => 128
    "sm3" => 64
    else => 0
  }
}

pure digest_width(algorithm: Str, length: Int) -> Int {
  return (length / 8 + (if length % 8 == 0 { 0 } else { 1 })) * 2 when algorithm == "shake128" or algorithm == "shake256"
  return length / 4 when algorithm == "blake2b" or algorithm == "blake3" or algorithm == "sha3"
  digest_length(algorithm)
}

pure is_hex(value: Str) -> Bool {
  ! value.is_empty() and value.lower().translate("0123456789abcdef", "") == ""
}

pure valid_base64(value: Str, digest_bytes: Int) -> Bool {
  return false when digest_bytes < 1 or value.byte_len() != (digest_bytes + 2) / 3 * 4
  let padding = if value.ends_with("==") { 2 } else if value.ends_with("=") { 1 } else { 0 }
  let expected_padding = if digest_bytes % 3 == 1 { 2 } else if digest_bytes % 3 == 2 { 1 } else { 0 }
  return false when padding != expected_padding
  let body_length = value.byte_len() - padding
  let body = value.byte_slice(0, length: body_length)
  body.translate("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/", "") == ""
}

# Escape GNU checksum record separators without decoding Unix file-name bytes.
pure escaped(name: Bytes) -> Bytes {
  let pieces: List[Bytes] = collect {
    var start = 0
    for at in range(name.len()) {
      let byte = name.byte_at(at) ?? 0
      if byte in [10, 13, 92] {
        yield name[start..at]
        yield if byte == 10 { b"\\n" } else if byte == 13 { b"\\r" } else { b"\\\\" }
        start = at + 1
      }
    }
    yield name[start..]
  }
  bytes.concat(pieces)
}

pure needs_escape(name: Bytes) -> Bool {
  for byte in name { return true when byte in [10, 13, 92] }
  false
}

pure unescape(name: Str) -> Str? {
  var result = ""
  var at = 0
  while at < name.byte_len() {
    let tail = name.byte_slice(at)
    let slash = tail.find("\\")
    guard let distance = slash else {
      return result + tail
    }
    result += tail.byte_slice(0, length: distance)
    at += distance + 1
    return null when at >= name.byte_len()
    let escaped_tail = name.byte_slice(at)
    if escaped_tail.starts_with("n") { result += "\n" } else if escaped_tail.starts_with("r") { result += "\r" } else if escaped_tail.starts_with("\\") { result += "\\" } else { return null }
    at += 1
  }
  result
}

# The same finite escape grammar is used when a name is not valid UTF-8.
pure unescape_bytes(name: Bytes) -> Bytes? {
  var start = 0
  var at = 0
  let pieces: List[Bytes] = collect {
    while at < name.len() {
      if name.byte_at(at) == 92 {
        yield name[start..at]
        at += 1
        if name.byte_at(at) == 110 {
          yield b"\n"
        } else if name.byte_at(at) == 114 {
          yield b"\r"
        } else if name.byte_at(at) == 92 {
          yield b"\\"
        } else {
          return null
        }
        start = at + 1
      }
      at += 1
    }
    yield name[start..]
  }
  bytes.concat(pieces)
}

pure last_separator(line: Str) -> Separator? {
  var offset = 0
  var found: Separator? = null
  while offset < line.byte_len() {
    let next = line.byte_slice(offset).find(")")
    break when next == null
    let close = offset + next
    var after = close + 1
    while after < line.byte_len() and line.byte_slice(after, length: 1) == " " { after += 1 }
    if after < line.byte_len() and line.byte_slice(after, length: 1) == "=" {
      after += 1
      if after < line.byte_len() and line.byte_slice(after, length: 1) == " " {
        while after < line.byte_len() and line.byte_slice(after, length: 1) == " " { after += 1 }
        found = {close: close, digest: after}
      }
    }
    offset = close + 1
  }
  found
}

pure byte_index(data: Bytes, byte: Int, start: Int) -> Int? {
  var at = start
  while at < data.len() {
    return at when data.byte_at(at) == byte
    at += 1
  }
  null
}

pure last_byte_separator(line: Bytes) -> Separator? {
  var offset = 0
  var found: Separator? = null
  while offset < line.len() {
    let next = byte_index(line, 41, offset)
    guard let close = next else {
      break
    }
    var after = close + 1
    while after < line.len() and line.byte_at(after) == 32 { after += 1 }
    if after < line.len() and line.byte_at(after) == 61 {
      after += 1
      if after < line.len() and line.byte_at(after) == 32 {
        while after < line.len() and line.byte_at(after) == 32 { after += 1 }
        found = {close: close, digest: after}
      }
    }
    offset = close + 1
  }
  found
}

pure byte_lines(data: Bytes) -> List[Bytes] {
  let result = collect {
    var start = 0
    for at in range(data.len()) {
      if data.byte_at(at) == 10 { yield data[start..at]; start = at + 1 }
    }
    yield data[start..] when start < data.len()
  }
  result
}

# The first valid checksum record selects GNU's alternate format for the list;
# in that mode indentation before the digest is allowed and a leading star
# is part of a filename, not a binary marker.
pure bsd_alternate_format(line: Bytes) -> Bool {
  if line.is_empty() or line.byte_at(0) == 92 or last_byte_separator(line) != null { return false }
  let separator = byte_index(line, 32, 0) ?? -1
  separator > 0 and separator + 1 < line.len() and line.byte_at(separator + 1) != 32 and line.byte_at(separator + 1) != 42
}

pure decoded_digest_bytes(value: Str) -> Int {
  return value.byte_len() / 2 when is_hex(value)
  value.byte_len() / 4 * 3 - (if value.ends_with("==") { 2 } else if value.ends_with("=") { 1 } else { 0 })
}

pure malformed_label(line: Bytes, previous: Str) -> Str {
  let value = if line.byte_at(0) == 92 { line[1..] } else { line }
  let open = byte_index(value, 40, 0) ?? -1
  if open > 0 {
    var end = open
    while end > 0 and value.byte_at(end - 1) == 32 { end -= 1 }
    if end > 0 {
      if let Ok(tag) = value[..end].utf8() {
        return "SHA3" when tag.starts_with("SHA3-")
        return tag
      }
    }
  }
  previous
}

# The digest width determines the separator location: spaces and leading stars
# in a filename are data, and tagged lines may carry their own algorithm.
pure parse_line(original: Str, algorithm: Str, length: Int, infer: Bool, alternate_format: Bool) -> Check? {
  var line = original
  if alternate_format {
    var start = 0
    while start < line.byte_len() and line.byte_slice(start, length: 1) in [" ", "\t"] { start += 1 }
    line = line.byte_slice(start)
  }
  if line.ends_with("\r") { line = line.byte_slice(0, length: line.byte_len() - 1) }
  let escape = line.starts_with("\\")
  if escape { line = line.byte_slice(1) }
  var selected = algorithm
  var bits = length
  var expected = ""
  var name = ""
  var alternate_path = null
  let open = line.find("(") ?? -1
  let tag_end = if open > 0 and line.byte_slice(open - 1, length: 1) == " " { open - 1 } else { open }
  let split = last_separator(line)
  let separator = split ?? {close: -1, digest: -1}
  if tag_end > 0 and split != null and separator.close > tag_end {
    let tag = line.byte_slice(0, length: tag_end)
    if infer {
      selected = tag.lower()
      if selected == "blake2b" {
        bits = 512
      } else if selected == "blake3" {
        bits = 256
      } else if selected.starts_with("blake2b-") {
        bits = selected.byte_slice(8).parse_int() ?? 0
        selected = "blake2b"
      } else if selected.starts_with("blake3-") {
        bits = selected.byte_slice(7).parse_int() ?? 0
        selected = "blake3"
      } else if selected.starts_with("sha2-") {
        bits = selected.byte_slice(5).parse_int() ?? 0
        selected = f"sha{bits}"
      } else if selected.starts_with("sha3-") {
        bits = selected.byte_slice(5).parse_int() ?? 0
        selected = "sha3"
      } else if selected.starts_with("shake128-") {
        bits = selected.byte_slice(9).parse_int() ?? 0
        selected = "shake128"
      } else if selected.starts_with("shake256-") {
        bits = selected.byte_slice(9).parse_int() ?? 0
        selected = "shake256"
      } else if selected == "shake128" {
        bits = 256
      } else if selected == "shake256" {
        bits = 512
      }
      if algorithm == "sha2" and selected != "sha224" and selected != "sha256" and selected != "sha384" and selected != "sha512" { return null }
      return null when algorithm == "sha3" and selected != "sha3"
    } else if selected == "blake2b" and tag == "BLAKE2b" {
      bits = 512
    } else if selected == "blake2b" and tag.starts_with("BLAKE2b-") {
      bits = tag.byte_slice(8).parse_int() ?? 0
    } else if selected == "blake3" and tag == "BLAKE3" {
      bits = 256
    } else if selected == "blake3" and tag.starts_with("BLAKE3-") {
      bits = tag.byte_slice(7).parse_int() ?? 0
    } else if selected == "shake128" and tag.starts_with("SHAKE128-") {
      bits = tag.byte_slice(9).parse_int() ?? 0
    } else if selected == "shake128" and tag == "SHAKE128" {
      bits = 256
    } else if selected == "shake256" and tag.starts_with("SHAKE256-") {
      bits = tag.byte_slice(9).parse_int() ?? 0
    } else if selected == "shake256" and tag == "SHAKE256" {
      bits = 512
    } else if selected == "sha3" and tag.starts_with("SHA3-") {
      bits = tag.byte_slice(5).parse_int() ?? 0
    }
    if selected == "sha3" and bits != 224 and bits != 256 and bits != 384 and bits != 512 { return null }
    return null when selected == "blake2b" and (bits < 8 or bits > 512 or bits % 8 != 0)
    return null when selected == "blake3" and (bits < 8 or bits % 8 != 0)
    let sha2_variant = selected == "sha224" or selected == "sha256" or selected == "sha384" or selected == "sha512"
    let shake_default_tag = (selected == "shake128" and bits == 256 and tag == "SHAKE128") or (selected == "shake256" and bits == 512 and tag == "SHAKE256")
    let blake2b_512_alias = selected == "blake2b" and bits == 512 and tag == "BLAKE2b-512"
    let blake3_default_tag = selected == "blake3" and bits == 256 and tag == "BLAKE3"
    if tag != label(selected, bits) and !(sha2_variant and tag == f"SHA2-{selected.byte_slice(3)}") and !shake_default_tag and !blake2b_512_alias and !blake3_default_tag { return null }
    name = line.byte_slice(open + 1, length: separator.close - open - 1)
    expected = line.byte_slice(separator.digest)
  } else {
    let space_index = line.find(" ") ?? -1
    return null when space_index <= 0
    expected = line.byte_slice(0, length: space_index)
    let remainder = line.byte_slice(space_index + 1)
    if alternate_format {
      name = remainder
    } else if remainder.starts_with(" ") {
      if !remainder.starts_with(" *") { alternate_path = remainder }
      name = remainder.byte_slice(1)
    } else if remainder.starts_with("*") {
      name = remainder.byte_slice(1)
    } else {
      name = remainder
    }
    if infer and algorithm == "sha2" {
      selected = if is_hex(expected) {
        match expected.byte_len() { 56 => "sha224", 64 => "sha256", 96 => "sha384", 128 => "sha512", else => "" }
      } else {
        match expected.byte_len() { 40 => "sha224", 44 => "sha256", 64 => "sha384", 88 => "sha512", else => "" }
      }
    }
    if infer and algorithm == "sha3" {
      let digest_bytes = decoded_digest_bytes(expected)
      if digest_bytes != 28 and digest_bytes != 32 and digest_bytes != 48 and digest_bytes != 64 { return null }
      bits = digest_bytes * 8
    }
    if selected == "blake2b" or selected == "blake3" or selected == "shake128" or selected == "shake256" {
      let digest_bytes = decoded_digest_bytes(expected)
      bits = digest_bytes * 8
      return null when selected == "blake2b" and (bits < 8 or bits > 512)
    }
  }
  let width = digest_width(selected, bits)
  let encoded = if width >= 2 and expected.byte_len() == width and is_hex(expected) { false } else if width >= 2 and valid_base64(expected, width / 2) { true } else { return null }
  return null when name == ""
  if escape {
    if let decoded = unescape(name) { name = decoded } else { return null }
  }
  let alternate: Bytes? = if let value = alternate_path { bytes.from_text(value) } else { null }
  {digest: expected, base64: encoded, path: bytes.from_text(name), alternate_path: alternate, algorithm: selected, length: bits}
}

pure parse_byte_line(original: Bytes, algorithm: Str, length: Int, infer: Bool, alternate_format: Bool) -> Check? {
  var line = original
  if alternate_format {
    var start = 0
    while start < line.len() and (line.byte_at(start) ?? -1) in [9, 32] { start += 1 }
    line = line[start..]
  }
  if ! line.is_empty() and line.byte_at(line.len() - 1) == 13 { line = line[..line.len() - 1] }
  let escape = line.byte_at(0) == 92
  let content = if escape { line[1..] } else { line }
  let open = byte_index(content, 40, 0) ?? -1
  let close = last_byte_separator(content)
  if open > 0 and close != null {
    let separator = close ?? {close: -1, digest: -1}
    return null when separator.close <= open
    let placeholder = b"__XSH_RAW_CHECK_PATH__"
    var normalized = bytes.concat([content[..open + 1], placeholder, content[separator.close..]])
    if escape { normalized = bytes.concat([b"\\", normalized]) }
    let parsed = if let Ok(value) = normalized.utf8() {
      parse_line(value, algorithm, length, infer, alternate_format)
    } else {
      null
    }
    guard let item = parsed else {
      return null
    }
    let raw = content[open + 1..separator.close]
    let name = if escape { unescape_bytes(raw) } else { raw }
    guard let decoded = name else { return null }
    return {...item, path: decoded, alternate_path: null}
  }

  let separator = byte_index(content, 32, 0) ?? -1
  return null when separator <= 0
  var name_start = separator + 1
  let marker = content.byte_at(name_start)
  if !alternate_format and (marker == 32 or marker == 42) { name_start += 1 }
  let normalized = bytes.concat([content[..name_start], b"__XSH_RAW_CHECK_PATH__"])
  let text = normalized.utf8()
  let parsed = if let Ok(value) = text {
    parse_line(value, algorithm, length, infer, alternate_format)
  } else {
    null
  }
  guard let item = parsed else {
    return null
  }
  let raw = content[name_start..]
  let name = if escape { unescape_bytes(raw) } else { raw }
  guard let decoded = name else { return null }
  var alternate: Bytes? = if !alternate_format and marker == 32 and content.byte_at(name_start) != 42 { content[separator + 1..] } else if !alternate_format and marker == 42 { content[separator + 2..] } else { null }
  if escape {
    if let value = alternate { alternate = unescape_bytes(value) }
  }
  {...item, path: decoded, alternate_path: alternate}
}

proc digest_path(name: Bytes, algorithm: Str, length: Int) [fs, io, error] -> Result[Digest] {
  if name == b"-" { hash.digest_stdin(algorithm, length:) } else { hash.digest_file(name as Path, algorithm, length:) }
}

proc name_error_bytes(name: Bytes, failure: Error) [process, env] -> Unit {
  gnu.error(f"{gnu.quote_bytes(name, always: false)}: {gnu.strerror(failure)}")
}

proc numeric(name: Bytes, algorithm: Str) [fs, io, error] -> Result[Numeric] {
  if name == b"-" { hash.checksum_stdin(algorithm) } else { hash.checksum(name as Path, algorithm) }
}

pure raw_digest(hex: Str) -> Result[Bytes] {
  let digits = "0123456789abcdef"
  var at = 0
  let values = collect {
    while at < hex.byte_len() {
      yield (digits.find(hex.byte_slice(at, length: 1)) ?? 0) * 16 + (digits.find(hex.byte_slice(at + 1, length: 1)) ?? 0)
      at += 2
    }
  }
  bytes.from_ints(values)
}

proc verify_list(source: Bytes, opts: Options, algorithm: Str, length: Int, infer: Bool) [fs, io, error, process, env] -> Bool {
  let content = if source == b"-" { io.stdin_bytes() } else { (source as Path).read_bytes() }
  let data = content ?? { |failure| name_error_bytes(source, failure); return false }
  let source_name = if let Ok(text) = source.utf8() { text } else { gnu.quote_bytes(source, always: false) }
  var malformed = 0
  var mismatched = 0
  var unreadable = 0
  var checked = 0
  var valid = 0
  var line_number = 0
  var previous_label = label(algorithm, length)
  var format_decided = false
  var alternate_format = false
  for line in byte_lines(data) {
    line_number += 1
    continue when line.is_empty() or (line.len() == 1 and line.byte_at(0) == 13)
    continue when line.byte_at(0) == 35
    if !format_decided {
      let valid_record = if let Ok(value) = line.utf8() {
        parse_line(value, algorithm, length, infer, false) != null
      } else {
        parse_byte_line(line, algorithm, length, infer, false) != null
      }
      if valid_record {
        alternate_format = bsd_alternate_format(line)
        format_decided = true
      }
    }
    let entry = if let Ok(value) = line.utf8() {
      parse_line(value, algorithm, length, infer, alternate_format)
    } else {
      parse_byte_line(line, algorithm, length, infer, alternate_format)
    }
    if entry == null {
      malformed += 1
      if opts.warn {
        gnu.error(f"{source_name}: {line_number}: improperly formatted {malformed_label(line, previous_label)} checksum line")
      }
      continue
    }
    let item = entry
    valid += 1
    previous_label = label(item.algorithm, item.length)
    var checked_path = item.path
    var result = digest_path(checked_path, item.algorithm, item.length)
    if let Err(failure) = result {
      if item.alternate_path != null and gnu.errno(failure) == 2 {
        let alternate = item.alternate_path ?? item.path
        match digest_path(alternate, item.algorithm, item.length) {
          Ok(value) => { checked_path = alternate; result = Ok(value) }
          Err(alternate_failure) => {
            if gnu.errno(alternate_failure) != 2 { checked_path = alternate; result = Err(alternate_failure) }
          }
        }
      }
    }
    let shown = gnu.quote_bytes(checked_path, always: false)
    match result {
      Ok(value) => {
        checked += 1
        let actual = if item.base64 { value.base64() } else { value.hex() }
        if actual == item.digest {
          if !opts.quiet and !opts.status { gnu.write_text(f"{shown}: OK\n") }
        } else {
          mismatched += 1
          if !opts.status { gnu.write_text(f"{shown}: FAILED\n") }
        }
      }
      Err(failure) => {
        continue when opts.ignore_missing and gnu.errno(failure) == 2
        unreadable += 1
        name_error_bytes(checked_path, failure)
        if !opts.status { gnu.write_text(f"{shown}: FAILED open or read\n") }
      }
    }
  }
  if valid == 0 {
    gnu.error(f"{if source == b"-" { "'standard input'" } else { source_name }}: no properly formatted checksum lines found")
    return false
  }
  if !opts.status or opts.warn {
    if malformed > 0 { gnu.error(f"WARNING: {malformed} {if malformed == 1 { "line is" } else { "lines are" }} improperly formatted") }
    if unreadable > 0 { gnu.error(f"WARNING: {unreadable} listed {if unreadable == 1 { "file could" } else { "files could" }} not be read") }
    if mismatched > 0 { gnu.error(f"WARNING: {mismatched} computed {if mismatched == 1 { "checksum did" } else { "checksums did" }} NOT match") }
  }
  if checked == 0 and unreadable == 0 { gnu.error(f"{if source == b"-" { "'standard input'" } else { source_name }}: no file was verified") }
  checked > 0 and unreadable == 0 and mismatched == 0 and (!opts.strict or malformed == 0)
}

## Parse conventional checksum options, hash files or stdin, and verify lists.
export proc execute(argv: List[Bytes], default_algorithm: Str, cksum = false) [fs, io, error, process, env] -> Unit {
  let prepared = gnu.prepare_arguments(argv)
  let text_args = prepared.text
  let parsed = cli.applet(text_args, {
    gnu: {status: 1},
    binary: {form: "-b --binary", default: false},
    text: {form: "-t --text", default: false},
    check: {form: "-c --check", default: false},
    tag: {form: "--tag", default: false},
    untagged: {form: "--untagged", default: false},
    zero: {form: "-z --zero", default: false},
    quiet: {form: "--quiet", default: false},
    status: {form: "--status", default: false},
    warn: {form: "-w --warn", default: false},
    strict: {form: "--strict", default: false},
    ignore_missing: {form: "--ignore-missing", default: false},
    algorithm: {form: "-a --algorithm ALGORITHM", default: ""},
    length: {form: "-l --length BITS", default: "0"},
    base64: {form: "--base64", default: false},
    raw: {form: "--raw", default: false},
    debug: {form: "--debug", default: false},
    help: {form: "--help", default: false, stop: true},
    version: {form: "--version", default: false, stop: true},
    files: {form: "...FILE"},
  })
  var opts: Options = parsed ?? { |failure|
    let prefix = f"{gnu.prog()}: "
    let diagnostic = if failure.message.starts_with(prefix) { failure.message.byte_slice(prefix.byte_len()) } else { failure.message }
    gnu.error(diagnostic)
    exit 1
  }
  opts = {...opts, warn: warning_mode(text_args)}
  if opts.help {
    let digest_help = if cksum { "\nDIGEST determines the digest algorithm and default output format:\n  - sysv:     (equivalent to sum -s)\n  - bsd:      (equivalent to sum -r)\n  - crc:      (equivalent to cksum)\n  - crc32b:   (only available through cksum)\n  - md5:      (equivalent to md5sum)\n  - sha1:     (equivalent to sha1sum)\n  - sha2:     (equivalent to sha{224,256,384,512}sum)\n  - sha3:     (only available through cksum)\n  - blake2b:  (equivalent to b2sum)\n  - sm3:      (only available through cksum)" } else { "" }
    gnu.help(f"Usage: {gnu.prog()} [OPTION]... [FILE]...\nPrint or check checksums. With no FILE, or when FILE is -, read standard input.\n  -b, --binary       read in binary mode\n  -c, --check        read checksums and verify files\n  -t, --text         read in text mode\n      --tag          create a BSD-style checksum\n  -z, --zero         end each output line with NUL\n      --quiet        omit OK when checking\n      --status       suppress check output\n      --strict       fail on malformed check lines\n  -w, --warn         warn about malformed check lines\n      --ignore-missing  ignore missing files when checking\n      --help         display this help\n      --version      display version{digest_help}")
    return
  }
  if opts.version { gnu.version(gnu.prog()); return }
  if opts.debug and !cksum { gnu.error("unrecognized option '--debug'"); exit 1 }
  if !cksum and opts.algorithm != "" { gnu.usage_error("the --algorithm option is supported only by cksum") }
  if !cksum and (opts.untagged or opts.base64 or opts.raw) { gnu.usage_error("--untagged, --base64 and --raw are supported only by cksum") }
  let binary = binary_mode(text_args)
  let tagged = tagged_mode(text_args, cksum)
  var algorithm = if opts.algorithm == "" { default_algorithm } else { opts.algorithm }
  if algorithm not in ["bsd", "sysv", "crc", "crc32b", "md5", "sha1", "sha224", "sha256", "sha384", "sha512", "sha2", "sha3", "blake2b", "sm3", "blake3", "shake128", "shake256"] {
    gnu.error(f"invalid argument {gnu.quote(algorithm)} for '--algorithm'")
    eprint "Valid arguments are:"
    for name in ["bsd", "sysv", "crc", "crc32b", "md5", "sha1", "sha224", "sha256", "sha384", "sha512", "sha2", "sha3", "blake2b", "sm3"] { eprint f"  - '{name}'" }
    gnu.try_help()
    exit 1
  }
  var length = opts.length.parse_int() ?? -1
  let length_given = has_length_option(text_args)
  if algorithm == "sha2" or algorithm == "sha3" {
    if !length_given {
      if !opts.check { gnu.usage_error(f"--algorithm={algorithm} requires specifying --length 224, 256, 384, or 512") }
    } else {
      if length < 0 {
        if decimal_text(opts.length) {
          gnu.error(f"invalid length: {gnu.quote(opts.length)}")
          gnu.error(f"digest length for '{algorithm.upper()}' must be 224, 256, 384, or 512")
          exit 1
        }
        gnu.usage_error(f"invalid length: {gnu.quote(opts.length)}")
      }
      if length != 224 and length != 256 and length != 384 and length != 512 {
        gnu.error(f"invalid length: {gnu.quote(opts.length)}")
        gnu.error(f"digest length for '{algorithm.upper()}' must be 224, 256, 384, or 512")
        exit 1
      }
      if algorithm == "sha2" { algorithm = f"sha{length}" }
    }
  } else if algorithm == "blake2b" or algorithm == "blake3" {
    if length < 0 {
      if decimal_text(opts.length) and algorithm == "blake2b" {
        gnu.error(f"invalid length: {gnu.quote(opts.length)}")
        gnu.error(f"maximum digest length for '{label(algorithm, 512)}' is 512 bits")
        exit 1
      }
      gnu.usage_error(f"invalid length: {gnu.quote(opts.length)}")
    }
    if length == 0 { length = if algorithm == "blake2b" { 512 } else { 256 } }
    if algorithm == "blake2b" and length > 512 {
      gnu.error(f"invalid length: {gnu.quote(opts.length)}")
      gnu.error(f"maximum digest length for '{label(algorithm, 512)}' is 512 bits")
      exit 1
    }
    if length % 8 != 0 {
      gnu.error(f"invalid length: {gnu.quote(opts.length)}")
      gnu.usage_error("length is not a multiple of 8")
    }
  } else if algorithm == "shake128" or algorithm == "shake256" {
    if length < 0 { gnu.usage_error(f"invalid length: {gnu.quote(opts.length)}") }
    if length == 0 { length = if algorithm == "shake128" { 256 } else { 512 } }
  } else if length != 0 {
    gnu.usage_error("--length is only supported with --algorithm blake2b, sha2, or sha3")
  }
  let is_numeric = algorithm == "crc" or algorithm == "bsd" or algorithm == "sysv" or algorithm == "crc32b"
  if !opts.check {
    for flag in [if opts.quiet { "quiet" } else { "" }, if opts.status { "status" } else { "" }, if opts.warn { "warn" } else { "" }, if opts.strict { "strict" } else { "" }] {
      if flag != "" { gnu.usage_error(f"the --{flag} option is meaningful only when verifying checksums") }
    }
    if opts.ignore_missing {
      gnu.usage_error("the --ignore-missing option is meaningful only when verifying checksums")
    }
  }
  if opts.tag and opts.text and !binary { gnu.error("--tag does not support --text mode"); exit 1 }
  if cksum and opts.text and !binary and tagged { gnu.usage_error("--text mode is only supported with --untagged") }
  if opts.check and opts.tag { gnu.error("the --tag option is meaningless when verifying checksums"); exit 1 }
  if opts.check and (opts.binary or opts.text) { gnu.usage_error("the --binary and --text options are meaningless when verifying checksums") }
  if opts.check and is_numeric and (!cksum or opts.algorithm != "") {
    gnu.error("--check is not supported with --algorithm={bsd,sysv,crc,crc32b}")
    exit 1
  }
  let files = if opts.files.is_empty() { [b"-"] } else { [gnu.argument_bytes(name, prepared.raw) for name in opts.files] }
  if opts.raw and files.len() > 1 { gnu.usage_error("the --raw option is not supported with multiple files") }
  if opts.raw and opts.base64 { gnu.usage_error("--base64 and --raw are mutually exclusive") }
  if opts.debug and algorithm == "crc" and !opts.check { cpu_feature_debug() }
  var failed = false
  for name in files {
    if opts.check {
      let check_algorithm = if cksum and opts.algorithm == "sha2" { "sha2" } else { algorithm }
      let infer = cksum and (opts.algorithm == "" or opts.algorithm == "sha2" or opts.algorithm == "sha3")
      if !verify_list(name, opts, check_algorithm, length, infer) { failed = true }
    } else if is_numeric {
      match numeric(name, algorithm) {
        Ok(value) => {
          if opts.raw {
            let number = value.checksum
            let octets = if algorithm == "bsd" or algorithm == "sysv" { [number / 256 % 256, number % 256] } else { [number / 16777216 % 256, number / 65536 % 256, number / 256 % 256, number % 256] }
            gnu.write_bytes(bytes.from_ints(octets)?)
            continue
          }
          let suffix = if name == b"-" and opts.files.is_empty() { b"" } else { bytes.concat([b" ", name]) }
          let ending = if opts.zero { b"\0" } else { b"\n" }
          let size = if algorithm == "bsd" { (value.size + 1023) / 1024 } else if algorithm == "sysv" { (value.size + 511) / 512 } else { value.size }
          let checksum = if algorithm == "bsd" { padded(value.checksum, 5, "0") } else { f"{value.checksum}" }
          let blocks = if algorithm == "bsd" { padded(size, 5, " ") } else { f"{size}" }
          gnu.write_bytes(bytes.concat([bytes.from_text(f"{checksum} {blocks}"), suffix, ending]))
        }
        Err(failure) => { name_error_bytes(name, failure); failed = true }
      }
    } else {
      match digest_path(name, algorithm, length) {
        Ok(value) => {
          if opts.raw { gnu.write_bytes(raw_digest(value.hex())?); continue }
          let text = if opts.base64 { value.base64() } else { value.hex() }
          let escape = !opts.zero and needs_escape(name)
          let shown = if escape { escaped(name) } else { name }
          let prefix = if escape { b"\\" } else { b"" }
          let ending = if opts.zero { b"\0" } else { b"\n" }
          let head = if tagged { bytes.from_text(f"{label(algorithm, length)} (") } else { bytes.from_text(f"{text} {if binary { "*" } else { " " }}") }
          let tail = if tagged { bytes.from_text(f") = {text}") } else { b"" }
          gnu.write_bytes(bytes.concat([prefix, head, shown, tail, ending]))
        }
        Err(failure) => { name_error_bytes(name, failure); failed = true }
      }
    }
  }
  if failed { exit 1 }
}
