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
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use xsh_fs::discover::{Found, Options, Verdict, discover};

static FOUND_SHAPE: LazyLock<RecordShape> =
    LazyLock::new(|| RecordShape::new(vec![Arc::from("error"), Arc::from("kind"), Arc::from("path")]));

/// More workers cost CPU time without finishing a large home directory sooner.
const MOST_WORKERS: usize = 4;

#[derive(Default)]
struct NamePatterns {
    literals: FxHashSet<Vec<u8>>,
    globs: Vec<Vec<u8>>,
}

impl NamePatterns {
    fn add(&mut self, pattern: &str, span: Span) -> Result<(), RuntimeError> {
        if pattern.is_empty() || pattern.contains(['/', '\0']) {
            return Err(RuntimeError::new("fs-discover", format!("pattern {pattern:?} must match one entry name"))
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

    fn new(patterns: &[String], span: Span) -> Result<Self, RuntimeError> {
        let mut names = Self::default();
        for pattern in patterns {
            names.add(pattern, span)?;
        }
        Ok(names)
    }

    fn matches(&self, name: &[u8]) -> bool {
        self.literals.contains(name) || self.globs.iter().any(|pattern| glob_component_matches(pattern, name))
    }
}

pub(crate) struct Search {
    pub root: PathBuf,
    pub names: Vec<String>,
    pub skip: Vec<String>,
    pub keep: Vec<String>,
    pub one_file_system: bool,
}

pub(crate) fn discover_filesystem(search: &Search, span: Span) -> Result<Value, RuntimeError> {
    let names = NamePatterns::new(&search.names, span)?;
    let keep = NamePatterns::new(&search.keep, span)?;
    let mut skip = NamePatterns::default();
    let mut skip_in_root = NamePatterns::default();
    for pattern in &search.skip {
        match pattern.strip_prefix('/') {
            Some(anchored) => skip_in_root.add(anchored, span)?,
            None => skip.add(pattern, span)?,
        }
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
        || cancellation_requested_signal().is_some() || captured_signal_pending(),
        |candidate| {
            if names.matches(candidate.name) {
                Verdict::Report
            } else if !candidate.kind.is_dir() {
                Verdict::Skip
            } else if keep.matches(candidate.name) {
                Verdict::Enter
            } else if skip.matches(candidate.name) || (candidate.is_top_level() && skip_in_root.matches(candidate.name)) {
                Verdict::Skip
            } else {
                Verdict::Enter
            }
        },
        |entry| found.lock().unwrap_or_else(PoisonError::into_inner).push(entry),
    )
    .map_err(|error| {
        if error.kind() == io::ErrorKind::Interrupted {
            RuntimeError::new("canceled", "fs.discover interrupted by a signal")
        } else {
            RuntimeError::host("fs-discover", &error)
        }
        .with_span(span)
    })?;
    let mut rows = found
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .into_iter()
        .map(|Found { path, kind }| (path, kind_name(kind), None))
        .chain(summary.unread.into_iter().map(|unread| (unread.path, "dir", Some(unread.error.to_string()))))
        .collect::<Vec<_>>();
    rows.sort_unstable_by(|left, right| left.0.as_os_str().as_bytes().cmp(right.0.as_os_str().as_bytes()));
    rows.into_iter()
        .map(|(path, kind, error)| found_record(&search.root, &path, kind, error))
        .collect::<Result<Vec<_>, _>>()
        .map(|rows| Value::List(rows.into()))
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
