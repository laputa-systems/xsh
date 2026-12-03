use crate::error::{Error, Result};
#[cfg(feature = "full")]
use bzip2::Compression as Bzip2Level;
#[cfg(feature = "full")]
use bzip2::bufread::MultiBzDecoder;
#[cfg(feature = "full")]
use bzip2::write::BzEncoder;
use flate2::Compression as GzipLevel;
use flate2::bufread::MultiGzDecoder;
use flate2::write::GzEncoder;
#[cfg(feature = "full")]
use liblzma::bufread::XzDecoder;
#[cfg(feature = "full")]
use liblzma::stream::{self, Stream};
#[cfg(feature = "full")]
use lzma_rust2::{LzmaOptions, LzmaReader, LzmaWriter, XzOptions, XzWriter};
use std::io::{self, BufRead, Read, Write};

pub const BUFFER_SIZE: usize = 64 * 1024;
pub const DEFAULT_LEVEL: i64 = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Codec {
    Gzip,
    Bzip2,
    Xz,
    Lzma,
    Zstd,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compression {
    Auto,
    Plain,
    Codec(Codec),
}

impl Codec {
    pub const ALL: [Self; 5] = [Self::Gzip, Self::Bzip2, Self::Xz, Self::Lzma, Self::Zstd];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Gzip => "gzip",
            Self::Bzip2 => "bzip2",
            Self::Xz => "xz",
            Self::Lzma => "lzma",
            Self::Zstd => "zstd",
        }
    }

    pub const fn level_range(self) -> (i64, i64) {
        match self {
            Self::Gzip | Self::Xz | Self::Lzma => (0, 9),
            Self::Bzip2 => (1, 9),
            Self::Zstd => (-131_072, 22),
        }
    }

    pub fn from_suffix(name: &[u8]) -> Option<Self> {
        const SUFFIXES: [(&[u8], Codec); 11] = [
            (b".gz", Codec::Gzip),
            (b".tgz", Codec::Gzip),
            (b".bz2", Codec::Bzip2),
            (b".tbz", Codec::Bzip2),
            (b".tbz2", Codec::Bzip2),
            (b".xz", Codec::Xz),
            (b".txz", Codec::Xz),
            (b".lzma", Codec::Lzma),
            (b".tlz", Codec::Lzma),
            (b".zst", Codec::Zstd),
            (b".tzst", Codec::Zstd),
        ];
        SUFFIXES
            .iter()
            .find(|(suffix, _)| name.ends_with(suffix))
            .map(|(_, codec)| *codec)
    }

    pub fn detect_magic(header: &[u8]) -> Option<Self> {
        [Self::Gzip, Self::Bzip2, Self::Xz, Self::Zstd]
            .into_iter()
            .find(|codec| codec.recognizes(header, true))
    }

    pub fn recognizes(self, header: &[u8], detected: bool) -> bool {
        match self {
            Self::Gzip => header.starts_with(&[0x1f, 0x8b]),
            Self::Bzip2 => header.starts_with(b"BZh"),
            Self::Xz => header.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0]),
            Self::Lzma => lzma_header(header, detected),
            Self::Zstd => zstd_header(header),
        }
    }
}

pub const SNIFF_LEN: usize = 13;

fn lzma_header(header: &[u8], detected: bool) -> bool {
    if header.len() < SNIFF_LEN || header[0] >= 225 {
        return false;
    }
    let dictionary = u32::from_le_bytes([header[1], header[2], header[3], header[4]]);
    let standard_size = dictionary.is_power_of_two()
        || (dictionary.is_multiple_of(3) && (dictionary / 3).is_power_of_two());
    if detected && dictionary != u32::MAX && !standard_size {
        return false;
    }
    let size = u64::from_le_bytes(header[5..13].try_into().expect("eight size bytes"));
    size == u64::MAX || size < 1 << 38
}

fn zstd_header(header: &[u8]) -> bool {
    header.starts_with(&[0x28, 0xb5, 0x2f, 0xfd])
        || (header.len() >= 4
            && (0x50..=0x5f).contains(&header[0])
            && header[1..4] == [0x2a, 0x4d, 0x18])
}

impl Compression {
    pub fn resolve_read(self, peeked: &[u8], name: Option<&[u8]>) -> Option<Codec> {
        match self {
            Self::Plain => None,
            Self::Codec(codec) => Some(codec),
            Self::Auto => Codec::detect_magic(peeked)
                .or_else(|| name.and_then(Codec::from_suffix)),
        }
    }

