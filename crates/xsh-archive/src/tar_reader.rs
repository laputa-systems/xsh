use crate::budget::Budget;
use crate::cursor::{
    BodyState, Counted, Cursor, Entry, Finish, SequentialBody, UnsupportedPayload, discard, read_exact_or_truncated,
    read_up_to,
};
use crate::entry::{EntryKind, EntryMeta};
use crate::error::{Error, Result};
use std::io::{self, Read};
use std::sync::Arc;
use tar::{EntryType, GnuExtSparseHeader, GnuSparseHeader, Header, PaxExtensions};

const BLOCK: usize = 512;
const MAX_EXTENSION: u64 = 1 << 20;

struct TarMember {
    meta: EntryMeta,
    stored: u64,
    unsupported: Option<UnsupportedPayload>,
}

struct SparseInfo {
    logical: u64,
    stored: u64,
    unsupported_payload: &'static str,
}

pub(crate) struct TarCursor {
    reader: Counted<Box<dyn Read + Send>>,
    state: BodyState,
    budget: Arc<Budget>,
    ended: bool,
}

impl TarCursor {
    pub(crate) fn new(reader: Box<dyn Read + Send>, budget: Arc<Budget>) -> Self {
        Self {
            reader: Counted::new(reader),
            state: BodyState {
                remaining: 0,
                padding: 0,
            },
            budget,
            ended: false,
        }
    }

    fn skip_body(&mut self) -> Result<()> {
        let count = self.state.remaining.checked_add(self.state.padding)
            .ok_or_else(|| Error::corrupt("tar entry and padding size overflows"))?;
        self.state.remaining = 0;
        self.state.padding = 0;
        discard(&mut self.reader, count, &self.budget)
    }

    fn read_extension(&mut self, size: u64, what: &str) -> Result<Vec<u8>> {
        if size > MAX_EXTENSION {
            return Err(Error::limit(format!(
                "{what} declares {size} bytes, over the {MAX_EXTENSION} byte header limit"
            )));
        }
        self.budget.charge_index(size)?;
        let mut body = vec![0_u8; size as usize];
        read_exact_or_truncated(&mut self.reader, &mut body, what)?;
        discard(&mut self.reader, padding(size), &self.budget)?;
        Ok(body)
    }

    fn finish_trailer(&mut self) -> Result<()> {
        let mut scratch = [0_u8; 8192];
        loop {
            self.budget.checkpoint()?;
            let count = read_up_to(&mut self.reader, &mut scratch)?;
            if count == 0 {
                return Ok(());
            }
            if scratch[..count].iter().any(|byte| *byte != 0) {
                return Err(Error::corrupt("data follows the end-of-archive blocks")
                    .with_offset(self.reader.position()));
            }
        }
    }

