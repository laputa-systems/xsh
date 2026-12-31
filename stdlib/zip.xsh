##! Typed reads of single-disk ZIP central directories from an in-memory archive.

## A central-directory record. Names and variable metadata retain their raw bytes.
export type Entry = {
  name: Bytes, extra: Bytes, comment: Bytes, version_made_by: Int, version_needed: Int,
  flags: Int, method: Int, modified_time: Int, modified_date: Int, crc32: Int,
  compressed_size: Int, uncompressed_size: Int, disk_start: Int,
  internal_attributes: Int, external_attributes: Int, local_header_offset: Int,
}

## A parsed central directory and its archive comment; offsets are absolute in the input.
export type Directory = {entries: List[Entry], offset: Int, size: Int, base_offset: Int, comment: Bytes, end_offset: Int}

## Invalid data or a ZIP feature outside the single-disk reader.
export error ZipError = Corrupt | Unsupported | Limit

const END_SIGNATURE = b"PK\x05\x06"
const CENTRAL_SIGNATURE = b"PK\x01\x02"
const ZIP64_LOCATOR = b"PK\x06\x07"
const ZIP64_END = b"PK\x06\x06"
const MAX_SEARCH = 1048576
const CLASSIC_16_MAX = 65535
const CLASSIC_32_MAX = 4294967295

pure u16(data: Bytes, at: Int) -> Result[Int, Error] {
  return Err(ZipError.Corrupt("truncated ZIP field")) when at < 0 or at + 2 > data.len()
  bytes.unpack_le(data, 2, offset: at)
}

pure u32(data: Bytes, at: Int) -> Result[Int, Error] {
  return Err(ZipError.Corrupt("truncated ZIP field")) when at < 0 or at + 4 > data.len()
  bytes.unpack_le(data, 4, offset: at)
}

pure u64(data: Bytes, at: Int) -> Result[Int, Error] {
  let low = u32(data, at)?
  let high = u32(data, at + 4)?
  return Err(ZipError.Unsupported("ZIP64 value exceeds Int range")) when high > 2147483647
  Ok(high * 4294967296 + low)
}

pure signature_at(data: Bytes, at: Int, signature: Bytes) -> Bool {
  at >= 0 and at + signature.len() <= data.len() and data[at..at + signature.len()] == signature
}

pure end_offset(data: Bytes) -> Result[Int, Error] {
  var cursor = if data.len() > MAX_SEARCH { data.len() - MAX_SEARCH } else { 0 }
  var last = null
  var exact = null
  while cursor <= data.len() - 4 {
    if let position = data.find(END_SIGNATURE, start: cursor) {
      if position + 22 <= data.len() {
        let comment_size = u16(data, position + 20)?
        if position + 22 + comment_size <= data.len() {
          last = position
          if position + 22 + comment_size == data.len() {
            # A comment may itself contain a complete end record. Prefer the
            # enclosing directory when its entries abut the record, even after a stub.
            let count = u16(data, position + 10)?
            let size = u32(data, position + 12)?
            let offset = u32(data, position + 16)?
            if count > 0 and size >= 46 * count and offset + size <= position and signature_at(data, position - size, CENTRAL_SIGNATURE) {
              return Ok(position)
            }
            if exact == null { exact = position }
          }
        }
      }
      cursor = position + 1
    } else {
      break
    }
  }
  if let position = exact { return Ok(position) }
  if let position = last { return Ok(position) }
  Err(ZipError.Corrupt("ZIP end record not found"))
}

pure zip64_extra(extra: Bytes, uncompressed: Int, compressed: Int, local: Int, disk: Int) -> Result[List[Int], Error] {
  var values = [uncompressed, compressed, local, disk]
  var at = 0
  var seen = false
  while at < extra.len() {
    return Err(ZipError.Corrupt("truncated ZIP extra field")) when at + 4 > extra.len()
    let id = u16(extra, at)?
    let size = u16(extra, at + 2)?
    let limit = at + 4 + size
    if limit > extra.len() { return Err(ZipError.Corrupt("truncated ZIP extra field payload")) }
    if id == 1 {
      return Err(ZipError.Corrupt("duplicate ZIP64 extra field")) when seen
      seen = true
      var cursor = at + 4
      if uncompressed == CLASSIC_32_MAX {
        if cursor + 8 > limit { return Err(ZipError.Corrupt("truncated ZIP64 uncompressed size")) }
        values[0] = u64(extra, cursor)?
        cursor += 8
      }
      if compressed == CLASSIC_32_MAX {
        return Err(ZipError.Corrupt("truncated ZIP64 compressed size")) when cursor + 8 > limit
        values[1] = u64(extra, cursor)?
        cursor += 8
      }
      if local == CLASSIC_32_MAX {
        return Err(ZipError.Corrupt("truncated ZIP64 local offset")) when cursor + 8 > limit
        values[2] = u64(extra, cursor)?
        cursor += 8
      }
      if disk == CLASSIC_16_MAX {
        return Err(ZipError.Corrupt("truncated ZIP64 disk number")) when cursor + 4 > limit
        values[3] = u32(extra, cursor)?
      }
    }
    at = limit
  }
  if !seen and (uncompressed == CLASSIC_32_MAX or compressed == CLASSIC_32_MAX or local == CLASSIC_32_MAX or disk == CLASSIC_16_MAX) {
    return Err(ZipError.Corrupt("missing ZIP64 extra field"))
  }
  Ok(values)
}

