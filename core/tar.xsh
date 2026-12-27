#!/bin/xsh
use lib.extraction
use lib.find_match
use lib.gnu

# Every tar failure ends the applet with status 1.
error TarError = Invalid

const BLOCK = 512
const NAME_FIELD = 100
const PREFIX_FIELD = 155
const NANOS = 1000000000
const ZERO_BLOCKS = 1024
const TYPE_LONG_NAME = 76
const TYPE_LONG_LINK = 75
const TYPE_PAX = 120
const TYPE_GLOBAL_PAX = 103
const LONG_RECORD_NAME = "././@LongLink"

const USAGE = """Usage: tar {c|r|u|t|x}[vOkmophazjJ]f ARCHIVE [-C DIR] [-X FILE] [-T FILE] [FILE...]
Create, list or extract a tar archive. A missing ARCHIVE, or '-', uses standard
input for reading and standard output for writing.

  c, --create           create an archive from FILE...
  r, --append           add FILE... to the end of an archive that is not packed
  u, --update           the same, for files newer than their copy in the archive
  t, --list             list the archive members
  x, --extract          extract the archive members
  -f, --file ARCHIVE    archive name, or '-' for standard input or output
  -C, --directory DIR   change to DIR before extracting, or before adding the
                        names that follow
  -v, --verbose         verbose member names (a long listing with t)
  -O, --to-stdout       extract regular files to standard output
  -k, --keep-old-files  keep existing files instead of failing or replacing them
  -m, --touch           don't restore modification times
  -o, -p                accepted; modes are always restored, owners never
  -h, --dereference     add the files that symbolic links point to
  -a, --auto-compress   choose the filter by the end of ARCHIVE's name
  -z, --gzip            filter the archive through gzip
  -j, --bzip2           filter the archive through bzip2
  -J, --xz              filter the archive through xz
      --zstd, --lzma    filter the archive through zstd or lzma
  -X, --exclude-from FILE  read --exclude patterns from FILE, one per line
  -T, --files-from FILE    read member names from FILE, one per line
      --exclude=PATTERN           leave out the names that match PATTERN, or that
                                  end in a part after '/' that does
      --overwrite                 replace existing files when extracting
      --strip-components=NUMBER   strip NUMBER leading path components
      --help                      display this help and exit
      --version                   output version information and exit
"""

type Options = {
  mode: Str,
  verbose: Bool,
  archive_path: Str?,
  root: Str,
  compression: Str,
  to_stdout: Bool,
  keep: Bool,
  overwrite: Bool,
  strip: Int,
  excludes: List[Str],
  members: List[Str],
  # The directory of each member name, for create.
  member_roots: List[Str],
  dereference: Bool,
  touch: Bool,
  auto_compress: Bool,
  # For update, the time of the newest copy of each name in the archive.
  known: Map[Int],
  help: Bool,
  version: Bool,
}

# Member kinds: file, dir, symlink, hardlink, fifo, chardev, blockdev, or
# unsupported (any other typeflag). Only file and unsupported members carry data.
type Member = {
  name: Str,
  kind: Str,
  link: Str,
  mode: Int,
  uid: Int,
  gid: Int,
  uname: Str,
  gname: Str,
  size: Int,
  mtime: Int,
  data: Int,
}

type PaxOverrides = {path: Str?, linkpath: Str?}
type Destination = {path: Path, root: FsRoot}
type Fixup = {name: Str, mode: Int, mtime: Int}
type SplitName = {name: Str, prefix: Str}

# A field ends at its first NUL, or at the end of the field when it fills it.
pure field_end(block: Bytes, start: Int, length: Int) -> Int {
  var position = start
  while position < start + length and (block.byte_at(position) ?? 0) != 0 { position += 1 }
  position
}

pure text_field(block: Bytes, start: Int, length: Int) -> Result[Str] {
  let end = field_end(block, start, length)
  block[start..end].utf8()
}

# Numeric fields are octal digits, optionally preceded by spaces and ended by NUL or a space.
pure octal_field(block: Bytes, start: Int, length: Int) -> Result[Int] {
  let end = start + length
  var position = start
  while position < end and (block.byte_at(position) ?? 0) == 32 { position += 1 }
  var value = 0
  while position < end {
    let digit = block.byte_at(position) ?? 0
    break when digit == 0 or digit == 32
    if digit < 48 or digit > 55 { return Err(TarError.Invalid("corrupted octal value in tar header")) }
    value = value * 8 + digit - 48
    position += 1
  }
  Ok(value)
}

pure is_zero_block(block: Bytes) -> Bool {
  for position in range(BLOCK) {
    return false when (block.byte_at(position) ?? 0) != 0
  }
  true
}

# The checksum covers every header byte, with the checksum field itself counted as spaces.
pure header_sum(block: Bytes) -> Int {
  var total = 0
  for position in range(BLOCK) {
    total += if position >= 148 and position < 156 { 32 } else { block.byte_at(position) ?? 0 }
  }
  total
}

# Member data is stored in whole blocks.
pure padded(size: Int) -> Int {
  (size + BLOCK - 1) / BLOCK * BLOCK
}

