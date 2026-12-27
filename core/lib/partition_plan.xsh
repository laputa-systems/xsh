##! What `sfdisk` reads on its input, and where the partitions it asks for go.
##!
##! A line names a partition by fields: `start=2048, size=64M, type=c,
##! bootable`, or by their place: `2048,64M,c,*`. What a line leaves out is
##! filled in: the first free space on the next mebibyte, and all of that space.

## A partition as a table holds it, both ends counted.
export type Part = {
  index: Int,
  start: Int,
  end: Int,
  size: Int,
  type: Str,
  uuid: Str,
  name: Str,
  bootable: Bool,
  attrs: Str,
}

## A size or a start: `count` sectors, exact when they were given as sectors
## and `rounded` to the disk's grain when they were given in bytes. `sign` is
## `+` or `-` for a change to what is there, and `max` takes all there is.
export type Extent = {count: Int, rounded: Bool, sign: Str, max: Bool}

## One line of the input. What it leaves out is null.
export type Request = {
  index: Int?,
  start: Extent?,
  size: Extent?,
  type: Str?,
  uuid: Str?,
  name: Str?,
  bootable: Bool?,
  attrs: Str?,
}

## The sectors that partitions may use, where the first one goes unless told
## otherwise, and the grain they are laid out on.
export type Room = {label: Str, first: Int, start: Int, last: Int, grain: Int}

type Gap = {start: Int, end: Int}

# A letter, a name, the DOS code and the GPT identifier of the usual types.
const TYPE_NAMES = """
L linux 83 0fc63daf-8483-4772-8e79-3d69d8477de4
S swap 82 0657fd6d-a4ab-43c4-84e5-0933c84b4f4f
E extended 05 -
X linuxex 85 -
H home - 933ac7e1-2eb4-4f13-b844-0e14e2aef915
U uefi ef c12a7328-f81f-11d2-ba4b-00a0c93ec93b
R raid fd a19d880f-05fc-4d3b-a006-743f0f84911e
V lvm 8e e6d6d379-f507-44c2-a23c-238f2a3df928
"""

## The code or the identifier that `text` means in a table of kind `label`, or
## null for a type that such a table can't hold.
export pure partition_type(label: Str, text: Str) -> Str? {
  for line in TYPE_NAMES.lines() {
    let pieces = line.split(" ")
    continue when pieces.len() != 4 or text not in pieces[..2]
    let code = pieces[if label == "gpt" { 3 } else { 2 }]
    return if code == "-" { null } else { code }
  }
  if label == "gpt" {
    return if rx"^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$".matches(text) { text.lower() } else { null }
  }
  return null when !rx"^(0[xX])?[0-9a-fA-F]{1,2}$".matches(text)
  let digits = if text.lower().starts_with("0x") { text.byte_slice(2) } else { text }
  if digits.byte_len() == 1 { "0" + digits.lower() } else { digits.lower() }
}

pure factor(unit: Str) -> Int {
  let letter = unit.byte_slice(0, length: 1).upper()
  let base = if unit.byte_len() == 2 { 1000 } else { 1024 }
  var result = 1
  for step in "KMGTPE" {
    continue when step == ""
    result *= base
    return result when step == letter
  }
  1
}

## A start or a size: a count of sectors, `64M`, `1.5GiB` or `10MB`, `+` for
## all there is, or a change such as `+5M`.
export pure extent(text: Str, sector_size: Int) -> Result[Extent, Error] {
  return Ok({count: 0, rounded: false, sign: "", max: true}) when text == "+"
  let parts = rx"^([+-]?)([0-9]+)([.][0-9]+)?([KMGTPEkmgtpe](iB|B)?)?$".captures(text)
  return Err(error.failure(f"{text}: not a number of sectors or a size such as 64M")) when parts.is_empty()
  let sign = parts[1]
  let unit = parts[4]
  let whole = parts[2] as Int
  if unit == "" {
    return Err(error.failure(f"{text}: a number of sectors has no fraction")) when parts[3] != ""
    return Ok({count: whole, rounded: false, sign: sign, max: false})
  }
  let scale = factor(unit)
  let fraction = if parts[3] == "" { 0 } else { (("0" + parts[3]) as Float * scale.float()).round()? }
  let size = whole * scale + fraction
  Ok({count: (size + sector_size - 1) / sector_size, rounded: true, sign: sign, max: false})
}