    pub fn resolve_write(self, name: &[u8]) -> Option<Codec> {
        match self {
            Self::Plain => None,
            Self::Codec(codec) => Some(codec),
            Self::Auto => Codec::from_suffix(name),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GzipHeader {
    pub name: Vec<u8>,
    pub mtime: u32,
}

#[derive(Clone, Debug)]
pub struct Encode {
    codec: Codec,
    level: i32,
    gzip_header: Option<GzipHeader>,
    size_hint: Option<u64>,
}

impl Encode {
    pub fn new(codec: Codec, level: Option<i64>) -> Result<Self> {
        #[cfg(not(feature = "full"))]
        if codec != Codec::Gzip {
            return Err(Error::unsupported(format!("{} codec is not enabled", codec.name())));
        }
        let level = level.unwrap_or(DEFAULT_LEVEL);
        let (low, high) = codec.level_range();
        if !(low..=high).contains(&level) {
            return Err(Error::options(format!(
                "{} level must be between {low} and {high}",
                codec.name()
            )));
        }
        Ok(Self {
            codec,
            level: level as i32,
            gzip_header: None,
            size_hint: None,
        })
    }

    #[must_use]
    pub fn with_gzip_header(mut self, header: GzipHeader) -> Self {
        self.gzip_header = Some(header);
        self
    }

    #[must_use]
    pub fn with_size_hint(mut self, size: u64) -> Self {
        self.size_hint = Some(size);
        self
    }

    pub const fn codec(&self) -> Codec {
        self.codec
    }
}

pub struct Encoder<W: Write> {
    inner: EncoderInner<W>,
}

enum EncoderInner<W: Write> {
    Plain(W),
    #[cfg(feature = "full")]
    Gzip(GzEncoder<W>),
    #[cfg(not(feature = "full"))]
    Gzip(Box<GzEncoder<W>>),
    #[cfg(feature = "full")]
    Bzip2(BzEncoder<W>),
    #[cfg(feature = "full")]
    Xz(Box<XzWriter<W>>),
    #[cfg(feature = "full")]
    Lzma(Box<LzmaWriter<W>>),
    #[cfg(feature = "full")]
    Zstd(zstd::stream::write::Encoder<'static, W>),
}

impl<W: Write> Encoder<W> {
    pub fn new(encode: Option<&Encode>, sink: W) -> Result<Self> {
        let Some(encode) = encode else {
            return Ok(Self {
                inner: EncoderInner::Plain(sink),
            });
        };
        let level = encode.level;
        let inner = match encode.codec {
            Codec::Gzip => {
                let level = GzipLevel::new(level as u32);
                let mut builder = flate2::GzBuilder::new();
                if let Some(header) = &encode.gzip_header {
                    builder = builder.filename(header.name.clone()).mtime(header.mtime);
                }
                let encoder = builder.write(sink, level);
                #[cfg(not(feature = "full"))]
                let encoder = Box::new(encoder);
                EncoderInner::Gzip(encoder)
            }
            #[cfg(feature = "full")]
            Codec::Bzip2 => EncoderInner::Bzip2(BzEncoder::new(sink, Bzip2Level::new(level as u32))),
            #[cfg(feature = "full")]
            Codec::Xz => EncoderInner::Xz(Box::new(
                XzWriter::new(sink, XzOptions::with_preset(level as u32))
                    .map_err(|error| Error::from_host(&error))?,
            )),
            #[cfg(feature = "full")]
            Codec::Lzma => EncoderInner::Lzma(Box::new(
                LzmaWriter::new_use_header(
                    sink,
                    &LzmaOptions::with_preset(level as u32),
                    encode.size_hint,
                )
                .map_err(|error| Error::from_host(&error))?,
            )),
            #[cfg(feature = "full")]
            Codec::Zstd => {
                let mut encoder = zstd::stream::write::Encoder::new(sink, level)
                    .map_err(|error| Error::from_host(&error))?;
                encoder
                    .include_checksum(true)
                    .map_err(|error| Error::from_host(&error))?;
                EncoderInner::Zstd(encoder)
            }
            #[cfg(not(feature = "full"))]
            codec => return Err(Error::unsupported(format!("{} codec is not enabled", codec.name()))),
        };
        Ok(Self { inner })
    }

    pub fn finish(self) -> Result<W> {
        let finished = match self.inner {
            EncoderInner::Plain(mut sink) => sink.flush().map(|()| sink),
            EncoderInner::Gzip(encoder) => encoder.finish(),
            #[cfg(feature = "full")]
            EncoderInner::Bzip2(encoder) => encoder.finish(),
            #[cfg(feature = "full")]
            EncoderInner::Xz(encoder) => encoder.finish(),
            #[cfg(feature = "full")]
            EncoderInner::Lzma(encoder) => encoder.finish(),
            #[cfg(feature = "full")]
            EncoderInner::Zstd(encoder) => encoder.finish(),
        };
        finished.map_err(|error| Error::from_host(&error).with_context("finishing compression"))
    }
}

impl<W: Write> Write for Encoder<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match &mut self.inner {
            EncoderInner::Plain(writer) => writer.write(buffer),
            EncoderInner::Gzip(writer) => writer.write(buffer),
            #[cfg(feature = "full")]
            EncoderInner::Bzip2(writer) => writer.write(buffer),
            #[cfg(feature = "full")]
            EncoderInner::Xz(writer) => writer.write(buffer),
            #[cfg(feature = "full")]
            EncoderInner::Lzma(writer) => writer.write(buffer),
            #[cfg(feature = "full")]
            EncoderInner::Zstd(writer) => writer.write(buffer),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match &mut self.inner {
            EncoderInner::Plain(writer) => writer.flush(),
            EncoderInner::Gzip(writer) => writer.flush(),
            #[cfg(feature = "full")]
            EncoderInner::Bzip2(writer) => writer.flush(),
            #[cfg(feature = "full")]
            EncoderInner::Xz(writer) => writer.flush(),
            #[cfg(feature = "full")]
            EncoderInner::Lzma(writer) => writer.flush(),
            #[cfg(feature = "full")]
            EncoderInner::Zstd(writer) => writer.flush(),
        }
    }
}

/// Decodes a borrowed input without requiring it to be `Send` or `'static`.
///
/// Read to EOF to check the complete stream, including checksums and trailers.
/// Wrap the returned reader in `Metered` to enforce output and cancellation
/// budgets. Cancellation is checked between reads; it cannot interrupt a
/// blocked input read. `workspace_bytes` limits xz, lzma and zstd workspaces.
///
/// # Errors
///
/// Returns an error if the codec cannot be initialized or its input header
/// cannot be read. Later input and decoding errors are returned by `Read`;
/// the LZMA decoder may replace an input error with a decoding error.
pub fn borrowed_decoder<'a, R: BufRead + 'a>(
    codec: Codec,
    reader: R,
    workspace_bytes: u64,
) -> Result<Box<dyn Read + 'a>> {
    let (decoder, _) = make_decoder(codec, reader, workspace_bytes)?;
    Ok(Box::new(decoder))
}

pub fn decoder<R: BufRead + Send + 'static>(
    codec: Codec,
    reader: R,
    workspace_bytes: u64,
) -> Result<Box<dyn Read + Send>> {
    decoder_with_mtime(codec, reader, workspace_bytes).map(|(decoder, _)| decoder)
}

pub fn decoder_with_mtime<R: BufRead + Send + 'static>(
    codec: Codec,
    reader: R,
    workspace_bytes: u64,
) -> Result<(Box<dyn Read + Send>, Option<u32>)> {
    let (decoder, mtime) = make_decoder(codec, reader, workspace_bytes)?;
    Ok((Box::new(decoder), mtime))
}