# Extended records have the form "LEN KEY=VALUE\n", where LEN counts the whole record.
# Only path and linkpath change a member's name or link; other records are ignored.
pure pax_overrides(body: Bytes) -> Result[PaxOverrides] {
  let text = body as Str
  var overrides: PaxOverrides = PaxOverrides(path: null, linkpath: null)
  var position = 0
  while position < text.byte_len() {
    let space = text.find(" ", position) ?? -1
    return Err(TarError.Invalid("malformed extended header")) when space < 0
    let length = text.byte_slice(position, length: space - position).parse_int_decimal()?
    if length <= 0 or position + length > text.byte_len() { return Err(TarError.Invalid("malformed extended header")) }
    let record = text.byte_slice(position, length:)
    let assignment = record.byte_slice(space + 1 - position, length: length - (space + 1 - position) - 1)
    let equals = assignment.find("=") ?? -1
    return Err(TarError.Invalid("malformed extended header")) when equals < 0
    let key = assignment.byte_slice(0, length: equals)
    let value = assignment.byte_slice(equals + 1)
    if key == "path" {
      overrides = {path: value, linkpath: overrides.linkpath}
    } else if key == "linkpath" {
      overrides = {path: overrides.path, linkpath: value}
    }
    position += length
  }
  Ok(overrides)
}

# The ustar prefix is a directory part of the name; a separator joins it to the
# name unless the prefix already ends with one.
pure join_prefix(prefix: Str, base: Str) -> Str {
  var rest = base
  while rest.starts_with("/") { rest = rest.byte_slice(1) }
  if prefix.ends_with("/") { f"{prefix}{rest}" } else { f"{prefix}/{rest}" }
}

pure body_bytes(data: Bytes, start: Int, size: Int) -> Result[Bytes] {
  return Err(TarError.Invalid("short read")) when size > data.len() - start
  Ok(data[start..start + size])
}

pure body_text(data: Bytes, start: Int, size: Int) -> Result[Str] {
  let body = body_bytes(data, start, size)?
  text_field(body, 0, body.len())
}

# Parses every member of an uncompressed tar stream. An empty input is an error,
# a zero block ends the stream and a second zero block ends it for good; missing
# trailing blocks after the last member are accepted.
pure read_members(data: Bytes) -> Result[List[Member]] {
  var position = 0
  var after_zero = false
  var long_name = null
  var long_link = null
  var overrides: PaxOverrides = PaxOverrides(path: null, linkpath: null)
  let members: List[Member] = collect {
    while true {
      let remaining = data.len() - position
      break when remaining < 0
      if remaining == 0 {
        return Err(TarError.Invalid("short read")) when position == 0
        break
      }

      return Err(TarError.Invalid("short read")) when remaining < BLOCK
      let block = data[position..position + BLOCK]
      position += BLOCK
      if is_zero_block(block) {
        break when after_zero
        after_zero = true
        continue
      }

      after_zero = false
      return Err(TarError.Invalid("invalid tar magic")) when block[257..262] != b"ustar"
      if octal_field(block, 148, 8)? != header_sum(block) {
        return Err(TarError.Invalid("invalid tar header checksum"))
      }

      var flag = block.byte_at(156) ?? 0
      if flag == 0 { flag = 48 }
      let size = octal_field(block, 124, 12)?
      let mtime = octal_field(block, 136, 12)?
      if flag == TYPE_LONG_NAME or flag == TYPE_LONG_LINK or flag == TYPE_PAX or flag == TYPE_GLOBAL_PAX {
        if flag == TYPE_LONG_NAME {
          long_name = body_text(data, position, size)?
        } else if flag == TYPE_LONG_LINK {
          long_link = body_text(data, position, size)?
        } else if flag == TYPE_PAX {
          overrides = pax_overrides(body_bytes(data, position, size)?)?
        }

        position += padded(size)
        continue
      }

      let prefix = if block[257..262] == b"ustar" { text_field(block, 345, PREFIX_FIELD)? } else { "" }
      let base = text_field(block, 0, NAME_FIELD)?
      let joined = if prefix == "" { base } else { join_prefix(prefix, base) }
      let name = overrides.path ?? long_name ?? joined
      let link = overrides.linkpath ?? long_link ?? text_field(block, 157, NAME_FIELD)?
      let kind = if flag == 48 or flag == 55 {
        "file"
      } else if flag == 49 {
        "hardlink"
      } else if flag == 50 {
        "symlink"
      } else if flag == 51 {
        "chardev"
      } else if flag == 52 {
        "blockdev"
      } else if flag == 53 {
        "dir"
      } else if flag == 54 {
        "fifo"
      } else {
        "unsupported"
      }
      let has_data = kind == "file" or kind == "unsupported"
      let body_size = if has_data { size } else { 0 }
      return Err(TarError.Invalid("short read")) when body_size > data.len() - position
      yield {
        name: name,
        kind: kind,
        link: link,
        mode: octal_field(block, 100, 8)?,
        uid: octal_field(block, 108, 8)?,
        gid: octal_field(block, 116, 8)?,
        uname: text_field(block, 265, 32)?,
        gname: text_field(block, 297, 32)?,
        size: body_size,
        mtime: mtime,
        data: position,
      }
      position += padded(body_size)
      long_name = null
      long_link = null
      overrides = {path: null, linkpath: null}
    }
  }
  Ok(members)
}

# Member names compare without leading "/", leading "./" and trailing "/", so
# "./a/b", "a/b/" and "/a/b" name the same member. The empty name is the archive root.
pure canonical(name: Str) -> Str {
  var text = name
  while text.starts_with("/") { text = text.byte_slice(1) }
  while text.starts_with("./") { text = text.byte_slice(2) }
  while text.ends_with("/") { text = text.byte_slice(0, length: text.byte_len() - 1) }
  if text == "." { "" } else { text }
}

# A pattern names a member or a directory whose members it covers.
pure covers(name: Str, pattern: Str) -> Bool {
  let key = canonical(pattern)
  key == "" or name == key or name.starts_with(f"{key}/")
}