pure entry(data: Bytes, at: Int, end: Int, base: Int) -> Result[Entry, Error] {
  if at < 0 or at + 46 > end or !signature_at(data, at, CENTRAL_SIGNATURE) {
    return Err(ZipError.Corrupt("invalid ZIP central directory entry"))
  }
  let name_size = u16(data, at + 28)?
  let extra_size = u16(data, at + 30)?
  let comment_size = u16(data, at + 32)?
  let total = 46 + name_size + extra_size + comment_size
  if name_size == 0 or at + total > end { return Err(ZipError.Corrupt("invalid ZIP central directory lengths")) }
  let compressed = u32(data, at + 20)?
  let uncompressed = u32(data, at + 24)?
  let disk = u16(data, at + 34)?
  let local = u32(data, at + 42)?
  let name_start = at + 46
  let extra_start = name_start + name_size
  let comment_start = extra_start + extra_size
  let extra = data[extra_start..comment_start]
  let values = zip64_extra(extra, uncompressed, compressed, local, disk)?
  if values[3] != 0 { return Err(ZipError.Unsupported("multi-disk ZIP entries are unsupported")) }
  if values[2] > 9223372036854775807 - base { return Err(ZipError.Unsupported("ZIP64 offset exceeds Int range")) }
  Ok(Entry(name: data[name_start..extra_start], extra:, comment: data[comment_start..at + total],
           version_made_by: u16(data, at + 4)?, version_needed: u16(data, at + 6)?, flags: u16(data, at + 8)?,
           method: u16(data, at + 10)?, modified_time: u16(data, at + 12)?, modified_date: u16(data, at + 14)?,
           crc32: u32(data, at + 16)?, compressed_size: values[1], uncompressed_size: values[0],
           disk_start: values[3], internal_attributes: u16(data, at + 36)?, external_attributes: u32(data, at + 38)?,
           local_header_offset: values[2] + base))
}