enum Decoder<R: BufRead> {
    Gzip(MultiGzDecoder<R>),
    #[cfg(feature = "full")]
    Bzip2(MultiBzDecoder<R>),
    #[cfg(feature = "full")]
    Xz(XzWorkspaceDecoder<R>),
    #[cfg(feature = "full")]
    Lzma(LzmaReader<R>),
    #[cfg(feature = "full")]
    Zstd(zstd::stream::read::Decoder<'static, R>),
}

impl<R: BufRead> Read for Decoder<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Gzip(reader) => reader.read(buffer),
            #[cfg(feature = "full")]
            Self::Bzip2(reader) => reader.read(buffer),
            #[cfg(feature = "full")]
            Self::Xz(reader) => reader.read(buffer),
            #[cfg(feature = "full")]
            Self::Lzma(reader) => reader.read(buffer),
            #[cfg(feature = "full")]
            Self::Zstd(reader) => reader.read(buffer),
        }
    }
}

fn make_decoder<R: BufRead>(
    codec: Codec,
    reader: R,
    _workspace_bytes: u64,
) -> Result<(Decoder<R>, Option<u32>)> {
    #[cfg(feature = "full")]
    let host = |error: io::Error| Error::from_read(&error);
    #[cfg(feature = "full")]
    let mut mtime = None;
    #[cfg(not(feature = "full"))]
    let mtime;
    let decoder = match codec {
        Codec::Gzip => {
            let decoder = MultiGzDecoder::new(reader);
            mtime = decoder
                .header()
                .map(flate2::GzHeader::mtime)
                .filter(|time| *time != 0);
            Decoder::Gzip(decoder)
        }
        #[cfg(feature = "full")]
        Codec::Bzip2 => Decoder::Bzip2(MultiBzDecoder::new(reader)),
        #[cfg(feature = "full")]
        Codec::Xz => {
            let stream = Stream::new_stream_decoder(_workspace_bytes, stream::CONCATENATED | stream::TELL_UNSUPPORTED_CHECK)
                .map_err(|error| Error::from_read(&error.into()))?;
            Decoder::Xz(XzWorkspaceDecoder(XzDecoder::new_stream(SourceReader(reader), stream)))
        },
        #[cfg(feature = "full")]
        Codec::Lzma => {
            let limit = u32::try_from(_workspace_bytes / 1024).unwrap_or(u32::MAX);
            Decoder::Lzma(LzmaReader::new_mem_limit(reader, limit, None).map_err(host)?)
        }
        #[cfg(feature = "full")]
        Codec::Zstd => {
            let mut decoder = zstd::stream::read::Decoder::with_buffer(reader).map_err(host)?;
            let window_log = (u64::BITS - 1 - _workspace_bytes.max(1).leading_zeros()).min(27);
            decoder.window_log_max(window_log).map_err(host)?;
            Decoder::Zstd(decoder)
        }
        #[cfg(not(feature = "full"))]
        other => return Err(Error::unsupported(format!("{} codec is not enabled", other.name()))),
    };
    Ok((decoder, mtime))
}