# The fields of a line. They stand between commas, semicolons or blanks, and a
# blank on either side of a comma or after an equals sign says nothing.
pure fields(line: Str) -> Result[List[Str], Error] {
  var found = []
  var field = ""
  var quoted = false
  var blank = false
  for part in rx"""["]|[,;]|[ \t]+|[^",; \t]+""".find(line) {
    let text = part.text
    if text == "\"" {
      quoted = !quoted
      field += text
    } else if quoted {
      field += text
    } else if text in [",", ";"] {
      found += [field]
      field = ""
      blank = false
    } else if rx"^[ \t]".matches(text) {
      blank = field != "" and !field.ends_with("=")
    } else {
      if blank and !text.starts_with("=") {
        found += [field]
        field = ""
      }
      blank = false
      field += text
    }
  }
  return Err(error.failure("a quotation mark has no other end")) when quoted
  Ok([@found, field])
}

pure unquoted(text: Str) -> Str {
  if text.byte_len() >= 2 and text.starts_with("\"") and text.ends_with("\"") {
    text.byte_slice(1, length: text.byte_len() - 2).replace("\\\"", with: "\"").replace("\\\\", with: "\\")
  } else {
    text
  }
}

pure known_type(label: Str, text: Str) -> Result[Str, Error] {
  if let code = partition_type(label, text) {
    Ok(code)
  } else {
    Err(error.failure(f"{text}: not a partition type of a {label} table"))
  }
}

## Reads one partition line, without a node name in front.
export pure request(line: Str, label: Str, sector_size: Int, index: Int? = null) -> Result[Request, Error] {
  var result: Request = Request(
    index:,
    start: null,
    size: null,
    type: null,
    uuid: null,
    name: null,
    bootable: null,
    attrs: null,
  )
  let found = fields(line)?
  if ! (found |> any { |field| "=" in field or field == "bootable" }) {
    return Err(error.failure("too many fields")) when found.len() > 4 and (found[4..] |> any { |field| field != "" })
    for place, text in found {
      continue when text == ""
      if place == 0 {
        if text not in ["+", "-"] { result.start = extent(text, sector_size)? }
      } else if place == 1 {
        if text != "-" { result.size = extent(text, sector_size)? }
      } else if place == 2 {
        if text != "-" { result.type = known_type(label, unquoted(text))? }
      } else if place == 3 {
        return Err(error.failure(f"{text}: the boot mark is * or -")) when text not in ["*", "+", "-"]
        result.bootable = text != "-"
      }
    }
    return Ok(result)
  }
  var seen: Set[Str] = set.empty()
  for field in found {
    continue when field == ""
    let pieces = field.split("=", maxsplit: 1)
    let key = pieces[0].trim().lower()
    return Err(error.failure(f"duplicate partition field: {key}")) when key in seen
    seen = seen.add(key)
    if key == "bootable" and pieces.len() == 1 {
      result.bootable = true
      continue
    }
    return Err(error.failure(f"{field}: not a partition field")) when pieces.len() != 2
    let value = unquoted(pieces[1].trim())
    if key == "start" {
      if value not in ["", "+", "-"] { result.start = extent(value, sector_size)? }
    } else if key == "size" {
      if value not in ["", "-"] { result.size = extent(value, sector_size)? }
    } else if key in ["type", "id"] {
      result.type = known_type(label, value)?
    } else if key == "uuid" {
      result.uuid = value
    } else if key == "name" {
      result.name = value
    } else if key == "attrs" {
      result.attrs = value
    } else {
      return Err(error.failure(f"{key}: not a partition field"))
    }
  }
  Ok(result)
}

