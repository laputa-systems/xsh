//! Streaming compression codecs and resource budgets shared with XSH archives.
//!
//! Decoders validate trailers only when read to EOF. A budget checks
//! cancellation between reads; the source must unblock its own pending reads.
//! The default `full` feature enables all codecs with the zlib-rs gzip backend.
//! Disable default features and enable `gzip-miniz` for gzip alone with miniz;
//! other codec constructors then return `Unsupported`.

#[cfg(not(any(feature = "full", feature = "gzip-miniz")))]
compile_error!("enable either the full or gzip-miniz feature");

mod budget;
mod compression;
#[cfg(feature = "full")]
mod deflate;
mod error;
#[cfg(feature = "full")]
mod memory;

pub use budget::{Budget, Limits, Metered};
pub use compression::{
    BUFFER_SIZE, Codec, Compression, DEFAULT_LEVEL, Encode, Encoder, GzipHeader, SNIFF_LEN,
    borrowed_decoder, decoder, decoder_with_mtime, gzip_header_name,
};
#[cfg(feature = "full")]
pub use deflate::Deflate;
pub use error::{Error, ErrorKind, Result};
#[cfg(feature = "full")]
pub use memory::Framing;
