use crate::budget::Budget;
use crate::cursor::{Counted, SequentialBody};
use crate::error::{Error, Result};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::sync::Arc;

pub(crate) const MAX_SPARSE_HEADER: u64 = 1 << 20;
// PAX requires at least four wire bytes per pair, and an old GNU pair
// takes 24 bytes. Actual maps also carry headers, terminators and padding.
const MAX_EXTENTS: usize = (MAX_SPARSE_HEADER / 4) as usize;

pub(crate) struct SparseExtents {
    extents: Vec<Range<u64>>,
    budget: Arc<Budget>,
    charged: u64,
}

impl SparseExtents {
    pub(crate) fn new(budget: &Arc<Budget>) -> Self {
        Self { extents: Vec::new(), budget: Arc::clone(budget), charged: 0 }
    }

    pub(crate) fn push(&mut self, extent: Range<u64>) -> Result<()> {
        let capacity = self.extents.capacity();
        if self.extents.len() >= MAX_EXTENTS {
            return Err(Error::limit("GNU sparse tar map has too many extents"));
        }
        if self.extents.len() == capacity {
            let target = (capacity * 2).clamp(4, MAX_EXTENTS);
            let bytes = (target * size_of::<Range<u64>>()) as u64;
            // These are transient normalized extents, distinct from the
            // wire metadata charge. Reserve both capacities through growth.
            // A rejected charge stays recorded by Budget; never refund a
            // reservation we did not acquire.
            self.budget.charge_index(bytes)?;
            let previous = self.charged;
            self.charged += bytes;
            self.extents.try_reserve_exact(target - capacity)
                .map_err(|_| Error::limit("unable to allocate GNU sparse tar extent map"))?;
            if previous != 0 {
                self.budget.release_index(previous);
                self.charged -= previous;
            }
        }
        self.extents.push(extent);
        Ok(())
    }
}

impl Drop for SparseExtents {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.extents));
        if self.charged != 0 {
            self.budget.release_index(self.charged);
        }
    }
}

pub(crate) struct SparseBody<'a> {
    physical: SequentialBody<'a, Counted<Box<dyn Read + Send>>>,
    extents: SparseExtents,
    logical: u64,
    position: u64,
    extent_index: usize,
}

enum Segment {
    Hole(u64),
    Data(u64),
}

impl<'a> SparseBody<'a> {
    pub(crate) fn new(
        physical: SequentialBody<'a, Counted<Box<dyn Read + Send>>>,
        extents: SparseExtents,
        logical: u64,
    ) -> Self {
        Self { physical, extents, logical, position: 0, extent_index: 0 }
    }

    fn next_segment(&mut self) -> Option<Segment> {
        while let Some(extent) = self.extents.extents.get(self.extent_index) {
            if self.position < extent.start {
                return Some(Segment::Hole(extent.start - self.position));
            }
            if self.position < extent.end {
                return Some(Segment::Data(extent.end - self.position));
            }
            self.extent_index += 1;
        }
        (self.position < self.logical).then(|| Segment::Hole(self.logical - self.position))
    }

    fn read_data(&mut self, remaining: u64, buffer: &mut [u8]) -> io::Result<usize> {
        let want = remaining.min(buffer.len() as u64) as usize;
        let count = self.physical.read(&mut buffer[..want])?;
        if count == 0 {
            return Err(Error::truncated("archive ended inside a sparse extent").into());
        }
        self.position += count as u64;
        Ok(count)
    }

    // The caller supplies a newly created staging file. It is never published
    // unless this copy and the enclosing archive's finish both succeed.
    pub(crate) fn write_to(
        &mut self,
        file: &mut File,
        buffer: &mut [u8],
        stage_budget: &Budget,
    ) -> Result<u64> {
        debug_assert_eq!(self.position, 0);
        debug_assert!(!buffer.is_empty());
        let budget = self.physical.budget;
        stage_budget.checkpoint()?;
        budget.checkpoint()?;
        budget.declare_entry_size(self.logical)?;
        i64::try_from(self.logical).map_err(|_| Error::limit("sparse file size exceeds the host file offset range"))?;
        // Only physical bytes are metered by the decoder. Charge the holes
        // once, before staging them, against that same cursor budget.
        budget.charge_output(self.logical - self.physical.state.remaining)?;
        while let Some(segment) = self.next_segment() {
            stage_budget.checkpoint()?;
            budget.checkpoint()?;
            match segment {
                Segment::Hole(length) => self.position += length,
                Segment::Data(mut remaining) => {
                    file.seek(SeekFrom::Start(self.position)).map_err(|error| Error::from_host(&error))?;
                    while remaining != 0 {
                        stage_budget.checkpoint()?;
                        let count = match self.read_data(remaining, buffer) {
                            Ok(count) => count,
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                            Err(error) => return Err(Error::from_read(&error)),
                        };
                        file.write_all(&buffer[..count]).map_err(|error| Error::from_host(&error))?;
                        remaining -= count as u64;
                    }
                }
            }
        }
        stage_budget.checkpoint()?;
        budget.checkpoint()?;
        file.set_len(self.logical).map_err(|error| Error::from_host(&error))?;
        Ok(self.logical)
    }
}

impl Read for SparseBody<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let budget = self.physical.budget;
        budget.checkpoint()?;
        budget.declare_entry_size(self.logical)?;
        match self.next_segment() {
            None => Ok(0),
            Some(Segment::Data(length)) => self.read_data(length, buffer),
            Some(Segment::Hole(length)) => {
                let count = length.min(buffer.len() as u64) as usize;
                budget.charge_output(count as u64)?;
                buffer[..count].fill(0);
                self.position += count as u64;
                Ok(count)
            }
        }
    }
}