## A partition's number on a command line, or null.
export pure partition_number(text: Str) -> Int? {
  if rx"^[1-9][0-9]{0,2}$".matches(text) { text.parse_int() ?? null } else { null }
}

## A change of one field to `value`, which is not read as a line of input.
export pure one_field(key: Str, value: Str, label: Str) -> Result[Request, Error] {
  let nothing: Request = Request(
    index: null,
    start: null,
    size: null,
    type: null,
    uuid: null,
    name: null,
    bootable: null,
    attrs: null,
  )
  match key {
    "type" => Ok({...nothing, type: known_type(label, value)?})
    "uuid" => Ok({...nothing, uuid: value})
    "name" => Ok({...nothing, name: value})
    else => Ok({...nothing, attrs: value})
  }
}

# The free ranges of a disk, lowest first, each from a sector on the grain.
pure gaps(room: Room, parts: List[Part]) -> List[Gap] {
  var found: List[Gap] = []
  var next = room.start
  for part in (parts |> sort-by .start |> collect()) + [{index: 0, start: room.last + 1, end: room.last + 1, size: 1, type: "", uuid: "", name: "", bootable: false, attrs: ""}] {
    let start = (next + room.grain - 1) / room.grain * room.grain
    # The first partition of a small disk begins where the usable range does.
    let begin = if room.grain == 1 { next } else { start }
    if begin < part.start { found += [{start: begin, end: part.start - 1}] }
    next = if part.end + 1 > next { part.end + 1 } else { next }
  }
  found
}

# The last sector that a partition from `start` can have.
pure limit(room: Room, parts: List[Part], start: Int) -> Int {
  var last = room.last
  for part in parts {
    if part.start > start and part.start - 1 < last { last = part.start - 1 }
  }
  last
}

# All the space up to `last`; a GPT ends on the grain as well.
pure whole_space(room: Room, start: Int, last: Int) -> Int {
  return last - start + 1 when room.label != "gpt" or room.grain == 1
  let end = (last + 1) / room.grain * room.grain
  if end > start { end - start } else { last - start + 1 }
}

# A size in bytes ends on the grain that is nearest, as far as there is space.
pure rounded_size(room: Room, start: Int, last: Int, wanted: Extent) -> Int {
  return wanted.count when !wanted.rounded or wanted.count < room.grain
  let end = (start + wanted.count + room.grain / 2) / room.grain * room.grain
  if end - 1 > last and start + wanted.count - 1 <= last { last - start + 1 } else { end - start }
}

pure free_index(parts: List[Part]) -> Int {
  var index = 1
  while parts |> any { |part| part.index == index } { index += 1 }
  index
}