    fn read_meta(&mut self, metadata_only: bool) -> Result<Option<TarMember>> {
        let mut long_name: Option<Vec<u8>> = None;
        let mut long_link: Option<Vec<u8>> = None;
        let mut pax: Option<Pax> = None;
        loop {
            self.budget.checkpoint()?;
            let mut block = [0_u8; BLOCK];
            let filled = read_up_to(&mut self.reader, &mut block)?;
            if filled == 0 {
                return Err(Error::truncated("archive has no end-of-archive blocks")
                    .with_offset(self.reader.position()));
            }
            if filled < BLOCK {
                return Err(Error::truncated("archive ended inside a header")
                    .with_offset(self.reader.position()));
            }
            if block.iter().all(|byte| *byte == 0) {
                if long_name.is_some() || long_link.is_some() || pax.is_some() {
                    return Err(Error::corrupt("extension header has no member to describe"));
                }
                self.finish_trailer()?;
                return Ok(None);
            }
            let header_offset = self.reader.position() - BLOCK as u64;
            let mut header = Header::new_old();
            header.as_mut_bytes().copy_from_slice(&block);
            verify_checksum(&header, &block).map_err(|error| error.with_offset(header_offset))?;
            let flag = header.entry_type();
            let size = header
                .entry_size()
                .map_err(|error| Error::corrupt(error.to_string()).with_offset(header_offset))?;
            if flag.is_gnu_longname() {
                let body = self.read_extension(size, "a GNU long name")?;
                if long_name.replace(until_nul(body)).is_some() {
                    return Err(Error::corrupt("two long names describe one member"));
                }
                continue;
            }
            if flag.is_gnu_longlink() {
                let body = self.read_extension(size, "a GNU long link")?;
                if long_link.replace(until_nul(body)).is_some() {
                    return Err(Error::corrupt("two long links describe one member"));
                }
                continue;
            }
            if flag.is_pax_local_extensions() {
                let body = self.read_extension(size, "a pax header")?;
                if pax.replace(Pax::parse(&body)?).is_some() {
                    return Err(Error::corrupt("two pax headers describe one member"));
                }
                continue;
            }
            if flag.is_pax_global_extensions() {
                let total = size
                    .checked_add(padding(size))
                    .ok_or_else(|| Error::corrupt("pax global header size overflows"))?;
                discard(&mut self.reader, total, &self.budget)?;
                continue;
            }
            let mut pax = pax.unwrap_or_default();
            let stored = pax.size.unwrap_or(size);
            let sparse = self.sparse_sizes(&header, stored, &mut pax, metadata_only)
                .map_err(|error| error.with_offset(header_offset))?;
            let logical = sparse.as_ref().map(|info| info.logical);
            let stored = sparse.as_ref().map_or(stored, |info| info.stored);
            let unsupported = sparse.map(|info| UnsupportedPayload { message: info.unsupported_payload, offset: header_offset });
            let meta = meta_from(&header, stored, long_name, long_link, pax, logical, header_offset)?;
            return Ok(Some(TarMember { meta, stored, unsupported }));
        }
    }

    // A sparse member carries logical metadata and a separate stored body
    // size. Even a skipped member needs a valid map to advance safely.
    fn sparse_sizes(
        &mut self, header: &Header, stored: u64, pax: &mut Pax, metadata_only: bool,
    ) -> Result<Option<SparseInfo>> {
        if header.entry_type().is_gnu_sparse() {
            if !metadata_only {
                self.budget.declare_entry_size(stored)?;
            }
            let logical = self.read_old_gnu_sparse(header, stored)?;
            return Ok(Some(SparseInfo {
                logical,
                stored,
                unsupported_payload: "reading old GNU sparse tar payloads is not supported",
            }));
        }
        let Some(sparse) = pax.sparse.as_mut() else { return Ok(None); };
        if !sparse.major_one || !sparse.minor_zero {
            return Err(Error::unsupported("only GNU sparse PAX 1.0 tar metadata is supported"));
        }
        if !header.entry_type().is_file() {
            return Err(Error::corrupt("GNU sparse PAX 1.0 member is not a file"));
        }
        let name = sparse.name.take()
            .ok_or_else(|| Error::corrupt("GNU sparse PAX 1.0 header is missing its original name"))?;
        let real_size = sparse.real_size.as_deref()
            .ok_or_else(|| Error::corrupt("GNU sparse PAX 1.0 header is missing its logical size"))?;
        let logical = parse_unsigned(real_size, "GNU sparse logical size")?;
        if !metadata_only {
            // The stored size includes the map prefix and is the bound that
            // applied when a PAX sparse member was skipped by the extractor.
            self.budget.declare_entry_size(stored)?;
        }
        let body = self.read_pax_sparse_map(stored, logical)?;
        pax.path = Some(name);
        Ok(Some(SparseInfo {
            logical,
            stored: body,
            unsupported_payload: "reading GNU sparse PAX 1.0 tar payloads is not supported",
        }))
    }

    fn read_old_gnu_sparse(&mut self, header: &Header, stored: u64) -> Result<u64> {
        let gnu = header.as_gnu()
            .ok_or_else(|| Error::corrupt("old GNU sparse member is missing its GNU header"))?;
        let logical = gnu.real_size().map_err(|error| Error::corrupt(error.to_string()))?;
        let mut map = SparseMap::new(logical);
        map.add_old_gnu(&gnu.sparse)?;
        let mut extended = gnu.is_extended();
        let mut map_bytes = 0;
        while extended {
            self.budget.checkpoint()?;
            map_bytes += BLOCK as u64;
            self.charge_sparse_header(map_bytes)?;
            let mut header = GnuExtSparseHeader::new();
            read_exact_or_truncated(&mut self.reader, header.as_mut_bytes(), "an old GNU sparse extension")?;
            map.add_old_gnu(&header.sparse)?;
            extended = header.is_extended();
        }
        map.check_stored(stored)?;
        Ok(logical)
    }

