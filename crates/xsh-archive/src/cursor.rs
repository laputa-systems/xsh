use crate::budget::Budget;
use crate::entry::EntryMeta;
use crate::error::{Error, Result};
use crate::sparse::SparseBody;
use std::fs::File;
use std::io::{self, Read};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Completion(u8);

impl Completion {
    pub const INSPECTED: Self = Self(1);
    pub const PAYLOAD_CONSUMED: Self = Self(2);
    pub const CHECKSUM_VERIFIED: Self = Self(4);
    pub const STRUCTURE_COMPLETE: Self = Self(8);
    pub const OUTER_COMPLETE: Self = Self(16);

    pub const fn none() -> Self {
        Self(0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Finish {
    pub structure_complete: bool,
    pub checksum_verified: bool,
}

enum EntryBody<'a> {
    Reader(Box<dyn Read + 'a>),
    Sparse(Box<SparseBody<'a>>),
}

pub struct Entry<'a> {
    meta: EntryMeta,
    body: EntryBody<'a>,
}

impl<'a> Entry<'a> {
    pub fn new(meta: EntryMeta, body: impl Read + 'a) -> Self {
        Self {
            meta,
            body: EntryBody::Reader(Box::new(body)),
        }
    }

    pub(crate) fn sparse(meta: EntryMeta, body: SparseBody<'a>) -> Self {
        Self { meta, body: EntryBody::Sparse(Box::new(body)) }
    }

    pub(crate) fn write_sparse_to(
        &mut self,
        file: &mut File,
        buffer: &mut [u8],
        stage_budget: &Budget,
    ) -> Result<Option<u64>> {
        match &mut self.body {
            EntryBody::Reader(_) => Ok(None),
            EntryBody::Sparse(body) => body.write_to(file, buffer, stage_budget).map(Some),
        }
    }

    pub fn empty(meta: EntryMeta) -> Self {
        Self::new(meta, io::empty())
    }

    pub const fn meta(&self) -> &EntryMeta {
        &self.meta
    }
}

impl Read for Entry<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match &mut self.body {
            EntryBody::Reader(reader) => reader.read(buffer),
            EntryBody::Sparse(body) => match body.read(buffer) {
                Err(error) if error.kind() != io::ErrorKind::Interrupted => {
                    Err(Error::from_read(&error).with_entry(&self.meta.name).into())
                }
                result => result,
            },
        }
    }
}

pub trait Cursor: Send {
    fn next_entry(&mut self) -> Result<Option<Entry<'_>>>;

    fn next_meta(&mut self) -> Result<Option<EntryMeta>> {
        Ok(self.next_entry()?.map(|entry| entry.meta))
    }

    fn finish(&mut self) -> Result<Finish>;
}

pub(crate) struct Counted<R> {
    inner: R,
    position: u64,
}

impl<R> Counted<R> {
    pub(crate) const fn new(inner: R) -> Self {
        Self { inner, position: 0 }
    }

    pub(crate) const fn position(&self) -> u64 {
        self.position
    }
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        self.position += count as u64;
        Ok(count)
    }
}

pub(crate) fn read_up_to<R: Read>(reader: &mut R, buffer: &mut [u8]) -> Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match reader.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(count) => filled += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(Error::from_read(&error)),
        }
    }
    Ok(filled)
}

pub(crate) fn read_exact_or_truncated<R: Read>(
    reader: &mut R,
    buffer: &mut [u8],
    what: &str,
) -> Result<()> {
    if read_up_to(reader, buffer)? == buffer.len() {
        Ok(())
    } else {
        Err(Error::truncated(format!("archive ended inside {what}")))
    }
}

pub(crate) fn discard<R: Read>(reader: &mut R, mut count: u64, budget: &Budget) -> Result<()> {
    let mut scratch = [0_u8; 8192];
    while count > 0 {
        budget.checkpoint()?;
        let want = usize::try_from(count.min(scratch.len() as u64)).unwrap_or(scratch.len());
        let read = read_up_to(reader, &mut scratch[..want])?;
        if read == 0 {
            return Err(Error::truncated("archive ended inside an entry body"));
        }
        count -= read as u64;
    }
    Ok(())
}

pub(crate) struct BodyState {
    pub(crate) remaining: u64,
    pub(crate) padding: u64,
}

pub(crate) struct SequentialBody<'a, R> {
    pub(crate) reader: &'a mut R,
    pub(crate) state: &'a mut BodyState,
    pub(crate) budget: &'a Arc<Budget>,
    pub(crate) delivered: u64,
}

impl<R: Read> Read for SequentialBody<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.state.remaining == 0 || buffer.is_empty() {
            return Ok(0);
        }
        self.budget.checkpoint()?;
        let want = usize::try_from(self.state.remaining.min(buffer.len() as u64))
            .unwrap_or(buffer.len());
        let count = self.reader.read(&mut buffer[..want])?;
        if count == 0 {
            return Err(Error::truncated("archive ended inside an entry body").into());
        }
        self.state.remaining -= count as u64;
        self.delivered += count as u64;
        Ok(count)
    }
}
