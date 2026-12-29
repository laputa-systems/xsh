use crate::{Codec, Deflate, Encode, Encoder, Error, Result};
use flate2::bufread::MultiGzDecoder;
use std::io::{self, Write};

/// The DEFLATE framings that compress and decompress whole byte slices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Framing {
    Gzip,
    Zlib,
    Raw,
}

impl Framing {
    /// # Errors
    ///
    /// Returns `Options` for a level outside 0..=9.
    pub fn compress(self, input: &[u8], level: i64) -> Result<Vec<u8>> {
        let encode = Encode::new(Codec::Gzip, Some(level))?;
        let framing = match self {
            Self::Gzip => {
                let mut encoder = Encoder::new(Some(&encode), Vec::new())?;
                encoder.write_all(input).map_err(|error| Error::from_host(&error))?;
                return encoder.finish();
            }
            Self::Zlib => Deflate::Zlib,
            Self::Raw => Deflate::Raw,
        };
        let mut output = Vec::new();
        framing.encode(input, &mut output, level as u32).map_err(|error| Error::from_host(&error))?;
        Ok(output)
    }

    /// Decodes the whole input. Gzip accepts concatenated members; the others
    /// take one stream. The output buffer never grows past `max_bytes`.
    ///
    /// # Errors
    ///
    /// Returns `Limit` when the output is longer than `max_bytes`, and
    /// `Corrupt` or `Truncated` for damaged, trailing or missing input.
    pub fn decompress(self, input: &[u8], max_bytes: usize) -> Result<Vec<u8>> {
        let mut output = Bounded { bytes: Vec::new(), max_bytes };
        match self {
            Self::Gzip => io::copy(&mut MultiGzDecoder::new(input), &mut output).map(|_| ()),
            Self::Zlib => Deflate::Zlib.decode(input, &mut output),
            Self::Raw => Deflate::Raw.decode(input, &mut output),
        }
        .map_err(|error| Error::from_read(&error))?;
        Ok(output.bytes)
    }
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