## Puts a new partition beside `parts`. A DOS table takes the first space that
## is large enough and a GPT the largest, as `sfdisk` does.
export pure placed(room: Room, parts: List[Part], wanted: Request) -> Result[Part, Error] {
  let index = wanted.index ?? free_index(parts)
  return Err(error.failure(f"partition {index} is given twice")) when parts |> any { |part| part.index == index }
  let size = wanted.size ?? {count: 0, rounded: false, sign: "", max: true}
  return Err(error.failure("a size below nothing needs a partition to take it from")) when size.sign == "-"
  return Err(error.failure("a partition needs at least one sector")) when !size.max and size.count == 0
  var start = 0
  if let given = wanted.start {
    return Err(error.failure("a start is a place on the disk, not a change")) when given.sign != ""
    start = given.count
    for part in parts {
      return Err(error.failure(f"partition {index} would overlap partition {part.index}")) when start >= part.start and start <= part.end
    }
  } else {
    var best: Gap? = null
    for gap in gaps(room, parts) {
      continue when !size.max and gap.end - gap.start + 1 < size.count
      if let known = best {
        if room.label == "gpt" and gap.end - gap.start > known.end - known.start { best = gap }
      } else {
        best = gap
      }
    }
    guard let gap = best else { return Err(error.failure(f"no free space for partition {index}")) }
    start = gap.start
  }
  return Err(error.failure(f"partition {index} would begin outside the usable sectors {room.first} to {room.last}")) when start < room.first or start > room.last
  let last = limit(room, parts, start)
  let length = if size.max { whole_space(room, start, last) } else { rounded_size(room, start, last, size) }
  if start + length - 1 > last {
    return Err(error.failure(if last == room.last { f"partition {index} would end behind the last usable sector, {last}" } else { f"partition {index} would overlap the one at sector {last + 1}" }))
  }
  let kind = wanted.type ?? partition_type(room.label, "L") ?? ""
  Ok({
    index: index,
    start: start,
    end: start + length - 1,
    size: length,
    type: kind,
    uuid: wanted.uuid ?? "",
    name: wanted.name ?? "",
    bootable: wanted.bootable ?? false,
    attrs: wanted.attrs ?? "",
  })
}

## Changes the partition `old`; what the line leaves out stays as it is, and
## `+` for the size takes the free space behind it.
export pure changed(room: Room, parts: List[Part], old: Part, wanted: Request) -> Result[Part, Error] {
  let others = [part for part in parts if part.index != old.index]
  let start = if let given = wanted.start {
    if given.sign == "+" {
      old.start + given.count
    } else if given.sign == "-" {
      old.start - given.count
    } else {
      given.count
    }
  } else {
    old.start
  }
  for part in others {
    return Err(error.failure(f"partition {old.index} would overlap partition {part.index}")) when start >= part.start and start <= part.end
  }
  return Err(error.failure(f"partition {old.index} would begin outside the usable sectors {room.first} to {room.last}")) when start < room.first or start > room.last
  let last = limit(room, others, start)
  let length = if let size = wanted.size {
    if size.max {
      # To the last sector, on the grain or not: growing must never shrink.
      last - start + 1
    } else if size.sign == "" {
      rounded_size(room, start, last, size)
    } else {
      let count = if size.sign == "+" { old.size + size.count } else { old.size - size.count }
      rounded_size(room, start, last, {count: count, rounded: size.rounded, sign: "", max: false})
    }
  } else {
    old.size
  }
  return Err(error.failure(f"partition {old.index} needs at least one sector")) when length <= 0
  if start + length - 1 > last {
    return Err(error.failure(if last == room.last { f"partition {old.index} would end behind the last usable sector, {last}" } else { f"partition {old.index} would overlap the one at sector {last + 1}" }))
  }
  Ok({
    index: old.index,
    start: start,
    end: start + length - 1,
    size: length,
    type: wanted.type ?? old.type,
    uuid: wanted.uuid ?? old.uuid,
    name: wanted.name ?? old.name,
    bootable: wanted.bootable ?? old.bootable,
    attrs: wanted.attrs ?? old.attrs,
  })
}

## The bits of a GPT partition that `RequiredPartition LegacyBIOSBootable
## GUID:63` names, as the numbers of those bits.
export pure attribute_bits(text: Str) -> Result[List[Int], Error] {
  let bits: List[Int] = collect {
    for word in text.replace(",", with: " ").words() {
      let digits = match word {
        "RequiredPartition" => "0",
        "NoBlockIOProtocol" => "1",
        "LegacyBIOSBootable" => "2",
        else => if word.starts_with("GUID:") { word.byte_slice(5) } else { word },
      }
      let bit = if rx"^[0-9]{1,2}$".matches(digits) { digits as Int } else { -1 }
      return Err(error.failure(f"{word}: not an attribute of a GPT partition")) when bit < 0 or bit > 63 or (bit > 2 and bit < 48)
      yield bit
    }
  }
  Ok(bits)
}
