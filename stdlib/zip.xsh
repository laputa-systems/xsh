##! Typed reads of classic ZIP central directories from an in-memory archive.

## A central-directory record. Names and variable metadata retain their raw bytes.
export type Entry = {
  name: Bytes, extra: Bytes, comment: Bytes, version_made_by: Int, version_needed: Int,
  flags: Int, method: Int, modified_time: Int, modified_date: Int, crc32: Int,
  compressed_size: Int, uncompressed_size: Int, disk_start: Int,
  internal_attributes: Int, external_attributes: Int, local_header_offset: Int,
}

## A parsed central directory and its archive comment; offsets are absolute in the input.
export type Directory = {entries: List[Entry], offset: Int, size: Int, base_offset: Int, comment: Bytes, end_offset: Int}

## Invalid data or a ZIP feature outside the classic single-disk reader.
export error ZipError = Corrupt | Unsupported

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

pure check_extra(extra: Bytes) -> Result[Unit, Error] {
  var at = 0
  while at < extra.len() {
    return Err(ZipError.Corrupt("truncated ZIP extra field")) when at + 4 > extra.len()
    let id = u16(extra, at)?
    let size = u16(extra, at + 2)?
    if at + 4 + size > extra.len() { return Err(ZipError.Corrupt("truncated ZIP extra field payload")) }
    return Err(ZipError.Unsupported("ZIP64 extra fields are unsupported")) when id == 1
    at += 4 + size
  }
  Ok()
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
  if compressed == CLASSIC_32_MAX or uncompressed == CLASSIC_32_MAX or local == CLASSIC_32_MAX or disk == CLASSIC_16_MAX {
    return Err(ZipError.Unsupported("ZIP64 entries are unsupported"))
  }
  if disk != 0 { return Err(ZipError.Unsupported("multi-disk ZIP entries are unsupported")) }
  let name_start = at + 46
  let extra_start = name_start + name_size
  let comment_start = extra_start + extra_size
  let extra = data[extra_start..comment_start]
  check_extra(extra)
  Ok(Entry(name: data[name_start..extra_start], extra:, comment: data[comment_start..at + total],
           version_made_by: u16(data, at + 4)?, version_needed: u16(data, at + 6)?, flags: u16(data, at + 8)?,
           method: u16(data, at + 10)?, modified_time: u16(data, at + 12)?, modified_date: u16(data, at + 14)?,
           crc32: u32(data, at + 16)?, compressed_size: compressed, uncompressed_size: uncompressed,
           disk_start: disk, internal_attributes: u16(data, at + 36)?, external_attributes: u32(data, at + 38)?,
           local_header_offset: local + base))
}

## Parse the complete classic ZIP directory. Member names are untrusted and no body,
## CRC, local header, extraction path, or compression method is verified here.
## ZIP64 and multi-disk archives fail with ZipError.Unsupported.
export pure directory(data: Bytes) -> Result[Directory, Error] {
  let end = end_offset(data)?
  let disk = u16(data, end + 4)?
  let central_disk = u16(data, end + 6)?
  let disk_entries = u16(data, end + 8)?
  let total_entries = u16(data, end + 10)?
  let size = u32(data, end + 12)?
  let declared = u32(data, end + 16)?
  let comment_size = u16(data, end + 20)?
  if end + 22 + comment_size > data.len() { return Err(ZipError.Corrupt("truncated ZIP archive comment")) }
  if disk == CLASSIC_16_MAX or central_disk == CLASSIC_16_MAX or disk_entries == CLASSIC_16_MAX or total_entries == CLASSIC_16_MAX or size == CLASSIC_32_MAX or declared == CLASSIC_32_MAX {
    return Err(ZipError.Unsupported("ZIP64 archives are unsupported"))
  }
  if disk != 0 or central_disk != 0 { return Err(ZipError.Unsupported("multi-disk ZIP archives are unsupported")) }
  if disk_entries != total_entries { return Err(ZipError.Corrupt("ZIP directory entry counts disagree")) }
  let locator = end - 20
  if signature_at(data, locator, ZIP64_LOCATOR) {
    let zip64_at = u32(data, locator + 8)?
    let zip64_hi = u32(data, locator + 12)?
    if zip64_hi != 0 or signature_at(data, zip64_at, ZIP64_END) {
      return Err(ZipError.Unsupported("ZIP64 archives are unsupported"))
    }
  }
  var offset = declared
  var base = 0
  if total_entries > 0 and !signature_at(data, offset, CENTRAL_SIGNATURE) and size <= end {
    let inferred = end - size
    if inferred >= declared and signature_at(data, inferred, CENTRAL_SIGNATURE) {
      offset = inferred
      base = inferred - declared
    }
  }
  if offset > end or size > end - offset { return Err(ZipError.Corrupt("ZIP directory lies outside the archive")) }
  let limit = offset + size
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