## Parse the complete single-disk ZIP directory. Member names are untrusted and no body,
## CRC, local header, extraction path, or compression method is verified here.
## Multi-disk archives and values exceeding Int fail with ZipError.Unsupported.
export pure directory(data: Bytes) -> Result[Directory, Error] {
  let end = end_offset(data)?
  let disk = u16(data, end + 4)?
  let central_disk = u16(data, end + 6)?
  let disk_entries = u16(data, end + 8)?
  var total_entries = u16(data, end + 10)?
  var size = u32(data, end + 12)?
  var declared = u32(data, end + 16)?
  let comment_size = u16(data, end + 20)?
  if end + 22 + comment_size > data.len() { return Err(ZipError.Corrupt("truncated ZIP archive comment")) }
  if disk != 0 or central_disk != 0 { return Err(ZipError.Unsupported("multi-disk ZIP archives are unsupported")) }
  let locator = end - 20
  let needs_zip64 = disk_entries == CLASSIC_16_MAX or total_entries == CLASSIC_16_MAX or size == CLASSIC_32_MAX or declared == CLASSIC_32_MAX
  var directory_end = end
  if signature_at(data, locator, ZIP64_LOCATOR) {
    let locator_disk = u32(data, locator + 4)?
    let record_at = u64(data, locator + 8)?
    let disks = u32(data, locator + 16)?
    if locator_disk != 0 or disks != 1 { return Err(ZipError.Unsupported("multi-disk ZIP64 archives are unsupported")) }
    if record_at > locator or locator - record_at < 56 or !signature_at(data, record_at, ZIP64_END) {
      return Err(ZipError.Corrupt("invalid ZIP64 end record locator"))
    }
    let record_size = u64(data, record_at + 4)?
    if record_size < 44 or record_size != locator - record_at - 12 { return Err(ZipError.Corrupt("invalid ZIP64 end record size")) }
    if u32(data, record_at + 16)? != 0 or u32(data, record_at + 20)? != 0 {
      return Err(ZipError.Unsupported("multi-disk ZIP64 archives are unsupported"))
    }
    let entries_disk64 = u64(data, record_at + 24)?
    let entries64 = u64(data, record_at + 32)?
    let size64 = u64(data, record_at + 40)?
    let offset64 = u64(data, record_at + 48)?
    if entries_disk64 != entries64 { return Err(ZipError.Corrupt("ZIP64 directory entry counts disagree")) }
    if (disk_entries != CLASSIC_16_MAX and disk_entries != entries_disk64) or
       (total_entries != CLASSIC_16_MAX and total_entries != entries64) or
       (size != CLASSIC_32_MAX and size != size64) or
       (declared != CLASSIC_32_MAX and declared != offset64) {
      return Err(ZipError.Corrupt("classic and ZIP64 directory fields disagree"))
    }
    total_entries = entries64
    size = size64
    declared = offset64
    directory_end = record_at
  } else {
    return Err(ZipError.Corrupt("missing ZIP64 end record locator")) when needs_zip64
    if disk_entries != total_entries { return Err(ZipError.Corrupt("ZIP directory entry counts disagree")) }
  }
  var offset = declared
  var base = 0
  if total_entries > 0 and !signature_at(data, offset, CENTRAL_SIGNATURE) and size <= directory_end {
    let inferred = directory_end - size
    if inferred >= declared and signature_at(data, inferred, CENTRAL_SIGNATURE) {
      offset = inferred
      base = inferred - declared
    }
  }
  if offset > directory_end or size > directory_end - offset { return Err(ZipError.Corrupt("ZIP directory lies outside the archive")) }
  let limit = offset + size
  if total_entries > size / 46 { return Err(ZipError.Corrupt("ZIP directory entry count exceeds size")) }
  var at = offset
  let entries = collect {
    for _ in range(total_entries) {
      let found = entry(data, at, limit, base)?
      yield found
      at += 46 + found.name.len() + found.extra.len() + found.comment.len()
    }
  }
  if at != limit { return Err(ZipError.Corrupt("ZIP directory size or entry count disagrees")) }
  Ok(Directory(entries:, offset:, size:, base_offset: base,
               comment: data[end + 22..end + 22 + comment_size], end_offset: end + 22 + comment_size))
}

## Read one stored member by central-directory index, without resolving its name
## on disk. Only unencrypted entries with inline sizes and CRC are supported.
export pure stored_member(data: Bytes, index: Int, max_bytes: Int) -> Result[Bytes, Error] {
  let catalog = directory(data)?
  if index < 0 or index >= catalog.entries.len() { return Err(ZipError.Limit("member index outside ZIP directory")) }
  let member = catalog.entries[index]
  if member.method != 0 or member.flags not in [0, 2048] {
    return Err(ZipError.Unsupported("expected a stored member with inline sizes"))
  }
  if member.uncompressed_size > max_bytes { return Err(ZipError.Limit("ZIP member exceeds byte budget")) }
  let at = member.local_header_offset
  var limit = catalog.offset
  for i in range(catalog.entries.len()) {
    continue when i == index
    let offset = catalog.entries[i].local_header_offset
    return Err(ZipError.Corrupt("duplicate local ZIP offset")) when offset == at
    if offset > at and offset < limit { limit = offset }
  }
  if at > limit - 30 or !signature_at(data, at, b"PK\x03\x04") {
    return Err(ZipError.Corrupt("invalid local ZIP header"))
  }
  let name = at + 30
  let extra = name + u16(data, at + 26)?
  let start = extra + u16(data, at + 28)?
  if start > limit or member.compressed_size > limit - start or data[name..extra] != member.name {
    return Err(ZipError.Corrupt("invalid local ZIP name or bounds"))
  }
  if u16(data, at + 6)? != member.flags or u16(data, at + 8)? != member.method or u32(data, at + 14)? != member.crc32 {
    return Err(ZipError.Corrupt("local ZIP header disagrees with directory"))
  }
  let sizes = zip64_extra(data[extra..start], u32(data, at + 22)?, u32(data, at + 18)?, 0, 0)?
  if sizes[0] != member.uncompressed_size or sizes[1] != member.compressed_size or sizes[0] != sizes[1] {
    return Err(ZipError.Corrupt("stored ZIP sizes disagree"))
  }
  let body = data[start..start + member.compressed_size]
  if hash.crc32(body) != member.crc32 { return Err(ZipError.Corrupt("ZIP member CRC mismatch")) }
  Ok(body)
}
