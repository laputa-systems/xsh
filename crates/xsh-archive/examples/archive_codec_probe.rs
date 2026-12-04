//! Fresh and reused compression contexts over one pinned byte fixture.
use flate2::{Compress, Decompress, FlushCompress, FlushDecompress, Status};
use std::error::Error;
use std::fs;
use std::io::{self, BufRead, BufReader, BufWriter, Cursor, Read, Write};
use std::sync::Arc;
use std::time::Instant;
use xsh_archive::{BUFFER_SIZE, Codec, Encode, Encoder, Limits, decoder};
use zstd::stream::raw::{self, Operation};
use zstd::zstd_safe::{self, CCtx, DCtx};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Encode,
    Decode,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Archive,
    ArchiveBuffered,
    RawFresh,
    RawReused,
}

struct Settings {
    codec: Codec,
    direction: Direction,
    mode: Mode,
    level: i64,
    workspace_limit: u64,
}

struct CountingSink<'a> {
    output: &'a mut Vec<u8>,
    writes: usize,
}

impl Write for CountingSink<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.output.extend_from_slice(bytes);
        self.writes += 1;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn production_decode(
    settings: &Settings,
    input: impl BufRead + Send + 'static,
) -> Result<Box<dyn Read + Send>> {
    Ok(decoder(settings.codec, input, settings.workspace_limit)?)
}

fn run_archive(settings: &Settings, input: &Arc<[u8]>, output: &mut Vec<u8>) -> Result<usize> {
    let sink = CountingSink { output, writes: 0 };
    let buffered = settings.mode == Mode::ArchiveBuffered;
    match settings.direction {
        Direction::Encode => {
            let encode = Encode::new(settings.codec, Some(settings.level))?
                .with_size_hint(u64::try_from(input.len())?);
            if buffered {
                let sink = BufWriter::with_capacity(BUFFER_SIZE, sink);
                let mut encoder = Encoder::new(Some(&encode), sink)?;
                // Match the file path's bounded input reads. There are no I/O
                // syscalls or publication operations in this adapter.
                for chunk in input.chunks(8 * 1024) {
                    encoder.write_all(chunk)?;
                }
                Ok(encoder.finish()?.into_inner().map_err(io::IntoInnerError::into_error)?.writes)
            } else {
                let mut encoder = Encoder::new(Some(&encode), sink)?;
                encoder.write_all(input)?;
                Ok(encoder.finish()?.writes)
            }
        }
        Direction::Decode => {
            let cursor = Cursor::new(Arc::clone(input));
            if buffered {
                let input = BufReader::with_capacity(BUFFER_SIZE, cursor);
                let mut stream = production_decode(settings, input)?;
                let mut buffer = BufWriter::with_capacity(BUFFER_SIZE, sink);
                io::copy(&mut stream, &mut buffer)?;
                Ok(buffer.into_inner().map_err(io::IntoInnerError::into_error)?.writes)
            } else {
                let mut stream = production_decode(settings, cursor)?;
                let mut sink = sink;
                io::copy(&mut stream, &mut sink)?;
                Ok(sink.writes)
            }
        }
    }
}