    fn read_pax_sparse_map(&mut self, stored: u64, logical: u64) -> Result<u64> {
        let mut map = SparseMap::new(logical);
        let mut map_bytes = 0;
        let mut extents_remaining = None;
        let mut offset = None;
        let mut number = None::<u64>;
        loop {
            self.budget.checkpoint()?;
            map_bytes += BLOCK as u64;
            if map_bytes > stored {
                return Err(Error::corrupt("GNU sparse PAX 1.0 map exceeds the stored member size"));
            }
            self.charge_sparse_header(map_bytes)?;
            let mut block = [0; BLOCK];
            read_exact_or_truncated(&mut self.reader, &mut block, "a GNU sparse PAX 1.0 map")?;
            for (index, &byte) in block.iter().enumerate() {
                if extents_remaining == Some(0) {
                    if block[index..].iter().any(|&padding| padding != 0) {
                        return Err(Error::corrupt("nonzero padding after GNU sparse PAX 1.0 map"));
                    }
                    break;
                }
                if byte == b'\n' {
                    let value = number.take()
                        .ok_or_else(|| Error::corrupt("empty number in GNU sparse PAX 1.0 map"))?;
                    match &mut extents_remaining {
                        None => extents_remaining = Some(value),
                        Some(remaining) => {
                            if let Some(start) = offset.take() {
                                map.add(start, value)?;
                                *remaining -= 1;
                            } else {
                                offset = Some(value);
                            }
                        }
                    }
                } else if byte.is_ascii_digit() {
                    number = Some(number.unwrap_or(0).checked_mul(10)
                        .and_then(|prefix| prefix.checked_add(u64::from(byte - b'0')))
                        .ok_or_else(|| Error::corrupt("number overflows in GNU sparse PAX 1.0 map"))?);
                } else {
                    return Err(Error::corrupt("invalid number in GNU sparse PAX 1.0 map"));
                }
            }
            if extents_remaining == Some(0) {
                let data = stored - map_bytes;
                map.check_stored(data)?;
                return Ok(data);
            }
        }
    }

    fn charge_sparse_header(&self, map_bytes: u64) -> Result<()> {
        if map_bytes > MAX_EXTENSION {
            return Err(Error::limit("GNU sparse tar map exceeds the header limit"));
        }
        self.budget.charge_index(BLOCK as u64)
    }

    fn advance(&mut self, metadata_only: bool) -> Result<Option<TarMember>> {
        self.skip_body()?;
        if self.ended {
            return Ok(None);
        }
        let Some(member) = self.read_meta(metadata_only)? else {
            self.ended = true;
            return Ok(None);
        };
        self.budget.count_entry()?;
        self.budget.charge_index(member.meta.index_bytes())?;
        if metadata_only || member.unsupported.is_none() {
            self.budget.declare_entry_size(member.meta.size.unwrap_or(0))?;
        }
        self.state.remaining = member.stored;
        self.state.padding = padding(member.stored);
        Ok(Some(member))
    }
}

impl Cursor for TarCursor {
    fn next_entry(&mut self) -> Result<Option<Entry<'_>>> {
        let Some(TarMember { meta, unsupported, .. }) = self.advance(false)? else { return Ok(None); };
        if let Some(reason) = unsupported {
            // The advertised logical body is unavailable; the cursor still
            // owns the stored bytes so advancing can skip them safely.
            return Ok(Some(Entry::unsupported(meta, reason)));
        }
        Ok(Some(Entry::new(
            meta,
            SequentialBody {
                reader: &mut self.reader,
                state: &mut self.state,
                budget: &self.budget,
                delivered: 0,
            },
        )))
    }

    fn next_meta(&mut self) -> Result<Option<EntryMeta>> {
        Ok(self.advance(true)?.map(|member| member.meta))
    }

    fn finish(&mut self) -> Result<Finish> {
        Ok(Finish {
            structure_complete: self.ended,
            checksum_verified: self.ended,
        })
    }
}