# Whether PATTERN matches NAME, one of the directories above it, or what follows a "/" in one of these.
pure excluded(name: Str, excludes: List[Str]) -> Bool {
  return false when excludes.is_empty()
  let parts = name.split("/")
  for pattern in excludes {
    let wanted = if pattern.starts_with("./") { canonical(pattern) } else { pattern }
    for end in range(1, parts.len() + 1) {
      for start in range(end) {
        return true when find_match.glob_bytes(bytes.from_text(wanted), bytes.from_text(parts[start..end].join("/")))
      }
    }
  }
  false
}

pure selected(name: Str, members: List[Str], excludes: List[Str]) -> Bool {
  if ! members.is_empty() {
    var listed = false
    for pattern in members {
      if covers(name, pattern) { listed = true }
    }
    return false unless listed
  }
  ! excluded(name, excludes)
}

# The first operand that names no member of the archive, or null when all are found.
pure first_missing(members: List[Member], operands: List[Str]) -> Str? {
  for operand in operands {
    var seen = false
    for member in members {
      if covers(canonical(member.name), operand) {
        seen = true
        break
      }
    }
    return operand unless seen
  }
  null
}

pure strip_components(name: Str, count: Int) -> Str {
  var text = name
  var left = count
  while left > 0 {
    let slash = text.find("/") ?? -1
    return "" when slash < 0
    text = text.byte_slice(slash + 1)
    left -= 1
  }
  text
}

proc open_destination(path: Path) [fs, error] -> Result[Destination] {
  if ! is_directory(path) {
    path.mkdir()
  }
  Ok({path: path, root: fs.open_root(path)?})
}

proc member_path(destination: Destination, name: Str, leaf: Bool) [fs, error] -> Result[Path] {
  for part in name.split("/") {
    if part == ".." { return Err(TarError.Invalid(f"{name}: refusing to extract a member with '..' in its name")) }
  }
  return Ok(destination.path) when name == ""
  if let Err(failure) = extraction.confine(destination.root, fp"{name}", leaf) {
    return Err(TarError.Invalid(f"{name}: refusing to extract: {gnu.strerror(failure)}"))
  }
  Ok(fp"{destination.path}/{name}")
}

pure type_char(kind: Str) -> Str {
  match kind {
    "dir" => "d"
    "symlink" => "l"
    "chardev" => "c"
    "blockdev" => "b"
    "fifo" => "p"
    else => "-"
  }
}

pure permission(mode: Int, bit: Int, letter: Str) -> Str {
  if mode.bit_and(bit) != 0 { letter } else { "-" }
}

# Execute bits also carry the setuid, setgid and sticky markers.
pure execute_char(mode: Int, execute_mask: Int, special: Int, special_set: Str, special_unset: Str) -> Str {
  let executable = mode.bit_and(execute_mask) != 0
  if mode.bit_and(special) != 0 {
    if executable { special_set } else { special_unset }
  } else if executable {
    "x"
  } else {
    "-"
  }
}

pure mode_text(kind: Str, mode: Int) -> Str {
  let owner_bits = permission(mode, 0o400, "r") + permission(mode, 0o200, "w") + execute_char(mode, 0o100, 0o4000, "s", "S")
  let group_bits = permission(mode, 0o040, "r") + permission(mode, 0o020, "w") + execute_char(mode, 0o010, 0o2000, "s", "S")
  let other_bits = permission(mode, 0o004, "r") + permission(mode, 0o002, "w") + execute_char(mode, 0o001, 0o1000, "t", "T")
  f"{type_char(kind)}{owner_bits}{group_bits}{other_bits}"
}

proc list_line(member: Member) [time, error] -> Result[Str] {
  let calendar = time.to_calendar(member.mtime * NANOS, utc: false)?
  let user_name = if member.uname == "" { f"{member.uid}" } else { member.uname }
  let group_name = if member.gname == "" { f"{member.gid}" } else { member.gname }
  let target = if member.kind == "symlink" or member.kind == "hardlink" { f" -> {member.link}" } else { "" }
  Ok(f"{mode_text(member.kind, member.mode)} {user_name}/{group_name} {member.size:>9} {calendar.year:04}-{calendar.month:02}-{calendar.day:02} {calendar.hour:02}:{calendar.minute:02}:{calendar.second:02} {member.name}{target}")
}

# Reads the archive bytes. A compression name comes from an option; without
# one, a file archive is detected from its magic bytes; piped input is never sniffed.
proc archive_data(opts: Options) [fs, io, error, process, env] -> Result[Bytes] {
  if opts.archive_path == null {
    let raw = io.stdin_bytes()?
    if opts.compression == "" {
      let format = detected_format(raw)
      return Err(TarError.Invalid(f"Archive is compressed. Use {filter_option(format)} option")) when format != ""
      refuse_unknown(raw)
      return Ok(raw)
    }
    tempdir scratch {
      let source = fp"{scratch}/archive"
      source.write(raw)
      return Ok(unpacked(source, opts.compression)?)
    }
  }
  let name = opts.archive_path ?? ""
  let source = fp"{name}"
  let raw = source.read_bytes() ?? { |failure| return Err(TarError.Invalid(f"{name}: Cannot open: {gnu.strerror(failure)}")) }
  let format = if opts.compression != "" { opts.compression } else { detected_format(raw) }
  if format == "" {
    refuse_unknown(raw)
    return Ok(raw)
  }
  # A pipe is read once.
  if ! source.is_file() {
    tempdir scratch {
      let copy = fp"{scratch}/archive"
      copy.write(raw)
      return Ok(unpacked(copy, format)?)
    }
  }
  Ok(unpacked(source, format)?)
}