enum RawContext {
    GzipEncode(Compress),
    GzipDecode(Decompress),
    ZstdEncode(CCtx<'static>),
    ZstdDecode(DCtx<'static>),
}

fn check_zstd(result: zstd_safe::SafeResult) -> io::Result<usize> {
    result.map_err(|code| io::Error::other(zstd_safe::get_error_name(code)))
}

impl RawContext {
    fn new(settings: &Settings) -> Result<Self> {
        match (settings.codec, settings.direction) {
            (Codec::Gzip, Direction::Encode) => {
                let level = flate2::Compression::new(u32::try_from(settings.level)?);
                Ok(Self::GzipEncode(Compress::new_gzip(level, 15)))
            }
            (Codec::Gzip, Direction::Decode) => Ok(Self::GzipDecode(Decompress::new_gzip(15))),
            (Codec::Zstd, Direction::Encode) => {
                let mut context = CCtx::try_create().ok_or("failed to allocate zstd encoder context")?;
                check_zstd(context.set_parameter(raw::CParameter::CompressionLevel(i32::try_from(settings.level)?)))?;
                check_zstd(context.load_dictionary(&[]))?;
                check_zstd(context.set_parameter(raw::CParameter::ChecksumFlag(true)))?;
                Ok(Self::ZstdEncode(context))
            }
            (Codec::Zstd, Direction::Decode) => {
                let mut context = DCtx::try_create().ok_or("failed to allocate zstd decoder context")?;
                check_zstd(context.init())?;
                check_zstd(context.load_dictionary(&[]))?;
                let window_log = (u64::BITS - 1 - settings.workspace_limit.max(1).leading_zeros()).min(27);
                check_zstd(context.set_parameter(raw::DParameter::WindowLogMax(window_log)))?;
                Ok(Self::ZstdDecode(context))
            }
            _ => Err("the probe only supports gzip and zstd".into()),
        }
    }

    fn reset(&mut self) -> Result<()> {
        match self {
            Self::GzipEncode(context) => context.reset(),
            Self::GzipDecode(_) => {
                return Err("flate2 does not expose a reset that retains the gzip decoder wrapper".into());
            }
            Self::ZstdEncode(context) => raw::Encoder::with_context(context).reinit()?,
            Self::ZstdDecode(context) => raw::Decoder::with_context(context).reinit()?,
        }
        Ok(())
    }

    fn retained_context_bytes(&self) -> Option<usize> {
        match self {
            Self::ZstdEncode(context) => Some(context.sizeof()),
            Self::ZstdDecode(context) => Some(context.sizeof()),
            Self::GzipEncode(_) | Self::GzipDecode(_) => None,
        }
    }

    fn run(&mut self, input: &[u8], output: &mut Vec<u8>) -> Result<usize> {
        match self {
            Self::GzipEncode(context) => {
                let status = context.compress_vec(input, output, FlushCompress::Finish)?;
                if status != Status::StreamEnd || context.total_in() != u64::try_from(input.len())? {
                    return Err("gzip encoder did not consume the complete fixture and finish".into());
                }
            }
            Self::GzipDecode(context) => {
                let status = context.decompress_vec(input, output, FlushDecompress::Finish)?;
                if status != Status::StreamEnd || context.total_in() != u64::try_from(input.len())? {
                    return Err("the raw gzip probe requires one complete member".into());
                }
            }
            Self::ZstdEncode(context) => {
                let mut context = raw::Encoder::with_context(context);
                let mut input = raw::InBuffer::around(input);
                let mut output = raw::OutBuffer::around(output);
                context.run(&mut input, &mut output)?;
                if input.pos() != input.src.len() || context.finish(&mut output, false)? != 0 {
                    return Err("zstd encoder did not consume the complete fixture and finish".into());
                }
            }
            Self::ZstdDecode(context) => {
                let mut context = raw::Decoder::with_context(context);
                let mut input = raw::InBuffer::around(input);
                let mut output = raw::OutBuffer::around(output);
                if context.run(&mut input, &mut output)? != 0 || input.pos() != input.src.len() {
                    return Err("the raw zstd probe requires one complete frame".into());
                }
            }
        }
        // Direct writes into the caller's output buffer use no Write sink.
        Ok(0)
    }
}

fn check_output(settings: &Settings, plain: &[u8], input: &[u8], output: &[u8]) -> Result<()> {
    if settings.direction == Direction::Decode {
        if output != plain {
            return Err("decoded bytes differ from the plaintext reference".into());
        }
        return Ok(());
    }
    if input != plain {
        return Err("encode fixture bytes differ from the plaintext reference".into());
    }
    if settings.codec == Codec::Zstd && output.get(4).is_none_or(|descriptor| descriptor & 4 == 0) {
        return Err("encoded zstd frame does not request content checksum verification".into());
    }
    let mut reader = production_decode(settings, Cursor::new(output.to_vec()))?;
    let mut roundtrip = Vec::new();
    reader.read_to_end(&mut roundtrip)?;
    if roundtrip != plain {
        return Err("encoded bytes do not round-trip to the plaintext reference".into());
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [codec, direction, mode, level, input_file, plain_file, output_file, iterations] = args.as_slice() else {
        return Err("usage: archive_codec_probe <gzip|zstd> <encode|decode> <archive|archive-buffered|raw-fresh|raw-reused> <explicit-level> <input> <plain-reference> <output> <iterations>".into());
    };
    let codec = match codec.to_str() {
        Some("gzip") => Codec::Gzip,
        Some("zstd") => Codec::Zstd,
        _ => return Err("invalid codec".into()),
    };
    let direction = match direction.to_str() {
        Some("encode") => Direction::Encode,
        Some("decode") => Direction::Decode,
        _ => return Err("invalid operation".into()),
    };
    let mode = match mode.to_str() {
        Some("archive") => Mode::Archive,
        Some("archive-buffered") => Mode::ArchiveBuffered,
        Some("raw-fresh") => Mode::RawFresh,
        Some("raw-reused") => Mode::RawReused,
        _ => return Err("invalid adapter mode".into()),
    };
    let level: i64 = level.to_str().ok_or("invalid level")?.parse()?;
    Encode::new(codec, Some(level))?;
    let iterations: usize = iterations.to_str().ok_or("invalid iteration count")?.parse()?;
    if iterations == 0 {
        return Err("at least one iteration is required".into());
    }
    let settings = Settings {
        codec,
        direction,
        mode,
        level,
        workspace_limit: Limits::default().workspace_bytes,
    };
    let input: Arc<[u8]> = fs::read(input_file)?.into();
    let plain = fs::read(plain_file)?;
    let started = Instant::now();
    let bound = match (codec, direction) {
        (_, Direction::Decode) => plain.len().checked_add(1).ok_or("plaintext is too large")?,
        (Codec::Gzip, Direction::Encode) => {
            input.len().checked_add(input.len() / 8 + 256).ok_or("input is too large")?
        }
        (Codec::Zstd, Direction::Encode) => zstd::zstd_safe::compress_bound(input.len()),
        _ => unreachable!("checked codec"),
    };
    let mut output = Vec::with_capacity(bound);
    if mode == Mode::RawReused && codec == Codec::Gzip && direction == Direction::Decode {
        return Err("raw-reused gzip decoding is unavailable through flate2".into());
    }
    let mut retained = (mode == Mode::RawReused).then(|| RawContext::new(&settings)).transpose()?;
    let setup = started.elapsed().as_nanos();
    let setup_context_bytes = retained.as_ref().and_then(RawContext::retained_context_bytes);
    let mut first_context_bytes = None;

    let mut first = 0;
    let mut warm = Vec::with_capacity(iterations.saturating_sub(1));
    let mut first_writes = 0;
    let mut warm_writes = 0;
    let mut first_output = Vec::new();
    for index in 0..iterations {
        output.clear();
        let started = Instant::now();
        let writes = match mode {
            Mode::Archive | Mode::ArchiveBuffered => run_archive(&settings, &input, &mut output)?,
            Mode::RawFresh => RawContext::new(&settings)?.run(&input, &mut output)?,
            Mode::RawReused => {
                let context = retained.as_mut().expect("reused mode creates a context");
                if index != 0 {
                    context.reset()?;
                }
                context.run(&input, &mut output)?
            }
        };
        let nanos = started.elapsed().as_nanos();
        if index == 0 {
            first = nanos;
            first_context_bytes = retained.as_ref().and_then(RawContext::retained_context_bytes);
            first_writes = writes;
            first_output.clone_from(&output);
        } else {
            warm.push(nanos);
            warm_writes += writes;
            if output != first_output {
                return Err("identical operations produced different output across repetitions".into());
            }
        }
        std::hint::black_box(&output);
    }
    let warm_context_bytes = if iterations > 1 {
        retained.as_ref().and_then(RawContext::retained_context_bytes)
    } else {
        None
    };
    let [setup_context, first_context, warm_context] = [setup_context_bytes, first_context_bytes, warm_context_bytes]
        .map(|bytes| bytes.map_or_else(|| "null".to_owned(), |bytes| bytes.to_string()));
    check_output(&settings, &plain, &input, &output)?;
    fs::write(output_file, &output)?;
    let (io_buffers, sink_copy_bytes) = match (mode, direction) {
        (Mode::ArchiveBuffered, Direction::Encode) => (BUFFER_SIZE, output.len()),
        (Mode::ArchiveBuffered, Direction::Decode) => (2 * BUFFER_SIZE, output.len()),
        (Mode::Archive, _) => (0, output.len()),
        (Mode::RawFresh | Mode::RawReused, _) => (0, 0),
    };
    println!(
        "{{\"setup_ns\":{setup},\"first_ns\":{first},\"warm_ns\":{warm:?},\
        \"input_bytes\":{},\"output_bytes\":{},\"output_capacity_bytes\":{},\
        \"adapter_io_buffer_bytes\":{io_buffers},\"sink_copy_bytes_per_iter\":{sink_copy_bytes},\
        \"first_sink_writes\":{first_writes},\"warm_sink_writes_total\":{warm_writes},\
        \"retained_context_bytes\":[{setup_context},{first_context},{warm_context}]}}",
        input.len(),
        output.len(),
        output.capacity(),
    );
    Ok(())
}
