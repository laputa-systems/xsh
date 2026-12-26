#![allow(clippy::single_call_fn)]

mod archive;
mod budget {
    pub(crate) use xsh_codec::{Budget, Metered};
}
mod compression {
    pub(crate) use xsh_codec::{BUFFER_SIZE, Codec, Compression, Encode, Encoder, SNIFF_LEN, decoder};
}
mod cpio_reader;
mod create;
mod cursor;
mod entry;
mod error {
    pub(crate) use xsh_codec::{Error, ErrorKind, Result};
}
mod extract;
mod file;
mod input;
mod output;
mod sparse;
mod tar_reader;
mod zip_reader;

pub use archive::Archive;
pub use xsh_codec::{Budget, Limits, Metered};
pub use xsh_codec::{
    BUFFER_SIZE, Codec, Compression, DEFAULT_LEVEL, Deflate, Encode, Encoder, Framing, GzipHeader, SNIFF_LEN,
    borrowed_decoder, decoder, decoder_with_mtime, gzip_header_name,
};
pub use create::{CreateOptions, create};
pub use cursor::{Completion, Cursor, Entry, Finish};
pub use entry::{EntryKind, EntryMeta, Format};
pub use xsh_codec::{Error, ErrorKind, Result};
pub use extract::{
    Collision, Links, Modes, Ownership, Policy, Report, Special, extract, extract_beneath, normalize,
    remove_tree,
};
pub use file::{compress_file, decompress_file, decompress_to_memory};
pub use input::{Input, ReadSeek, Source};