proc unpacked(source: Path, format: Str) [fs, io, error] -> Result[Bytes, Error] {
  if format not in ["zstd", "lzma"] { return Ok(archive.decompress_bytes(source, wrapping(format))?) }
  var data = b""
  tempdir scratch {
    let plain = fp"{scratch}/archive.tar"
    compression.transform(source, plain, format, decode: true, metadata: false, overwrite: true)
    data = plain.read_bytes()?
  }
  Ok(data)
}

proc pack(raw: Path, destination: Path, format: Str) [fs, io, error] {
  if format in ["zstd", "lzma"] {
    compression.transform(raw, destination, format, decode: false, level: if format == "zstd" { 3 } else { 6 }, metadata: false, overwrite: true)
  } else {
    archive.compress(raw, destination, format: wrapping(format), collision: .Replace)
  }
  Ok()
}

pure wrapping(name: Str) -> archive.Compression {
  match name {
    "gz" => .Gzip
    "bz2" => .Bzip2
    "xz" => .Xz
    else => .Plain
  }
}

pure filter_option(format: Str) -> Str {
  match format { "gz" => "-z"; "bz2" => "-j"; "xz" => "-J"; else => f"--{format}" }
}

# Says what an archive is packed with when there is no filter for it here.
pure refuse_unknown(raw: Bytes) -> Result[Unit, Error] {
  let packer = if raw[..4] == b"LZIP" { "lzip" } else if raw[..2] == b"\x1f\x9d" { "compress" } else if raw[..4] == b"\x89LZO" { "lzop" } else { "" }
  return Err(TarError.Invalid(f"the archive is packed with {packer}, which tar can't read")) when packer != ""
  Ok()
}

pure detected_format(raw: Bytes) -> Str {
  if raw[..2] == b"\x1f\x8b" { "gz" } else if raw[..3] == b"BZh" { "bz2" } else if raw[..6] == b"\xfd7zXZ\x00" { "xz" } else if raw[..4] == b"\x28\xb5\x2f\xfd" { "zstd" } else if raw[..5] == b"\x5d\x00\x00\x80\x00" { "lzma" } else { "" }
}

proc list_members(opts: Options) [fs, io, error, process, env, time] {
  let members = read_members(archive_data(opts)?)?
  for member in members {
    continue unless selected(canonical(member.name), opts.members, opts.excludes)
    if opts.verbose {
      print list_line(member)?
    } else {
      print $member.name
    }
  }
  if let missing = first_missing(members, opts.members) {
    return Err(TarError.Invalid(f"{missing}: Not found in archive"))
  }
  Ok()
}

# Path.is_dir fails for a missing path, so existence is checked first.
proc is_directory(target: Path) [fs, error] -> Result[Bool] {
  return Ok(false) unless target.exists()
  target.is_dir()
}

# Makes the parent directories of an extraction target exist.
proc ensure_parent(target: Path) [fs, error] {
  let parent = target.parent()
  if ! is_directory(parent) {
    parent.mkdir()
  }
  Ok()
}

# Decides what happens when the target already exists. The default refuses to
# replace it; -k skips it; --overwrite removes it first. Returns false to skip.
proc prepare_destination(target: Path, opts: Options) [fs, error] -> Result[Bool] {
  match fs.stat(target, follow_symlinks: false) {
    Ok(_) => {}
    Err(failure) => {
      return Ok(true) when gnu.errno(failure) == 2
      return Err(TarError.Invalid(f"{target}: Cannot stat: {gnu.strerror(failure)}"))
    }
  }
  return Ok(false) when opts.keep
  if opts.overwrite {
    target.remove()
    return Ok(true)
  }
  Err(TarError.Invalid(f"{target}: destination exists"))
}

# Creates one member below the destination. A directory returns a fixup so its
# mode and mtime are set after its contents, which a read-only mode would block.
proc extract_one(member: Member, name: Str, destination: Destination, data: Bytes, opts: Options) [fs, io, error, process, env] -> Result[Fixup?] {
  let target = member_path(destination, name, member.kind == "dir")?
  if member.kind == "dir" {
    if ! is_directory(target) {
      target.mkdir()
    }
    return Ok({name: name, mode: member.mode, mtime: member.mtime})
  }
  if member.kind == "chardev" or member.kind == "blockdev" or member.kind == "fifo" or member.kind == "unsupported" {
    gnu.error(f"skipping {member.kind} member {member.name}")
    return Ok(null)
  }
  ensure_parent(target)
  return Ok(null) unless prepare_destination(target, opts)
  match member.kind {
    "file" => {
      target.write(data[member.data..member.data + member.size])
      target.chmod(member.mode.bit_and(0o7777))
      fs.set_times(target, mtime_ns: member.mtime * NANOS, follow_symlinks: false) unless opts.touch
    }
    "symlink" => target.symlink(to: fp"{member.link}")
    "hardlink" => fs.link(member_path(destination, strip_components(canonical(member.link), opts.strip), false)?, target, follow_symlinks: false)
    else => {}
  }
  Ok(null)
}

# Member names go to standard error when standard output carries the archive or its files.
proc show_name(name: Str, output_taken: Bool) [io, error] {
  if output_taken { eprint $name } else { print $name }
}

