//! `fs.discover`: a pruned search for entries by name.

use crate::modules::unix::daemon::captured_signal_pending;
use crate::runtime::eval::{component_has_glob_meta, glob_component_matches};
use crate::runtime::process::cancellation_requested_signal;
use crate::runtime::value::{PathValue, RecordMap, RecordShape, RuntimeError, Value};
use crate::source::Span;
use rustc_hash::FxHashSet;
use std::io;
use std::num::NonZeroUsize;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use xsh_fs::discover::{Found, Options, Verdict, discover};

static FOUND_SHAPE: LazyLock<RecordShape> =
    LazyLock::new(|| RecordShape::new(vec![Arc::from("error"), Arc::from("kind"), Arc::from("path")]));

/// More workers cost CPU time without finishing a large home directory sooner.
const MOST_WORKERS: usize = 4;

const CODE: &str = "fs-discover";

#[derive(Default)]
pub(super) struct NamePatterns {
    literals: FxHashSet<Vec<u8>>,
    globs: Vec<Vec<u8>>,
}

impl NamePatterns {
    fn add(&mut self, pattern: &str, code: &'static str, span: Span) -> Result<(), RuntimeError> {
        if pattern.is_empty() || pattern.contains(['/', '\0']) {
            return Err(RuntimeError::new(code, format!("pattern {pattern:?} must match one entry name"))
                .with_span(span));
        }
        let pattern = pattern.as_bytes().to_vec();
        if component_has_glob_meta(&pattern) {
            self.globs.push(pattern);
        } else {
            self.literals.insert(pattern);
        }
        Ok(())
    }

    pub(super) fn new(patterns: &[String], code: &'static str, span: Span) -> Result<Self, RuntimeError> {
        let mut names = Self::default();
        for pattern in patterns {
            names.add(pattern, code, span)?;
        }
        Ok(names)
    }

    pub(super) fn matches(&self, name: &[u8]) -> bool {
        self.literals.contains(name) || self.globs.iter().any(|pattern| glob_component_matches(pattern, name))
    }
}

pub(super) fn interrupted() -> bool {
    cancellation_requested_signal().is_some() || captured_signal_pending()
}

pub(super) fn walk_error(error: &io::Error, operation: &str, code: &'static str, span: Span) -> RuntimeError {
    if error.kind() == io::ErrorKind::Interrupted {
        RuntimeError::new("canceled", format!("{operation} interrupted by a signal"))
    } else {
        RuntimeError::host(code, error)
    }
    .with_span(span)
}

pub(crate) struct Search {
    pub root: PathBuf,
    pub names: Vec<String>,
    pub skip: Vec<String>,
    pub keep: Vec<String>,
    pub one_file_system: bool,
    pub ignore_files: bool,
    pub gitignore: bool,
    pub hidden: bool,
    pub exclude_dirs: Vec<String>,
    pub pattern: String,
    pub prune: bool,
}

pub(crate) fn discover_filesystem(search: &Search, span: Span) -> Result<Value, RuntimeError> {
    let names = NamePatterns::new(&search.names, CODE, span)?;
    let keep = NamePatterns::new(&search.keep, CODE, span)?;
    let mut skip = NamePatterns::default();
    let mut skip_in_root = NamePatterns::default();
    for pattern in &search.skip {
        match pattern.strip_prefix('/') {
            Some(anchored) => skip_in_root.add(anchored, CODE, span)?,
            None => skip.add(pattern, CODE, span)?,
        }
    }
    let excluded = NamePatterns::new(&search.exclude_dirs, CODE, span)?;
    let regex = if search.pattern.is_empty() { None } else { Some(crate::modules::regex::compile(&search.pattern, span)?) };
    let decide = move |name: &[u8], directory: bool, top: bool| {
        if directory && excluded.matches(name) {
            Verdict::Skip
        } else if names.matches(name) || regex.as_ref().is_some_and(|re| re.is_match(&String::from_utf8_lossy(name))) {
            Verdict::Report
        } else if !directory {
            Verdict::Skip
        } else if keep.matches(name) {
            Verdict::Enter
        } else if skip.matches(name) || (top && skip_in_root.matches(name)) {
            Verdict::Skip
        } else {
            Verdict::Enter
        }
    };
    if search.ignore_files || search.gitignore || !search.hidden || !search.prune {
        let rows = filtered_rows(search, span, decide)?;
        return records(search, span, rows);
    }
    let workers = std::thread::available_parallelism().map_or(1, NonZeroUsize::get).min(MOST_WORKERS);
    let options = Options {
        workers: NonZeroUsize::new(workers).unwrap_or(NonZeroUsize::MIN),
        one_file_system: search.one_file_system,
    };
    let found = Mutex::new(Vec::new());
    let summary = discover(
        &search.root,
        options,
        interrupted,
        |candidate| decide(candidate.name, candidate.kind.is_dir(), candidate.is_top_level()),
        |entry| found.lock().expect("pushing a match does not panic").push(entry),
    )
    .map_err(|error| walk_error(&error, "fs.discover", CODE, span))?;
    let rows = found
        .into_inner()
        .expect("pushing a match does not panic")
        .into_iter()
        .map(|Found { path, kind }| (path, kind_name(kind), None))
        .chain(summary.unread.into_iter().map(|unread| (unread.path, "dir", Some(unread.error.to_string()))))
        .collect::<Vec<_>>();
    records(search, span, rows)
}

