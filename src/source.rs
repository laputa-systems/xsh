use std::fmt;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Ord, PartialOrd)]
pub struct SourceId(u32);

impl SourceId {
    pub const fn new(raw: usize) -> Self {
        assert!(raw <= u32::MAX as usize);
        Self(raw as u32)
    }

    pub const fn raw(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Span {
    pub source_id: SourceId,
    start: u32,
    len: u32,
}

impl Span {
    pub const fn new(source_id: SourceId, start: usize, end: usize) -> Self {
        assert!(start <= u32::MAX as usize);
        assert!(end >= start);
        assert!(end - start <= u32::MAX as usize);
        Self {
            source_id,
            start: start as u32,
            len: (end - start) as u32,
        }
    }

    #[inline]
    pub const fn from_start_len(source_id: SourceId, start: u32, len: u32) -> Self {
        Self { source_id, start, len }
    }

    pub const fn at(source_id: SourceId, start: usize) -> Self {
        assert!(start <= u32::MAX as usize);
        Self {
            source_id,
            start: start as u32,
            len: 0,
        }
    }

    pub const fn start(self) -> usize {
        self.start as usize
    }

    pub fn set_start(&mut self, start: usize) {
        let end = self.end();
        assert!(start <= end);
        assert!(start <= u32::MAX as usize);
        self.start = start as u32;
        self.len = (end - start) as u32;
    }

    pub fn set_end(&mut self, end: usize) {
        let start = self.start();
        assert!(end >= start);
        assert!(end - start <= u32::MAX as usize);
        self.len = (end - start) as u32;
    }

    pub fn shift_start(&mut self, offset: usize) {
        let start = self.start().saturating_add(offset);
        let end = self.end().saturating_add(offset);
        assert!(start <= u32::MAX as usize);
        assert!(end - start <= u32::MAX as usize);
        self.start = start as u32;
        self.len = (end - start) as u32;
    }

    pub const fn end(self) -> usize {
        self.start as usize + self.len as usize
    }

    pub fn range(self) -> Range<usize> {
        self.start()..self.end()
    }

    pub fn is_empty(self) -> bool {
        self.len == 0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceLocation {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub offset: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceLoadError {
    pub name: String,
    pub offset: usize,
    pub message: String,
}

impl fmt::Display for SourceLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.name,
            self.offset.saturating_add(1),
            self.message
        )
    }
}

impl std::error::Error for SourceLoadError {}

#[derive(Clone, Debug)]
pub struct SourceFile {
    id: SourceId,
    contents: Arc<SourceContents>,
    origin: Option<Arc<std::path::PathBuf>>,
}

#[derive(Debug)]
struct SourceContents {
    name: String,
    text: String,
    line_starts: OnceLock<Vec<usize>>,
}

impl SourceFile {
    pub fn from_utf8(
        id: SourceId,
        name: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Result<Self, SourceLoadError> {
        let name = name.into();
        let text = String::from_utf8(bytes).map_err(|err| SourceLoadError {
            name: name.clone(),
            offset: err.utf8_error().valid_up_to(),
            message: "source file is not valid UTF-8".to_string(),
        })?;
        Ok(Self::new(id, name, text))
    }

    pub fn new(id: SourceId, name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            id,
            origin: None,
            contents: Arc::new(SourceContents { name: name.into(), text: text.into(), line_starts: OnceLock::new() }),
        }
    }

    fn line_starts(&self) -> &[usize] {
        self.contents.line_starts.get_or_init(|| {
            std::iter::once(0)
                .chain(memchr::memchr_iter(b'\n', self.contents.text.as_bytes()).map(|newline| newline + 1))
                .collect()
        })
    }

    pub fn id(&self) -> SourceId {
        self.id
    }

    /// Physical file supplying this source, not its diagnostic display name.
    pub fn origin(&self) -> Option<&std::path::Path> {
        self.origin.as_deref().map(std::path::PathBuf::as_path)
    }

    pub fn name(&self) -> &str {
        &self.contents.name
    }

    pub fn text(&self) -> &str {
        &self.contents.text
    }

    pub fn len(&self) -> usize {
        self.contents.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.contents.text.is_empty()
    }

    pub fn retained_bytes(&self) -> usize {
        std::mem::size_of::<SourceContents>()
            + 2 * std::mem::size_of::<usize>()
            + self.contents.name.capacity()
            + self.contents.text.capacity()
            + self.contents.line_starts.get().map_or(0, |starts| starts.capacity() * std::mem::size_of::<usize>())
    }

    pub fn line_count(&self) -> usize {
        self.line_starts().len()
    }

    pub fn line_text(&self, one_based_line: usize) -> Option<&str> {
        let index = one_based_line.checked_sub(1)?;
        let starts = self.line_starts();
        let start = *starts.get(index)?;
        let end = starts
            .get(index + 1)
            .copied()
            .unwrap_or(self.contents.text.len());
        Some(self.contents.text[start..end].trim_end_matches(['\r', '\n']))
    }

    pub fn location(&self, offset: usize) -> Option<SourceLocation> {
        if offset > self.contents.text.len() || !self.contents.text.is_char_boundary(offset) {
            return None;
        }

        let starts = self.line_starts();
        let line_index = match starts.binary_search(&offset) {
            Ok(index) => index,
            Err(index) => index.saturating_sub(1),
        };
        let line_start = starts[line_index];
        let column = self.contents.text[line_start..offset].chars().count() + 1;

        Some(SourceLocation {
            file: self.contents.name.clone(),
            line: line_index + 1,
            column,
            offset,
        })
    }

    pub fn inferred_span_end(&self, span: Span) -> Option<usize> {
        if span.source_id != self.id {
            return None;
        }
        Some(span.end())
    }

    pub fn span_text(&self, span: Span) -> Option<&str> {
        if span.source_id != self.id {
            return None;
        }
        let end = self.inferred_span_end(span)?;
        let start = span.start();
        if start > end
            || end > self.contents.text.len()
            || !self.contents.text.is_char_boundary(start)
            || !self.contents.text.is_char_boundary(end)
        {
            return None;
        }
        Some(&self.contents.text[start..end])
    }
}

fn resolve_source_path(name: String) -> String {
    if !name.contains(std::path::MAIN_SEPARATOR) {
        return name;
    }
    std::path::absolute(&name)
        .ok()
        .and_then(|p| p.to_str().map(String::from))
        .unwrap_or(name)
}

/// Source ids at or above this value come from maps that allocate process-unique
/// ids, so spans from such a map stay distinct from every sequential map's spans
/// and resolve in any map that includes its files.
const PROCESS_UNIQUE_SOURCE_BASE: u32 = 1 << 31;

static NEXT_PROCESS_UNIQUE_SOURCE: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(PROCESS_UNIQUE_SOURCE_BASE);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum SourceIdAllocation {
    #[default]
    Sequential,
    ProcessUnique,
}

/// Source files ordered by id.
#[derive(Clone, Debug, Default)]
pub struct SourceMap {
    files: Arc<Vec<SourceFile>>,
    allocation: SourceIdAllocation,
}

impl SourceMap {
    pub fn new() -> Self {
        Self::default()
    }

    /// A map whose ids are unique across the process, for sources loaded while
    /// another program runs and whose spans that program may report.
    pub fn process_unique() -> Self {
        Self { files: Arc::default(), allocation: SourceIdAllocation::ProcessUnique }
    }

    fn next_id(&self) -> SourceId {
        match self.allocation {
            SourceIdAllocation::Sequential => SourceId::new(self.files.partition_point(|file| file.id().0 < PROCESS_UNIQUE_SOURCE_BASE)),
            SourceIdAllocation::ProcessUnique => {
                let raw = NEXT_PROCESS_UNIQUE_SOURCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                assert!(raw >= PROCESS_UNIQUE_SOURCE_BASE, "process-unique source ids are exhausted");
                SourceId(raw)
            }
        }
    }

    fn insert(&mut self, file: SourceFile) {
        let at = self.files.partition_point(|existing| existing.id() < file.id());
        Arc::make_mut(&mut self.files).insert(at, file);
    }

    pub fn add_file(&mut self, name: impl Into<String>, text: impl Into<String>) -> SourceId {
        let id = self.next_id();
        let name = name.into();
        let resolved = resolve_source_path(name);
        self.insert(SourceFile::new(id, resolved, text));
        id
    }

    pub fn add_file_from_utf8(
        &mut self,
        name: impl Into<String>,
        bytes: Vec<u8>,
    ) -> Result<SourceId, SourceLoadError> {
        let id = self.next_id();
        let name = name.into();
        let resolved = resolve_source_path(name);
        let file = SourceFile::from_utf8(id, resolved, bytes)?;
        self.insert(file);
        Ok(id)
    }

    /// Record a native path only at a filesystem source-loading boundary.
    pub(crate) fn record_origin(&mut self, id: SourceId, canonical: std::path::PathBuf) {
        debug_assert!(canonical.is_absolute());
        let index = self.files.binary_search_by_key(&id, SourceFile::id).expect("loaded source");
        Arc::make_mut(&mut self.files)[index].origin = Some(Arc::new(canonical));
    }

    /// The files of this map named by `ids`, keeping their ids.
    pub(crate) fn subset(&self, ids: impl IntoIterator<Item = SourceId>) -> Option<SourceMap> {
        let mut subset = SourceMap { files: Arc::default(), allocation: self.allocation };
        for id in ids {
            let file = self.get(id)?.clone();
            if subset.get(id).is_none() {
                subset.insert(file);
            }
        }
        Some(subset)
    }

    /// Adds the files of `other` that this map lacks, keeping their ids.
    pub fn include(&mut self, other: &SourceMap) {
        if Arc::ptr_eq(&self.files, &other.files) {
            return;
        }
        for file in other.files.iter() {
            if self.get(file.id()).is_none() {
                self.insert(file.clone());
            }
        }
    }

    pub fn get(&self, id: SourceId) -> Option<&SourceFile> {
        match self.files.get(id.raw()) {
            Some(file) if file.id() == id => Some(file),
            _ => self
                .files
                .binary_search_by_key(&id, SourceFile::id)
                .ok()
                .map(|index| &self.files[index]),
        }
    }

    pub fn location(&self, source_id: SourceId, offset: usize) -> Option<SourceLocation> {
        self.get(source_id)?.location(offset)
    }

    pub fn inferred_span_end(&self, span: Span) -> Option<usize> {
        self.get(span.source_id)?.inferred_span_end(span)
    }

    pub fn span_text(&self, span: Span) -> Option<&str> {
        self.get(span.source_id)?.span_text(span)
    }

    pub fn files(&self) -> &[SourceFile] {
        self.files.as_slice()
    }

    pub fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Vec<SourceFile>>()
            + 2 * std::mem::size_of::<usize>()
            + self.files.capacity() * std::mem::size_of::<SourceFile>()
            + self
                .files
                .iter()
                .map(SourceFile::retained_bytes)
                .sum::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::SourceMap;

    #[test]
    fn reports_one_based_line_and_unicode_column() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("sample.xsh", "one\nåβ = 1\n");
        let file = sources.get(id).unwrap();
        let offset = file.text().find('=').unwrap();

        let location = file.location(offset).unwrap();

        assert_eq!(location.line, 2);
        assert_eq!(location.column, 4);
        assert_eq!(file.line_text(2), Some("åβ = 1"));
    }

    #[test]
    fn keeps_crlf_line_text_without_line_ending() {
        let mut sources = SourceMap::new();
        let id = sources.add_file("sample.xsh", "one\r\ntwo\r\n");
        let file = sources.get(id).unwrap();

        assert_eq!(file.line_count(), 3);
        assert_eq!(file.line_text(1), Some("one"));
        assert_eq!(file.line_text(2), Some("two"));
    }

    #[test]
    fn rejects_invalid_utf8_source() {
        let mut sources = SourceMap::new();
        let err = sources
            .add_file_from_utf8("bad.xsh", vec![b'o', b'k', 0xff])
            .unwrap_err();

        assert_eq!(err.name, "bad.xsh");
        assert_eq!(err.offset, 2);
    }

    #[test]
    fn cloned_source_maps_are_independent_when_mutated() {
        let mut original = SourceMap::new();
        original.add_file("original.xsh", "let value = 1\n");
        let mut clone = original.clone();
        clone.add_file("clone.xsh", "let value = 2\n");

        assert_eq!(original.files().len(), 1);
        assert_eq!(clone.files().len(), 2);
        assert!(std::ptr::eq(original.files()[0].text(), clone.files()[0].text()));
        assert_eq!(clone.files()[1].name(), "clone.xsh");
    }
}