proc extract_members(opts: Options) [fs, io, error, process, env] {
  let data = archive_data(opts)?
  let members = read_members(data)?
  let opened: Destination? = if opts.to_stdout { null } else { open_destination(fp"{opts.root}")? }
  let fixups: List[Fixup] = collect {
    for member in members {
      let name = canonical(member.name)
      continue unless selected(name, opts.members, opts.excludes)
      let stripped = strip_components(name, opts.strip)
      continue when stripped == ""
      guard let destination = opened else {
        show_name(member.name, true) when opts.verbose
        if member.kind == "file" { gnu.write_bytes(data[member.data..member.data + member.size]) }
        continue
      }
      if opts.verbose { print $member.name }
      if let fixup = extract_one(member, stripped, destination, data, opts)? {
        yield fixup
      }
    }
  }
  if let missing = first_missing(members, opts.members) {
    return Err(TarError.Invalid(f"{missing}: Not found in archive"))
  }
  guard let destination = opened else { return }
  for index in range(fixups.len()) {
    let fixup = fixups[fixups.len() - 1 - index]
    let target = member_path(destination, fixup.name, true)?
    target.chmod(fixup.mode.bit_and(0o7777))
    fs.set_times(target, mtime_ns: fixup.mtime * NANOS, follow_symlinks: false) unless opts.touch
  }
  Ok()
}

# The ustar name field holds 100 bytes; a longer name is split at a '/' so the
# prefix holds the leading part, up to 155 bytes, and the name holds the rest.
# Null when no '/' stands in the right place.
pure split_name(name: Str) -> SplitName? {
  return {name: name, prefix: ""} when name.byte_len() <= NAME_FIELD
  var position = if name.byte_len() - 1 < PREFIX_FIELD { name.byte_len() - 1 } else { PREFIX_FIELD }
  while position > 0 and position >= name.byte_len() - NAME_FIELD - 1 {
    if name.byte_at(position) == 47 and position < name.byte_len() - 1 {
      return {name: name.byte_slice(position + 1), prefix: name.byte_slice(0, length: position)}
    }
    position -= 1
  }
  null
}

# A numeric field holds width - 1 octal digits and a NUL.
pure octal_text(value: Int, width: Int) -> Result[Str] {
  var digits = ""
  var left = value
  while true {
    digits = f"{"01234567".byte_slice(left % 8, length: 1)}{digits}"
    left = left / 8
    break when left == 0
  }
  if digits.byte_len() > width - 1 { return Err(TarError.Invalid("value too large for tar header")) }
  var padded_digits = digits
  while padded_digits.byte_len() < width - 1 { padded_digits = f"0{padded_digits}" }
  Ok(f"{padded_digits}\0")
}

pure field(text: Str, width: Int) -> Str {
  var result = text
  while result.byte_len() < width { result += "\0" }
  result
}

# What a header says besides the name and the link. DEVICE is the number of a device node.
type HeaderFacts = {flag: Str, mode: Int, uid: Int, gid: Int, size: Int, mtime: Int, device: Int?}

pure header_text(split: SplitName, facts: HeaderFacts, link: Str, checksum: Str) -> Result[Str] {
  let device = facts.device
  let major = if device == null { "" } else { octal_text(fs.dev_major(device), 8)? }
  let minor = if device == null { "" } else { octal_text(fs.dev_minor(device), 8)? }
  Ok(f"{field(split.name, NAME_FIELD)}{field(octal_text(facts.mode, 8)?, 8)}{field(octal_text(facts.uid, 8)?, 8)}{field(octal_text(facts.gid, 8)?, 8)}{field(octal_text(facts.size, 12)?, 12)}{field(octal_text(facts.mtime, 12)?, 12)}{checksum}{field(facts.flag, 1)}{field(link, NAME_FIELD)}{field("ustar\0", 6)}{field("00", 2)}{field("", 32)}{field("", 32)}{field(major, 8)}{field(minor, 8)}{field(split.prefix, PREFIX_FIELD)}{field("", 12)}")
}

# One 512-byte header. The checksum is computed over the header with its own
# field counted as spaces, then written in its place.
pure header_block(split: SplitName, facts: HeaderFacts, link: Str) -> Result[Bytes] {
  let blank = header_text(split, facts, link, "        ")?
  let total = header_sum(bytes.from_text(blank))
  Ok(bytes.from_text(header_text(split, facts, link, f"{octal_text(total, 7)?} ")?))
}

# TEXT with zeros up to the end of its last block.
pure in_blocks(body: Bytes) -> Result[Bytes] {
  Ok(bytes.concat([body, bytes.zero(padded(body.len()) - body.len())?]))
}

# GNU's record for a name or link that its header has no room for. It stands in front of that header.
pure long_record(flag: Str, text: Str) -> Result[List[Bytes]] {
  let body = bytes.from_text(f"{text}\0")
  let facts = HeaderFacts(flag:, mode: 0o644, uid: 0, gid: 0, size: body.len(), mtime: 0, device: null)
  Ok([header_block({name: LONG_RECORD_NAME, prefix: ""}, facts, "")?, in_blocks(body)?])
}

# The start of TEXT that fills a name field at most, without cutting a character apart.
pure fitting(text: Str) -> Str {
  let raw = bytes.from_text(text)
  var end = if raw.len() < NAME_FIELD { raw.len() } else { NAME_FIELD }
  loop {
    if let Ok(start) = raw[..end].utf8() { return start }
    end -= 1
  }
}

