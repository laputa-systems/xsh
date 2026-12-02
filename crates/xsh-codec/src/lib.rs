//! Streaming compression codecs and resource budgets shared with XSH archives.
//!
//! Decoders validate trailers only when read to EOF. A budget checks
//! cancellation between reads; the source must unblock its own pending reads.

mod budget;
mod compression;
mod error;

pub use budget::{Budget, Limits, Metered};
pub use compression::{
    BUFFER_SIZE, Codec, Compression, DEFAULT_LEVEL, Encode, Encoder, GzipHeader, SNIFF_LEN,
    borrowed_decoder, decoder, decoder_with_mtime, gzip_header_name,
};
pub use error::{Error, ErrorKind, Result};