fn padding(size: u64) -> u64 {
    (BLOCK as u64 - size % BLOCK as u64) % BLOCK as u64
}

fn until_nul(mut bytes: Vec<u8>) -> Vec<u8> {
    if let Some(end) = bytes.iter().position(|byte| *byte == 0) {
        bytes.truncate(end);
    }
    bytes
}

fn verify_checksum(header: &Header, block: &[u8; BLOCK]) -> Result<()> {
    let stored = header
        .cksum()
        .map_err(|error| Error::from_read(&error).with_context("header checksum field"))?;
    let computed = block[..148]
        .iter()
        .chain(&block[156..])
        .map(|byte| u32::from(*byte))
        .sum::<u32>()
        + 8 * 32;
    if stored == computed {
        Ok(())
    } else {
        Err(Error::corrupt("header checksum mismatch"))
    }
}

// Validating the map needs no extent allocation for inventory. Stored
// lengths still agree with the wire, and logical ranges cannot overlap.
struct SparseMap {
    logical: u64,
    end: u64,
    data: u64,
}

impl SparseMap {
    const fn new(logical: u64) -> Self {
        Self { logical, end: 0, data: 0 }
    }

    fn add(&mut self, offset: u64, length: u64) -> Result<()> {
        if offset < self.end {
            return Err(Error::corrupt("GNU sparse tar extents overlap or are out of order"));
        }
        self.end = offset.checked_add(length).filter(|end| *end <= self.logical)
            .ok_or_else(|| Error::corrupt("GNU sparse tar extent exceeds the logical size"))?;
        self.data = self.data.checked_add(length)
            .ok_or_else(|| Error::corrupt("GNU sparse tar extent sizes overflow"))?;
        Ok(())
    }

    fn add_old_gnu(&mut self, parts: &[GnuSparseHeader]) -> Result<()> {
        let read = |error: io::Error| Error::corrupt(error.to_string());
        for part in parts.iter().filter(|part| !part.is_empty()) {
            let length = part.length().map_err(read)?;
            if length != 0 && self.data % BLOCK as u64 != 0 {
                return Err(Error::corrupt("old GNU sparse tar extent is not block-aligned"));
            }
            self.add(part.offset().map_err(read)?, length)?;
        }
        Ok(())
    }

    fn check_stored(&self, stored: u64) -> Result<()> {
        if self.data != stored {
            return Err(Error::corrupt("GNU sparse tar extents do not match the stored member size"));
        }
        Ok(())
    }
}

#[derive(Default)]
struct Pax {
    path: Option<Vec<u8>>,
    link: Option<Vec<u8>>,
    size: Option<u64>,
    uid: Option<u64>,
    gid: Option<u64>,
    mtime: Option<i64>,
    sparse: Option<PaxSparse>,
}

#[derive(Default)]
struct PaxSparse {
    major_one: bool,
    minor_zero: bool,
    name: Option<Vec<u8>>,
    real_size: Option<Vec<u8>>,
}