# The header of a member, behind the records that its name or link needs.
pure member_header(name: Str, facts: HeaderFacts, link: Str) -> Result[List[Bytes]] {
  let split = split_name(name)
  let long_name = if split == null { long_record("L", name)? } else { [] }
  let long_link = if link.byte_len() > NAME_FIELD { long_record("K", link)? } else { [] }
  let header = header_block(split ?? {name: fitting(name), prefix: ""}, facts, fitting(link))?
  Ok([@long_link, @long_name, header])
}

# The file that an archive name stands for now, or null when it doesn't exist yet.
type FileId = {dev: Int, ino: Int}
proc file_id(name: Str?) [fs, error] -> FileId? {
  return null when name == null
  let info = fs.stat(fp"{name}") ?? { |_| return null }
  {dev: info.dev, ino: info.ino}
}

# What becomes of one name: its blocks, and whether something could not be read.
type Packed = {chunks: List[Bytes], failed: Bool}

proc unread(name: Str, action: Str, failure: Error) [io, error, process, env] -> Packed {
  gnu.error(f"{name}: Cannot {action}: {gnu.strerror(failure)}")
  {chunks: [], failed: true}
}

# A member is its header and data; directories recurse in the order the
# filesystem lists them, and excluded names are left out with their subtrees.
# What cannot be read is reported and left out, and the rest is still packed.
# INSIDE holds the directories being packed around this one: with -h a link can
# lead back to one of them, and following it would never end.
proc member_chunks(name: Str, source: Path, opts: Options, archive_file: FileId?, inside: List[FileId]) [fs, io, error, process, env] -> Result[Packed] {
  let nothing = Packed([], false)
  return Ok(nothing) when excluded(canonical(name), opts.excludes)
  let info = fs.stat(source, follow_symlinks: opts.dereference) ?? { |failure| return Ok(unread(name, "stat", failure)) }
  if archive_file == FileId(dev: info.dev, ino: info.ino) {
    gnu.error(f"{name}: file is the archive; not dumped")
    return Ok(nothing)
  }
  let itself = FileId(dev: info.dev, ino: info.ino)
  if info.kind == "dir" and itself in inside {
    gnu.error(f"{name}: directory contains itself; not dumped")
    return Ok({chunks: [], failed: true})
  }
  let mode = info.mode.bit_and(0o7777)
  # A time before 1970 has no octal form.
  let mtime = if info.mtime_ns < 0 { 0 } else { info.mtime_ns / NANOS }
  # A copy that is as new is kept, but a directory may hold newer files.
  let current = opts.known.get(canonical(name)) ?? -1
  return Ok(nothing) when info.kind != "dir" and current >= mtime
  let facts = HeaderFacts(flag: "0", mode:, uid: info.uid, gid: info.gid, size: 0, mtime:, device: null)
  match info.kind {
    "dir" => {
      let dir_name = if name.ends_with("/") { name } else { f"{name}/" }
      let children = fs.children(source) ?? { |failure| return Ok(unread(name, "open", failure)) }
      show_name(dir_name, opts.archive_path == null) when opts.verbose and current < mtime
      var failed = false
      let chunks: List[Bytes] = collect {
        yield @member_header(dir_name, {...facts, flag: "5"}, "")? unless current >= mtime
        for child in children {
          let packed = member_chunks(f"{dir_name}{child.name}", child.path, opts, archive_file, inside.push(itself))?
          failed = true when packed.failed
          yield @packed.chunks
        }
      }
      return Ok({chunks, failed})
    }
    "file" => {
      let body = source.read_bytes() ?? { |failure| return Ok(unread(name, "open", failure)) }
      show_name(name, opts.archive_path == null) when opts.verbose
      return Ok({chunks: [@member_header(name, {...facts, size: body.len()}, "")?, in_blocks(body)?], failed: false})
    }
    "socket" => {
      gnu.error(f"{name}: socket ignored")
      return Ok(nothing)
    }
    else => {}
  }
  let link = if info.kind == "symlink" { (source.readlink() ?? { |failure| return Ok(unread(name, "readlink", failure)) }).display() } else { "" }
  let flag = match info.kind { "symlink" => "2"; "char" => "3"; "block" => "4"; "fifo" => "6"; else => "" }
  if flag == "" {
    gnu.error(f"{name}: unknown file type; file ignored")
    return Ok({chunks: [], failed: true})
  }
  show_name(name, opts.archive_path == null) when opts.verbose
  let device: Int? = if flag in ["3", "4"] { info.rdev } else { null }
  Ok({chunks: member_header(name, {...facts, flag: flag, device: device}, link)?, failed: false})
}

# Writes archive bytes to the archive file or standard output, through the
# compression that an option or the archive's name asked for.
proc write_archive(opts: Options, data: Bytes) [fs, io, error, process, env] {
  if opts.compression == "" {
    if opts.archive_path == null {
      gnu.write_bytes(data)
    } else {
      fp"{opts.archive_path}".write(data)
    }
    return
  }
  tempdir scratch {
    let raw = fp"{scratch}/archive.tar"
    let packed = fp"{scratch}/archive.out"
    raw.write(data)
    if opts.archive_path == null {
      pack(raw, packed, opts.compression)
      gnu.write_bytes(packed.read_bytes()?)
    } else {
      # A device, a pipe or a link that has the archive's name is written
      # through; packing to it would put a file in its place.
      let target = fp"{opts.archive_path}"
      let there = fs.stat(target, follow_symlinks: false)
      if there is Ok({kind: "file"}) or there is Err(_) {
        pack(raw, target, opts.compression)
      } else {
        pack(raw, packed, opts.compression)
        let _ = fs.copy_file(packed, target, overwrite: true)?
      }
    }
  }
  Ok()
}

