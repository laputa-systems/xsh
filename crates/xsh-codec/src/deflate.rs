//! Explicit, single-stream DEFLATE framing. Neither of these is an archive
//! auto-detection candidate: in particular, raw DEFLATE has no magic bytes.
use crate::BUFFER_SIZE;
use flate2::write::{DeflateEncoder, ZlibEncoder};
use flate2::{Compression, Decompress, FlushDecompress, Status};
use std::io::{self, BufRead, Read, Write};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Deflate {
    Zlib,
    Raw,
}

impl Deflate {
    /// Encode a single stream, including the zlib header and Adler-32 only for Zlib.
    pub fn encode(self, mut input: impl Read, output: impl Write, level: u32) -> io::Result<()> {
        if level > 9 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "DEFLATE level must be between 0 and 9"));
        }
        let level = Compression::new(level);
        match self {
            Self::Zlib => {
                let mut encoder = ZlibEncoder::new(output, level);
                io::copy(&mut input, &mut encoder)?;
                encoder.finish()?.flush()
            }
            Self::Raw => {
                let mut encoder = DeflateEncoder::new(output, level);
                io::copy(&mut input, &mut encoder)?;
                encoder.finish()?.flush()
            }
        }
    }

    /// Require one complete stream. A Read adapter returning EOF does not
    /// distinguish an exhausted source from a decoder that saw the final block.
    pub fn decode(self, mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        let mut decoder = Decompress::new(self == Self::Zlib);
        let mut buffer = vec![0; BUFFER_SIZE];
        loop {
            let bytes = input.fill_buf()?;
            let before = (decoder.total_in(), decoder.total_out());
            let status = decoder.decompress(bytes, &mut buffer, FlushDecompress::None)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            let consumed = (decoder.total_in() - before.0) as usize;
            let written = (decoder.total_out() - before.1) as usize;
            input.consume(consumed);
            output.write_all(&buffer[..written])?;
            if status == Status::StreamEnd {
                if !input.fill_buf()?.is_empty() {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "trailing bytes after DEFLATE stream"));
                }
                return output.flush();
            }
            if consumed == 0 && written == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "incomplete DEFLATE stream"));
            }
        }
    }
}
