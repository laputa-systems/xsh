//! `fs.tree_is_stale`: whether everything in a directory tree is old and ordinary enough to delete.

use super::discover::{NamePatterns, interrupted, walk_error};
use crate::runtime::value::RuntimeError;
use crate::source::Span;
use std::num::NonZeroUsize;
use std::path::Path;
use xsh_fs::stale::{Requirements, is_stale};

const CODE: &str = "fs-tree-is-stale";
/// More workers barely help one tree, and callers check several at once.
const WORKERS: NonZeroUsize = NonZeroUsize::new(2).expect("two is not zero");

pub(crate) fn tree_is_stale(
    root: &Path,
    before_ns: i64,
    uid: i64,
    without: &[String],
    span: Span,
) -> Result<bool, RuntimeError> {
    let without = NamePatterns::new(without, CODE, span)?;
    let owner = u32::try_from(uid)
        .map_err(|_| RuntimeError::new(CODE, format!("{uid} is not a user ID")).with_span(span))?;
    let requirements = Requirements { owner, before: before_ns };
    is_stale(root, requirements, WORKERS, interrupted, |name| without.matches(name))
        .map_err(|error| walk_error(&error, "fs.tree_is_stale", CODE, span))
}