# The front of NAME that a member name leaves out: everything up to its last ".." part, and leading slashes.
pure unsafe_prefix(name: Str) -> Str {
  var end = 0
  var position = 0
  for part in name.split("/") {
    position += part.byte_len() + 1
    end = position when part == ".."
  }
  end = name.byte_len() when end > name.byte_len()
  while name.byte_at(end) == 47 { end += 1 }
  name.byte_slice(0, length: end)
}

# The blocks of every name that was given, and whether something could not be read.
proc packed_members(opts: Options) [fs, io, error, process, env] -> Result[Packed] {
  let existing = file_id(opts.archive_path)
  var failed = false
  var told = []
  let chunks: List[Bytes] = collect {
    for index in range(opts.members.len()) {
      let operand = opts.members[index]
      let source = if operand.starts_with("/") { fp"{operand}" } else { fp"{opts.member_roots[index]}/{operand}" }
      let front = unsafe_prefix(operand)
      if front != "" and front not in told {
        gnu.error(f"Removing leading `{front}' from member names")
        told += [front]
      }
      let rest = operand.byte_slice(front.byte_len())
      let packed = member_chunks(if rest == "" { "." } else { rest }, source, opts, existing, [])?
      failed = true when packed.failed
      yield @packed.chunks
    }
  }
  Ok({chunks, failed})
}

proc create_archive(opts: Options) [fs, io, error, process, env] {
  if opts.members.is_empty() { return Err(TarError.Invalid("Cowardly refusing to create an empty archive")) }
  let packed = packed_members(opts)?
  write_archive(opts, bytes.concat([@packed.chunks, bytes.zero(ZERO_BLOCKS)?]))
  return Err(TarError.Invalid("Exiting with failure status due to previous errors")) when packed.failed
  Ok()
}

# Adds members behind the last one of an archive. The blocks before stay as
# they are; only the zeros at the end move.
proc append_archive(opts: Options) [fs, io, error, process, env] {
  let name = opts.archive_path ?? ""
  if name == "" { return Err(TarError.Invalid("an archive on standard input can't be added to")) }
  let target = fp"{name}"
  return create_archive({...opts, mode: "create"}) unless target.exists()
  let data = target.read_bytes() ?? { |failure| return Err(TarError.Invalid(f"{name}: Cannot open: {gnu.strerror(failure)}")) }
  if opts.compression != "" or detected_format(data) != "" { return Err(TarError.Invalid("Cannot update compressed archives")) }
  refuse_unknown(data)
  let members = if data.is_empty() { [] } else { read_members(data)? }
  let end = if members.is_empty() { 0 } else { members[-1].data + padded(members[-1].size) }
  var known: Map[Int] = {}
  if opts.mode == "update" {
    for member in members {
      let key = canonical(member.name)
      if member.mtime > (known.get(key) ?? -1) { known = known.set(key, member.mtime) }
    }
  }
  let packed = packed_members({...opts, known})?
  if ! packed.chunks.is_empty() {
    let file = unix.open_fd(target, write: true)?
    defer unix.close_fd(file)
    let _ = unix.seek_fd(file, end)?
    unix.write_all_fd(file, bytes.concat([@packed.chunks, bytes.zero(ZERO_BLOCKS)?]))
  }
  return Err(TarError.Invalid("Exiting with failure status due to previous errors")) when packed.failed
  Ok()
}

proc execute(opts: Options) [fs, io, error, process, env, time] -> Result[Unit] {
  match opts.mode {
    "create" => create_archive(opts)
    "append" | "update" => append_archive(opts)
    "list" => list_members(opts)
    else => extract_members(opts)
  }
}

# A mode letter chooses one operation; repeating the same one is accepted.
proc choose_mode(current: Str, next: Str) [process, env] -> Str {
  if current != "" and current != next {
    gnu.usage_error("You may not specify more than one '-Acdtrux' option")
  }
  next
}

# Member names listed in a file, one per line. A file that cannot be read ends the applet.
proc read_names(path_text: Str) [fs, error, process, env] -> List[Str] {
  match fp"{path_text}".read_lines() {
    Ok(lines) => {
      let names = collect {
        for line in lines {
          yield line when line != ""
        }
      }
      names
    }
    Err(failure) => {
      gnu.cannot_open(path_text, failure)
      exit 1
    }
  }
}

# The option letter that a long option stands for.
pure letter_of(long_name: Str) -> Str {
  match long_name {
    "create" => "c"
    "append" => "r"
    "update" => "u"
    "list" => "t"
    "extract" | "get" => "x"
    "file" => "f"
    "directory" => "C"
    "verbose" => "v"
    "to-stdout" => "O"
    "keep-old-files" => "k"
    "touch" => "m"
    "no-same-owner" | "numeric-owner" => "o"
    "preserve-permissions" | "same-permissions" => "p"
    "dereference" => "h"
    "auto-compress" => "a"
    "gzip" | "gunzip" | "ungzip" => "z"
    "bzip2" => "j"
    "xz" => "J"
    "exclude-from" => "X"
    "files-from" => "T"
    else => ""
  }
}

# The filter that the end of an archive's name asks for.
pure compression_of(name: Str) -> Str {
  if rx"\.(gz|tgz|taz)$".matches(name) { "gz" } else if rx"\.(bz2|tbz2?|tz2)$".matches(name) { "bz2" } else if rx"\.(xz|txz)$".matches(name) { "xz" } else if rx"\.(zst|tzst)$".matches(name) { "zstd" } else if rx"\.(lzma|tlz)$".matches(name) { "lzma" } else { "" }
}