impl Pax {
    fn parse(body: &[u8]) -> Result<Self> {
        let mut pax = Self::default();
        for extension in PaxExtensions::new(body) {
            let extension = extension
                .map_err(|error| Error::from_read(&error).with_context("pax header"))?;
            let Ok(key) = extension.key() else { continue };
            let value = extension.value_bytes();
            match key {
                "path" => pax.path = Some(value.to_vec()),
                "linkpath" => pax.link = Some(value.to_vec()),
                "size" => pax.size = Some(parse_unsigned(value, "size")?),
                "uid" => pax.uid = Some(parse_unsigned(value, "uid")?),
                "gid" => pax.gid = Some(parse_unsigned(value, "gid")?),
                "mtime" => pax.mtime = Some(parse_seconds(value)?),
                _ if key.starts_with("GNU.sparse.") => {
                    let sparse = pax.sparse.get_or_insert_with(PaxSparse::default);
                    match key {
                        "GNU.sparse.major" => sparse.major_one = value == b"1",
                        "GNU.sparse.minor" => sparse.minor_zero = value == b"0",
                        "GNU.sparse.name" => sparse.name = Some(value.to_vec()),
                        "GNU.sparse.realsize" => sparse.real_size = Some(value.to_vec()),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        Ok(pax)
    }
}

fn parse_unsigned(value: &[u8], what: &str) -> Result<u64> {
    std::str::from_utf8(value)
        .ok()
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| Error::corrupt(format!("pax {what} is not a number")))
}

fn parse_seconds(value: &[u8]) -> Result<i64> {
    let text = std::str::from_utf8(value)
        .map_err(|_| Error::corrupt("pax mtime is not a number"))?;
    let whole = text.split('.').next().unwrap_or("");
    whole
        .parse()
        .map_err(|_| Error::corrupt("pax mtime is not a number"))
}

fn kind_of(flag: EntryType, name: &[u8]) -> EntryKind {
    if flag.is_dir() {
        EntryKind::Directory
    } else if flag.is_file() || flag.is_contiguous() {
        if name.ends_with(b"/") {
            EntryKind::Directory
        } else {
            EntryKind::File
        }
    } else if flag.is_symlink() {
        EntryKind::Symlink
    } else if flag.is_hard_link() {
        EntryKind::Hardlink
    } else if flag.is_fifo() {
        EntryKind::Fifo
    } else if flag.is_character_special() {
        EntryKind::CharDevice
    } else if flag.is_block_special() {
        EntryKind::BlockDevice
    } else {
        EntryKind::Other
    }
}

fn meta_from(
    header: &Header,
    header_size: u64,
    long_name: Option<Vec<u8>>,
    long_link: Option<Vec<u8>>,
    pax: Pax,
    logical_sparse_size: Option<u64>,
    offset: u64,
) -> Result<EntryMeta> {
    let read = |error: io::Error| Error::corrupt(error.to_string()).with_offset(offset);
    let name = pax
        .path
        .or(long_name)
        .unwrap_or_else(|| header.path_bytes().into_owned());
    if name.is_empty() {
        return Err(Error::corrupt("member has an empty name").with_offset(offset));
    }
    let kind = if logical_sparse_size.is_some() {
        EntryKind::File
    } else {
        kind_of(header.entry_type(), &name)
    };
    let mut meta = EntryMeta::new(name, kind);
    meta.size = Some(logical_sparse_size.unwrap_or(header_size));
    let old = header.as_old();
    meta.mode = optional(header.mode(), &old.mode).map_err(read)?.and_then(|mode| u32::try_from(mode).ok());
    meta.modified = match pax.mtime {
        Some(seconds) => Some(seconds),
        None => optional(header.mtime(), &old.mtime)
            .map_err(read)?
            .map(|seconds| i64::try_from(seconds).unwrap_or(i64::MAX)),
    };
    meta.uid = match pax.uid {
        Some(uid) => u32::try_from(uid).ok(),
        None => optional(header.uid(), &old.uid).map_err(read)?.and_then(|uid| u32::try_from(uid).ok()),
    };
    meta.gid = match pax.gid {
        Some(gid) => u32::try_from(gid).ok(),
        None => optional(header.gid(), &old.gid).map_err(read)?.and_then(|gid| u32::try_from(gid).ok()),
    };
    if matches!(kind, EntryKind::Symlink | EntryKind::Hardlink) {
        meta.link = pax
            .link
            .or(long_link)
            .or_else(|| header.link_name_bytes().map(std::borrow::Cow::into_owned));
    }
    if matches!(kind, EntryKind::CharDevice | EntryKind::BlockDevice) {
        let major = header.device_major().map_err(read)?;
        let minor = header.device_minor().map_err(read)?;
        meta.device = major.zip(minor);
    }
    Ok(meta)
}

fn optional<T: Into<u64>>(parsed: io::Result<T>, field: &[u8]) -> io::Result<Option<u64>> {
    match parsed {
        Ok(value) => Ok(Some(value.into())),
        Err(_) if field.iter().all(|byte| matches!(byte, 0 | b' ')) => Ok(None),
        Err(error) => Err(error),
    }
}
