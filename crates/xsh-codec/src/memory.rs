use crate::{Codec, Deflate, Encode, Encoder, Error, Result};
#[cfg(feature = "full")]
use crate::ErrorKind;
use flate2::bufread::MultiGzDecoder;
use std::io::{self, Write};

/// The framings that compress and decompress whole byte slices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Framing {
    Gzip,
    Zlib,
    Raw,
    Zstd,
}

impl Framing {
    /// Zstandard can refer back into `prefix`, which decoding then needs.
    /// References reach at most 128 MiB back, the window every decoder accepts.
    ///
    /// # Errors
    ///
    /// Returns `Options` for a level outside the codec's range and for a prefix
    /// with another framing.
    pub fn compress(self, input: &[u8], level: i64, prefix: &[u8]) -> Result<Vec<u8>> {
        self.check_prefix(prefix)?;
        let codec = if self == Self::Zstd { Codec::Zstd } else { Codec::Gzip };
        let encode = Encode::new(codec, Some(level))?;
        let framing = match self {
            Self::Gzip => {
                let mut encoder = Encoder::new(Some(&encode), Vec::new())?;
                encoder.write_all(input).map_err(|error| Error::from_host(&error))?;
                return encoder.finish();
            }
            Self::Zlib => Deflate::Zlib,
            Self::Raw => Deflate::Raw,
            Self::Zstd => return compress_zstd(input, level as i32, prefix),
        };
        let mut output = Vec::new();
        framing.encode(input, &mut output, level as u32).map_err(|error| Error::from_host(&error))?;
        Ok(output)
    }

    /// Decodes the whole input. Gzip accepts concatenated members; the others
    /// take one stream. Zstandard needs the `prefix` it was compressed with. The output buffer never grows past `max_bytes`.
    ///
    /// # Errors
    ///
    /// Returns `Limit` when the output is longer than `max_bytes`, and
    /// `Corrupt` or `Truncated` for damaged, trailing or missing input. A prefix
    /// with another framing is `Options`.
    pub fn decompress(self, input: &[u8], max_bytes: usize, prefix: &[u8]) -> Result<Vec<u8>> {
        self.check_prefix(prefix)?;
        let mut output = Bounded { bytes: Vec::new(), max_bytes };
        match self {
            Self::Gzip => io::copy(&mut MultiGzDecoder::new(input), &mut output).map(|_| ()),
            Self::Zlib => Deflate::Zlib.decode(input, &mut output),
            Self::Raw => Deflate::Raw.decode(input, &mut output),
            Self::Zstd => return decompress_zstd(input, prefix, output),
        }
        .map_err(|error| Error::from_read(&error))?;
        Ok(output.bytes)
    }

    fn check_prefix(self, prefix: &[u8]) -> Result<()> {
        if self == Self::Zstd || prefix.is_empty() {
            return Ok(());
        }
        Err(Error::options("a prefix needs the zstd format"))
    }
}

#[cfg(feature = "full")]
fn compress_zstd(input: &[u8], level: i32, prefix: &[u8]) -> Result<Vec<u8>> {
    let encode = || {
        let mut encoder = zstd::stream::write::Encoder::with_ref_prefix(Vec::new(), level, prefix)?;
        encoder.include_checksum(true)?;
        encoder.set_pledged_src_size(Some(input.len() as u64))?;
        if !prefix.is_empty() {
            let reach = usize::BITS - (prefix.len() + input.len()).leading_zeros();
            encoder.window_log(reach.clamp(10, 27))?;
            encoder.long_distance_matching(true)?;
        }
        encoder.write_all(input)?;
        encoder.finish()
    };
    encode().map_err(|error| Error::from_host(&error))
}

#[cfg(feature = "full")]
fn decompress_zstd(input: &[u8], prefix: &[u8], mut output: Bounded) -> Result<Vec<u8>> {
    let mut decode = || {
        let mut decoder = zstd::stream::read::Decoder::with_ref_prefix(input, prefix)?.single_frame();
        io::copy(&mut decoder, &mut output)?;
        Ok(decoder.finish())
    };
    // libzstd reports damaged input as an unclassified error.
    let trailing = decode().map_err(|error: io::Error| match Error::from_read(&error) {
        found if found.kind() == ErrorKind::Io => Error::corrupt(found.message()),
        found => found,
    })?;
    if !trailing.is_empty() {
        return Err(Error::corrupt("trailing data after the zstd frame"));
    }
    Ok(output.bytes)
}

#[cfg(not(feature = "full"))]
fn compress_zstd(_: &[u8], _: i32, _: &[u8]) -> Result<Vec<u8>> {
    Err(Error::unsupported("zstd codec is not enabled"))
}

#[cfg(not(feature = "full"))]
fn decompress_zstd(_: &[u8], _: &[u8], _: Bounded) -> Result<Vec<u8>> {
    Err(Error::unsupported("zstd codec is not enabled"))
}

struct Bounded {
    bytes: Vec<u8>,
    max_bytes: usize,
}

impl Write for Bounded {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let length = self.bytes.len();
        if data.len() > self.max_bytes - length {
            return Err(Error::limit(format!("decoded output exceeds {} bytes", self.max_bytes)).into());
        }
        if data.len() > self.bytes.capacity() - length {
            let capacity = length.saturating_mul(2).max(length + data.len()).min(self.max_bytes);
            self.bytes.reserve_exact(capacity - length);
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