pub fn gzip_header_name<R: BufRead>(reader: R) -> Option<Option<Vec<u8>>> {
    let decoder = flate2::bufread::GzDecoder::new(reader);
    decoder
        .header()
        .map(|header| header.filename().map(<[u8]>::to_vec))
}

#[cfg(feature = "full")]
struct SourceReader<R>(R);

#[cfg(feature = "full")]
#[derive(Debug)]
struct SourceError(io::Error);

#[cfg(feature = "full")]
impl std::fmt::Display for SourceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

#[cfg(feature = "full")]
impl std::error::Error for SourceError {}

#[cfg(feature = "full")]
impl<R: Read> Read for SourceReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer).map_err(|error| io::Error::new(error.kind(), SourceError(error)))
    }
}

#[cfg(feature = "full")]
impl<R: BufRead> BufRead for SourceReader<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.0.fill_buf().map_err(|error| io::Error::new(error.kind(), SourceError(error)))
    }

    fn consume(&mut self, amount: usize) {
        self.0.consume(amount);
    }
}

#[cfg(feature = "full")]
struct XzWorkspaceDecoder<R>(XzDecoder<SourceReader<R>>);

#[cfg(feature = "full")]
impl<R: BufRead> Read for XzWorkspaceDecoder<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer).map_err(|error| {
            if error.get_ref().is_some_and(|inner| inner.is::<SourceError>()) {
                return error.into_inner().unwrap().downcast::<SourceError>().unwrap().0;
            }
            if error.get_ref().and_then(|inner| inner.downcast_ref::<stream::Error>())
                == Some(&stream::Error::MemLimit)
            {
                return Error::limit("xz decoder workspace exceeded").into();
            }
            error
        })
    }
}

#[cfg(all(test, feature = "full"))]
mod tests {
    use super::*;

    #[test]
    fn xz_source_errors_are_not_decoder_limits() {
        struct FailedSource;
        impl Read for FailedSource {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other(stream::Error::MemLimit))
            }
        }
        let source = std::io::Cursor::new([0xfd, b'7', b'z', b'X', b'Z', 0, 0, 4, 0xe6, 0xd6, 0xb4, 0x46]).chain(FailedSource);
        let mut decoder = decoder(Codec::Xz, io::BufReader::new(source), 1 << 20).unwrap();
        let error = decoder.read_to_end(&mut Vec::new()).unwrap_err();
        assert_eq!(error.get_ref().and_then(|inner| inner.downcast_ref::<stream::Error>()), Some(&stream::Error::MemLimit));
        assert_eq!(Error::from_read(&error).kind(), crate::ErrorKind::Io);
    }
}