proc with_members(opts: Options, names: List[Str]) -> Options {
  {...opts, members: [@opts.members, @names], member_roots: [@opts.member_roots, @[opts.root for _ in names]]}
}

proc with_letter(opts: Options, letter: Str, value: Str) [fs, error, process, env] -> Options {
  match letter {
    "f" => {...opts, archive_path: if value == "-" { null } else { value }}
    "C" => {...opts, root: if value.starts_with("/") or opts.root == "." { value } else { f"{opts.root}/{value}" }}
    "X" => {...opts, excludes: [@opts.excludes, @read_names(value)]}
    "T" => with_members(opts, read_names(value))
    "c" => {...opts, mode: choose_mode(opts.mode, "create")}
    "r" => {...opts, mode: choose_mode(opts.mode, "append")}
    "u" => {...opts, mode: choose_mode(opts.mode, "update")}
    "t" => {...opts, mode: choose_mode(opts.mode, "list")}
    "x" => {...opts, mode: choose_mode(opts.mode, "extract")}
    "v" => {...opts, verbose: true}
    "O" => {...opts, to_stdout: true}
    "k" => {...opts, keep: true}
    "m" => {...opts, touch: true}
    "h" => {...opts, dereference: true}
    "a" => {...opts, auto_compress: true}
    "o" | "p" => opts
    "z" => {...opts, compression: "gz"}
    "j" => {...opts, compression: "bz2"}
    "J" => {...opts, compression: "xz"}
    else => {
      gnu.usage_error(f"{if letter == "Z" { "unsupported" } else { "invalid" }} option -- '{letter}'")
      opts
    }
  }
}

# Accepts the classic bundled form (`tar xvf ARCHIVE`) by treating a first word
# without a dash as option letters, then parses long options and operands.
proc parse_options(argv: List[Str]) [fs, error, process, env] -> Options {
  var opts: Options = Options(mode: "", verbose: false, archive_path: null, root: ".", compression: "", to_stdout: false, keep: false, overwrite: false, strip: 0, excludes: [], members: [], member_roots: [], dereference: false, touch: false, auto_compress: false, known: {}, help: false, version: false)
  var words = argv
  if ! words.is_empty() and ! words[0].starts_with("-") {
    words = [f"-{words[0]}", @words[1..]]
  }
  var index = 0
  var operands_only = false
  while index < words.len() {
    let word = words[index]
    index += 1
    if operands_only or word == "-" or ! word.starts_with("-") {
      opts = with_members(opts, [word])
      continue
    }
    if word == "--" {
      operands_only = true
      continue
    }
    if word.starts_with("--") {
      let body = word.byte_slice(2)
      let equals = body.find("=") ?? -1
      let long_name = if equals < 0 { body } else { body.byte_slice(0, length: equals) }
      let letter = letter_of(long_name)
      var value = if equals < 0 { "" } else { body.byte_slice(equals + 1) }
      if long_name in ["strip-components", "exclude"] or letter in ["f", "C", "X", "T"] {
        if equals < 0 {
          if index >= words.len() { gnu.usage_error(f"option '--{long_name}' requires an argument") }
          value = words[index]
          index += 1
        }
      } else if equals >= 0 and letter != "" { gnu.usage_error(f"option '--{long_name}' doesn't allow an argument") }
      match long_name {
        "overwrite" => opts.overwrite = true
        "help" => opts.help = true
        "version" => opts.version = true
        "exclude" => opts.excludes += [value]
        "zstd" | "lzma" => opts.compression = long_name
        "strip-components" => {
          if let Ok(count) = value.parse_int_decimal() {
            opts.strip = count
          } else {
            gnu.usage_error(f"invalid number of strip components {gnu.quote_value(value)}")
          }
        }
        else => {
          if letter == "" { gnu.usage_error(f"unrecognized option '--{long_name}'") }
          opts = with_letter(opts, letter, value)
        }
      }
      continue
    }
    var position = 1
    while position < word.byte_len() {
      let letter = word.byte_slice(position, length: 1)
      position += 1
      var value = ""
      if letter in ["f", "C", "X", "T"] {
        value = word.byte_slice(position)
        position = word.byte_len()
        if value == "" {
          if index >= words.len() { gnu.usage_error(f"option requires an argument -- '{letter}'") }
          value = words[index]
          index += 1
        }
      }
      opts = with_letter(opts, letter, value)
    }
  }
  if ! opts.help and ! opts.version and opts.mode == "" {
    gnu.usage_error("You must specify one of the '-Acdtrux' options")
  }
  if opts.auto_compress and opts.compression == "" {
    let name = opts.archive_path ?? ""
    opts.compression = compression_of(name)
    # Its name would promise a format that nothing here can write.
    if opts.mode == "create" and rx"\.(lz|lzo|Z|taZ)$".matches(name) {
      gnu.error(f"{name}: no filter for this name; use .gz, .bz2, .xz, .zst or .lzma")
      exit 2
    }
  }
  opts
}

proc main(...argv: List[Str]) [fs, io, error, process, env, time] {
  let opts = parse_options(argv)
  if opts.help {
    gnu.help(USAGE)
    return
  }
  if opts.version {
    gnu.version("tar")
    return
  }
  match execute(opts) {
    Ok(_) => {}
    Err(failure) => {
      if let TarError.Invalid {message} = failure {
        gnu.error(message)
      } else {
        gnu.error(gnu.strerror(failure))
      }

      exit 1
    }
  }
}