type Row = (PathBuf, &'static str, Option<String>);

fn filtered_rows(
    search: &Search,
    span: Span,
    decide: impl Fn(&[u8], bool, bool) -> Verdict + Send + Sync + 'static,
) -> Result<Vec<Row>, RuntimeError> {
    let root = &search.root;
    let kind = super::walk_root_type(root).map_err(|error| walk_error(&error, "fs.discover", CODE, span))?;
    if !kind.is_dir() {
        return Err(walk_error(&io::ErrorKind::NotADirectory.into(), "fs.discover", CODE, span));
    }
    let mut builder = super::ignore_walk_builder(root, search.hidden, search.ignore_files, search.gitignore, None);
    let rows = Arc::new(Mutex::new(Vec::new()));
    let output = rows.clone();
    let prune = search.prune;
    builder.same_file_system(search.one_file_system).require_git(true).filter_entry(move |entry| {
        if interrupted() { return false; }
        let Some(kind) = entry.file_type() else { return false };
        match decide(entry.file_name().as_bytes(), kind.is_dir(), entry.depth() == 1) {
            Verdict::Enter => true,
            Verdict::Skip => false,
            Verdict::Report => {
                let kind = if kind.is_dir() { "dir" } else if kind.is_file() { "file" } else if kind.is_symlink() { "symlink" } else { "other" };
                output.lock().expect("pushing a match does not panic").push((entry.path().to_owned(), kind, None));
                !prune && kind == "dir"
            }
        }
    });
    for entry in builder.build() {
        if interrupted() { return Err(walk_error(&io::ErrorKind::Interrupted.into(), "fs.discover", CODE, span)); }
        if let Err(error) = entry {
            if let ignore::Error::WithPath { path, .. } = &error && path != root && path.starts_with(root) {
                rows.lock().expect("pushing a match does not panic").push((path.clone(), "dir", Some(error.to_string())));
            } else {
                return Err(RuntimeError::host(CODE, &error).with_span(span));
            }
        }
    }
    if interrupted() { return Err(walk_error(&io::ErrorKind::Interrupted.into(), "fs.discover", CODE, span)); }
    drop(builder);
    Ok(Arc::into_inner(rows).expect("the walk has finished").into_inner().expect("pushing a match does not panic"))
}

fn records(search: &Search, span: Span, mut rows: Vec<Row>) -> Result<Value, RuntimeError> {
    rows.sort_unstable_by(|left, right| left.0.as_os_str().as_bytes().cmp(right.0.as_os_str().as_bytes()));
    rows.dedup_by(|later, earlier| {
        if later.0 != earlier.0 { return false; }
        if later.2.is_some() { earlier.2 = later.2.take(); }
        true
    });
    rows.into_iter()
        .map(|(path, kind, error)| found_record(&search.root, &path, kind, error))
        .collect::<Result<Vec<_>, _>>()
        .map(Value::List)
        .map_err(|error| error.with_span(span))
}

fn found_record(root: &Path, relative: &Path, kind: &str, error: Option<String>) -> Result<Value, RuntimeError> {
    let path = PathValue::new(root.join(relative).as_os_str().as_bytes().to_vec())?;
    Ok(Value::Record(RecordMap::shaped(
        &FOUND_SHAPE,
        vec![
            error.map_or(Value::Null, |message| Value::Str(Arc::from(message))),
            Value::Str(Arc::from(kind)),
            Value::Path(path),
        ],
    )))
}

fn kind_name(kind: rustix::fs::FileType) -> &'static str {
    if kind.is_dir() {
        "dir"
    } else if kind.is_file() {
        "file"
    } else if kind.is_symlink() {
        "symlink"
    } else {
        "other"
    }
}
