use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;

/// The longest file name the staged names of the atomic writers may have: the
/// `NAME_MAX` of common Unix filesystems. The directory's own limit is not
/// asked for.
const STAGED_NAME_LIMIT: usize = 255;
/// The bytes of `.NAME.RANDOM.tmp` that are not `NAME`: two dots, six random
/// characters and `.tmp`.
const STAGED_NAME_OVERHEAD: usize = 12;

/// The one form of the hidden temporary file an atomic writer stages beside
/// its destination: `.NAME.RANDOM.tmp`, where `NAME` is the final component of
/// the destination and `RANDOM` is six letters and digits. When the whole name
/// would exceed 255 bytes, `NAME` is cut from its end to fit, by bytes (this
/// module only builds on Unix, where a name is bytes). Filesystem writes and
/// staged downloads share this naming policy.
pub fn atomic_temp_prefix(leaf: &OsStr) -> OsString {
    let kept = &leaf.as_bytes()[..leaf.len().min(STAGED_NAME_LIMIT - STAGED_NAME_OVERHEAD)];
    let mut prefix = OsString::from(".");
    prefix.push(OsStr::from_bytes(kept));
    prefix.push(".");
    prefix
}

pub fn atomic_temp_builder(prefix: &OsStr) -> tempfile::Builder<'_, 'static> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix).suffix(".tmp");
    builder
}

