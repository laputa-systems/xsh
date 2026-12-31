use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use data_encoding::{BASE32, BASE32_NOPAD, BASE64, BASE64_NOPAD};
use std::borrow::Cow;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Arc;

pub(crate) fn len(bytes: &[u8]) -> i64 {
    bytes.len() as i64
}

pub(crate) fn slice_range(
    size: usize,
    offset: i64,
    length: Option<i64>,
    span: Span,
) -> Result<std::ops::Range<usize>, RuntimeError> {
    if offset < 0 {
        return Err(RuntimeError::new("bytes-slice", "offset cannot be negative").with_span(span));
    }
    let offset = offset as usize;
    if offset > size {
        return Err(
            RuntimeError::new("bytes-slice", "offset is past end of byte data").with_span(span),
        );
    }
    let end = match length {
        Some(length) if length < 0 => {
            return Err(
                RuntimeError::new("bytes-slice", "length cannot be negative").with_span(span),
            );
        }
        Some(length) => offset.saturating_add(length as usize).min(size),
        None => size,
    };
    Ok(offset..end)
}

pub(crate) fn chunks(bytes: &[u8], size: i64, span: Span) -> Result<Vec<Value>, RuntimeError> {
    if size <= 0 {
        return Err(
            RuntimeError::new("bytes-chunks", "chunk size must be positive").with_span(span),
        );
    }
    Ok(bytes
        .chunks(size as usize)
        .map(|chunk| Value::Bytes(chunk.to_vec()))
        .collect())
}

pub(crate) fn compare_record(left: &[u8], right: &[u8]) -> Value {
    let mut line = 1_i64;
    let shared_len = left.len().min(right.len());
    for index in 0..shared_len {
        if left[index] != right[index] {
            return compare_fields(
                false,
                index as i64 + 1,
                line,
                i64::from(left[index]),
                i64::from(right[index]),
            );
        }
        if left[index] == b'\n' {
            line += 1;
        }
    }

    if left.len() == right.len() {
        return compare_fields(true, 0, 0, -1, -1);
    }

    compare_fields(
        false,
        shared_len as i64 + 1,
        line,
        left.get(shared_len).map_or(-1, |byte| i64::from(*byte)),
        right.get(shared_len).map_or(-1, |byte| i64::from(*byte)),
    )
}

pub(crate) fn dump(bytes: &[u8], format: &str, span: Span) -> Result<String, RuntimeError> {
    match format {
        "canonical" => Ok(canonical_dump(bytes)),
        "hex-u8" => Ok(radix_dump(bytes, 16)),
        "octal-u8" => Ok(radix_dump(bytes, 8)),
        _ => Err(RuntimeError::new(
            "bytes-dump",
            "dump format must be canonical, hex-u8, or octal-u8",
        )
        .with_span(span)),
    }
}

pub(crate) fn strings(bytes: &[u8], min_len: i64, span: Span) -> Result<Vec<Value>, RuntimeError> {
    if min_len <= 0 {
        return Err(RuntimeError::new("bytes-strings", "min_len must be positive").with_span(span));
    }
    let min_len = min_len as usize;
    let mut output = Vec::new();
    let mut current = Vec::new();
    for byte in bytes {
        if byte.is_ascii_graphic() || *byte == b' ' {
            current.push(*byte);
        } else {
            push_string_run(&mut output, &mut current, min_len);
        }
    }
    push_string_run(&mut output, &mut current, min_len);
    Ok(output)
}

// Arc has no fallible zeroed slice constructor. Box owns a fallibly allocated
// payload, while literals and existing Arc slices keep their original storage.
#[derive(Clone, Debug)]
pub(crate) enum SharedBytes {
    Slice(Arc<[u8]>),
    Buffer(Arc<Box<[u8]>>),
}

impl SharedBytes {
    // The indexed literal codec, map keys and process redirections use Arc slices.
    pub(crate) fn to_arc(&self) -> Arc<[u8]> {
        match self {
            Self::Slice(bytes) => bytes.clone(),
            Self::Buffer(_) => Arc::from(self.as_ref()),
        }
    }

    fn make_mut(&mut self) -> &mut [u8] {
        #[cfg(feature = "native-lex")]
        {
            let shared = match self {
                Self::Slice(bytes) => Arc::strong_count(bytes) > 1,
                Self::Buffer(bytes) => Arc::strong_count(bytes) > 1,
            };
            if shared {
                crate::runtime::eval::native_profile::record_cow(
                    crate::runtime::eval::native_profile::CowKind::BytesCopyOnWrite,
                    1,
                    self.len(),
                );
            }
        }
        match self {
            Self::Slice(bytes) => Arc::make_mut(bytes),
            Self::Buffer(bytes) => Arc::make_mut(bytes).as_mut(),
        }
    }
}

impl std::ops::Deref for SharedBytes {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Slice(bytes) => bytes,
            Self::Buffer(bytes) => bytes,
        }
    }
}

impl AsRef<[u8]> for SharedBytes {
    fn as_ref(&self) -> &[u8] {
        self
    }
}

impl PartialEq for SharedBytes {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl From<Arc<[u8]>> for SharedBytes {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::Slice(bytes)
    }
}

impl From<&[u8]> for SharedBytes {
    fn from(bytes: &[u8]) -> Self {
        Self::Slice(bytes.into())
    }
}

impl From<Vec<u8>> for SharedBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Slice(bytes.into())
    }
}

pub(crate) fn zero_arc(length: i64, span: Span) -> Result<SharedBytes, RuntimeError> {
    let out_of_memory = || {
        RuntimeError::host("bytes-zero", &std::io::Error::from_raw_os_error(libc::ENOMEM))
            .with_span(span)
    };
    if length < 0 {
        return Err(RuntimeError::new("bytes-zero", "length cannot be negative").with_span(span));
    }
    let length = usize::try_from(length).map_err(|_| out_of_memory())?;
    shared_zeroed(length).ok_or_else(out_of_memory)
}

fn shared_zeroed(length: usize) -> Option<SharedBytes> {
    let payload = Box::<[u8]>::try_new_zeroed_slice(length).ok()?;
    // SAFETY: structure(none): the allocation is zeroed and every byte is a valid u8.
    let bytes = unsafe { payload.assume_init() };
    Arc::try_new(bytes).ok().map(SharedBytes::Buffer)
}

fn arc_payload_fits(length: usize) -> bool {
    // An Arc adds its header to the payload. Half the address space is well
    // above any allocatable payload and well below the header overflow bound.
    length <= isize::MAX as usize / 2
}

fn shared_uninit_arc(length: usize) -> Option<Arc<[std::mem::MaybeUninit<u8>]>> {
    arc_payload_fits(length).then(|| Arc::<[u8]>::new_uninit_slice(length))
}

pub(crate) fn concat(chunks: &[&[u8]]) -> Arc<[u8]> {
    let length: usize = chunks.iter().map(|chunk| chunk.len()).sum();
    let mut bytes = shared_uninit_arc(length).expect("concat length fits an Arc allocation");
    let target = Arc::get_mut(&mut bytes).expect("new Arc has no aliases");
    let mut offset = 0;
    for chunk in chunks {
        for (slot, byte) in target[offset..offset + chunk.len()].iter_mut().zip(chunk.iter()) {
            slot.write(*byte);
        }
        offset += chunk.len();
    }
    debug_assert_eq!(offset, length);
    // SAFETY: structure(none): reads no prepared IR; the loop above initialized every slot,
    // and the chunks' lengths sum to `length`.
    unsafe { bytes.assume_init() }
}

pub(crate) fn from_ints(
    mut values: impl ExactSizeIterator<Item = i64>,
    span: Span,
) -> Result<Arc<[u8]>, RuntimeError> {
    let mut bytes = shared_uninit_arc(values.len()).expect("list length fits an Arc allocation");
    let target = Arc::get_mut(&mut bytes).expect("new Arc has no aliases");
    for slot in target {
        let value = values.next().expect("integer iterator shorter than advertised");
        if !(0..=255).contains(&value) {
            return Err(RuntimeError::new(
                "bytes-from-ints",
                "byte values must be between 0 and 255",
            )
            .with_span(span));
        }
        slot.write(value as u8);
    }
    assert!(values.next().is_none(), "integer iterator longer than advertised");
    // SAFETY: structure(none): reads no prepared IR; every slot was written above.
    Ok(unsafe { bytes.assume_init() })
}

pub(crate) fn squeeze(bytes: &[u8], byte: i64, span: Span) -> Result<Arc<[u8]>, RuntimeError> {
    if !(0..=255).contains(&byte) {
        return Err(RuntimeError::new(
            "bytes-squeeze",
            "byte must be between 0 and 255",
        )
        .with_span(span));
    }

    let byte = byte as u8;
    let mut length = 0usize;
    let mut previous_was_target = false;
    for &value in bytes {
        if value == byte {
            if !previous_was_target {
                length += 1;
            }
            previous_was_target = true;
        } else {
            length += 1;
            previous_was_target = false;
        }
    }
    let mut output = shared_uninit_arc(length).expect("squeezed length fits an Arc allocation");
    let target = Arc::get_mut(&mut output).expect("new Arc has no aliases");
    let mut index = 0;
    previous_was_target = false;
    for &value in bytes {
        if value == byte {
            if !previous_was_target {
                target[index].write(value);
                index += 1;
            }
            previous_was_target = true;
        } else {
            target[index].write(value);
            index += 1;
            previous_was_target = false;
        }
    }
    debug_assert_eq!(index, length);
    // SAFETY: structure(none): reads no prepared IR; every slot was written above.
    Ok(unsafe { output.assume_init() })
}

pub(crate) fn repeat_prefix_count(
    bytes: &[u8],
    pattern: &[u8],
    span: Span,
) -> Result<i64, RuntimeError> {
    if pattern.is_empty() {
        return Err(RuntimeError::new(
            "bytes-repeat-prefix-count",
            "pattern must not be empty",
        )
        .with_span(span));
    }

    let count = bytes
        .chunks_exact(pattern.len())
        .take_while(|part| *part == pattern)
        .count();
    i64::try_from(count).map_err(|_| {
        RuntimeError::new(
            "bytes-repeat-prefix-count",
            "repetition count exceeds the supported integer range",
        )
        .with_span(span)
    })
}

pub(crate) fn from_text(text: &str) -> Arc<[u8]> {
    Arc::from(text.as_bytes())
}

pub(crate) fn human(size: i64) -> String {
    if size < 0 {
        return "-".to_string();
    }

    let mut amount = size as f64;
    let mut unit_index = 0usize;
    let units = ["", "K", "M", "G", "T", "P", "E"];
    while amount >= 1024.0 && unit_index + 1 < units.len() {
        amount /= 1024.0;
        unit_index += 1;
    }
    let unit = units[unit_index];
    if unit.is_empty() {
        return format!("{amount:.0}");
    }
    if amount < 10.0 {
        return format!("{amount:.1}{unit}");
    }
    format!("{amount:.0}{unit}")
}

pub(crate) fn pack_int_le(value: i64, width: i64, span: Span) -> Result<Arc<[u8]>, RuntimeError> {
    pack_int(value, width, true, span)
}

pub(crate) fn pack_int_be(value: i64, width: i64, span: Span) -> Result<Arc<[u8]>, RuntimeError> {
    pack_int(value, width, false, span)
}

pub(crate) fn unpack_int_le(
    bytes: &[u8],
    offset: i64,
    width: i64,
    span: Span,
) -> Result<i64, RuntimeError> {
    unpack_int(bytes, offset, width, true, span)
}

pub(crate) fn unpack_int_be(
    bytes: &[u8],
    offset: i64,
    width: i64,
    span: Span,
) -> Result<i64, RuntimeError> {
    unpack_int(bytes, offset, width, false, span)
}

pub(crate) fn with_int_le_arc(
    data: SharedBytes,
    value: i64,
    width: i64,
    offset: i64,
) -> Result<SharedBytes, SharedBytes> {
    with_int_arc(data, value, width, offset, true)
}

pub(crate) fn with_int_be_arc(
    data: SharedBytes,
    value: i64,
    width: i64,
    offset: i64,
) -> Result<SharedBytes, SharedBytes> {
    with_int_arc(data, value, width, offset, false)
}

#[cfg(test)]
pub(crate) fn with_int_le_vec(
    data: Vec<u8>,
    value: i64,
    width: i64,
    offset: i64,
) -> Option<Vec<u8>> {
    with_int_vec(data, value, width, offset, true)
}

#[cfg(test)]
pub(crate) fn with_int_be_vec(
    data: Vec<u8>,
    value: i64,
    width: i64,
    offset: i64,
) -> Option<Vec<u8>> {
    with_int_vec(data, value, width, offset, false)
}

pub(crate) fn with_bytes_arc(
    mut data: SharedBytes,
    offset: i64,
    patch: &[u8],
) -> Result<SharedBytes, SharedBytes> {
    let Some(range) = patch_range(data.len(), offset, patch.len()) else {
        return Err(data);
    };
    let slice = data.make_mut();
    slice[range].copy_from_slice(patch);
    Ok(data)
}

#[cfg(test)]
pub(crate) fn with_bytes_vec(data: Vec<u8>, offset: i64, patch: &[u8]) -> Option<Vec<u8>> {
    let range = patch_range(data.len(), offset, patch.len())?;
    let mut data = data;
    data[range].copy_from_slice(patch);
    Some(data)
}

fn with_int_arc(
    mut data: SharedBytes,
    value: i64,
    width: i64,
    offset: i64,
    little_endian: bool,
) -> Result<SharedBytes, SharedBytes> {
    let Some(write) = int_write(data.len(), value, width, offset, little_endian) else {
        return Err(data);
    };
    let slice = data.make_mut();
    slice[write.offset..write.offset + write.width].copy_from_slice(&write.bytes[..write.width]);
    Ok(data)
}

#[cfg(test)]
fn with_int_vec(
    mut data: Vec<u8>,
    value: i64,
    width: i64,
    offset: i64,
    little_endian: bool,
) -> Option<Vec<u8>> {
    let write = int_write(data.len(), value, width, offset, little_endian)?;
    data[write.offset..write.offset + write.width].copy_from_slice(&write.bytes[..write.width]);
    Some(data)
}

struct IntWrite {
    bytes: [u8; 8],
    width: usize,
    offset: usize,
}

enum IntEncodeFailure {
    Width,
    Range,
}

fn encode_int(
    value: i64,
    width: i64,
    little_endian: bool,
) -> Result<([u8; 8], usize), IntEncodeFailure> {
    let width = int_width(width).ok_or(IntEncodeFailure::Width)?;
    let max = if width == 8 {
        i64::MAX
    } else {
        (1_i64 << (width * 8)) - 1
    };
    if !(0..=max).contains(&value) {
        return Err(IntEncodeFailure::Range);
    }
    let bits = value.cast_unsigned();
    let mut bytes = [0_u8; 8];
    if little_endian {
        bytes[..width].copy_from_slice(&bits.to_le_bytes()[..width]);
    } else {
        bytes[..width].copy_from_slice(&bits.to_be_bytes()[8 - width..]);
    }
    Ok((bytes, width))
}

fn int_write(
    len: usize,
    value: i64,
    width: i64,
    offset: i64,
    little_endian: bool,
) -> Option<IntWrite> {
    let (bytes, width) = encode_int(value, width, little_endian).ok()?;
    let offset = usize::try_from(offset).ok()?;
    if offset.checked_add(width)? > len {
        return None;
    }
    Some(IntWrite {
        bytes,
        width,
        offset,
    })
}

fn patch_range(len: usize, offset: i64, patch_len: usize) -> Option<std::ops::Range<usize>> {
    let offset = usize::try_from(offset).ok()?;
    let end = offset.checked_add(patch_len)?;
    (end <= len).then_some(offset..end)
}

pub(crate) fn read_int_le(bytes: &[u8], offset: i64, width: i64) -> Option<i64> {
    read_int_bits(bytes, offset, width, true).ok()
}

pub(crate) fn read_int_be(bytes: &[u8], offset: i64, width: i64) -> Option<i64> {
    read_int_bits(bytes, offset, width, false).ok()
}

pub(crate) fn read_signed(bytes: &[u8], offset: i64, width: i64, endian: &str) -> Option<i64> {
    read_int_signed_bits(bytes, offset, width, endian).ok()
}

#[derive(Clone, Copy)]
enum FloatFormat {
    Binary16,
    BFloat16,
    Binary32,
    Binary64,
}

impl FloatFormat {
    fn width(self) -> usize {
        match self {
            Self::Binary16 | Self::BFloat16 => 2,
            Self::Binary32 => 4,
            Self::Binary64 => 8,
        }
    }
}

fn float_layout(
    format: &str,
    endian: &str,
    kind: &'static str,
    span: Span,
) -> Result<(FloatFormat, bool), RuntimeError> {
    let format = match format {
        "binary16" => FloatFormat::Binary16,
        "bfloat16" => FloatFormat::BFloat16,
        "binary32" => FloatFormat::Binary32,
        "binary64" => FloatFormat::Binary64,
        _ => {
            return Err(RuntimeError::new(
                kind,
                "format must be binary16, bfloat16, binary32, or binary64",
            )
            .with_span(span));
        }
    };
    Ok((format, is_little_endian(endian, kind, span)?))
}

fn parse_endian(endian: &str) -> Option<bool> {
    match endian {
        "little" => Some(true),
        "big" => Some(false),
        _ => None,
    }
}

fn is_little_endian(endian: &str, kind: &'static str, span: Span) -> Result<bool, RuntimeError> {
    parse_endian(endian).ok_or_else(|| RuntimeError::new(kind, INVALID_ENDIAN).with_span(span))
}

pub(crate) fn pack_signed(
    value: i64,
    width: i64,
    endian: &str,
    span: Span,
) -> Result<Arc<[u8]>, RuntimeError> {
    let width = checked_int_width(width, "bytes-pack", span)?;
    let little = is_little_endian(endian, "bytes-pack", span)?;
    let shift = (8 - width) * 8;
    if !((i64::MIN >> shift)..=(i64::MAX >> shift)).contains(&value) {
        return Err(RuntimeError::new("bytes-pack", "signed value does not fit in requested width")
            .with_span(span));
    }
    Ok(encode_bits(value.cast_unsigned(), width, little))
}

/// Adds blocks of signed samples and scales the sum. A sample outside the
/// range of its width is held at the nearest end of it.
pub(crate) fn mix_signed(
    blocks: &[&[u8]],
    gain: f64,
    width: i64,
    endian: &str,
    span: Span,
) -> Result<Vec<u8>, RuntimeError> {
    let refused = |message: &str| RuntimeError::new("bytes-mix", message).with_span(span);
    // Binary64 holds every sum of samples up to 4 bytes wide exactly.
    let width = match width {
        1 | 2 | 4 => width as usize,
        _ => return Err(refused("sample width must be 1, 2, or 4 bytes")),
    };
    let little = is_little_endian(endian, "bytes-mix", span)?;
    if !gain.is_finite() {
        return Err(refused("gain must be finite"));
    }
    let len = blocks.first().map_or(0, |block| block.len());
    if blocks.iter().any(|block| block.len() != len) {
        return Err(refused("blocks must have the same length"));
    }
    if len % width != 0 {
        return Err(refused("blocks must hold whole samples"));
    }
    let bits = 8 * width as u32;
    let (least, most) = (i64::MIN >> (64 - bits), i64::MAX >> (64 - bits));
    let mut mixed = Vec::with_capacity(len);
    for at in (0..len).step_by(width) {
        let sum: i64 = blocks.iter().map(|block| signed_sample(&block[at..at + width], little)).sum();
        let sample = ((sum as f64 * gain).round() as i64).clamp(least, most);
        if little {
            mixed.extend_from_slice(&sample.to_le_bytes()[..width]);
        } else {
            mixed.extend_from_slice(&sample.to_be_bytes()[8 - width..]);
        }
    }
    Ok(mixed)
}

fn signed_sample(sample: &[u8], little: bool) -> i64 {
    match (sample, little) {
        (&[only], _) => i64::from(only as i8),
        (&[a, b], true) => i64::from(i16::from_le_bytes([a, b])),
        (&[a, b], false) => i64::from(i16::from_be_bytes([a, b])),
        (&[a, b, c, d], true) => i64::from(i32::from_le_bytes([a, b, c, d])),
        (&[a, b, c, d], false) => i64::from(i32::from_be_bytes([a, b, c, d])),
        _ => unreachable!("sample width was checked"),
    }
}

pub(crate) fn unpack_signed(
    bytes: &[u8],
    offset: i64,
    width: i64,
    endian: &str,
    span: Span,
) -> Result<i64, RuntimeError> {
    read_int_signed_bits(bytes, offset, width, endian)
        .map_err(|failure| failure.error("bytes-unpack", span))
}

// Round directly from binary64. Going through binary32 rounds some values
// just above or below a 16-bit midpoint to the midpoint itself.
fn narrow_float(value: f64, fraction_bits: u32) -> u64 {
    let bits = value.to_bits();
    let sign = (bits >> 48) & 0x8000;
    let infinity = (0x7fff_u64 >> fraction_bits) << fraction_bits;
    if value.is_nan() {
        return infinity | (1 << (fraction_bits - 1));
    }
    let bias = (1 << (14 - fraction_bits)) - 1;
    let exponent = ((bits >> 52) & 0x7ff) + bias;
    if exponent > 1023 + 2 * bias {
        return sign | infinity;
    }
    if exponent + u64::from(fraction_bits) < 1023 {
        return sign;
    }
    let significand = (bits & ((1 << 52) - 1)) | (1 << 52);
    let shift = 52 - u64::from(fraction_bits) + 1024_u64.saturating_sub(exponent);
    let retained = significand >> shift;
    let remainder = significand & ((1 << shift) - 1);
    let halfway = 1 << (shift - 1);
    let increment = remainder > halfway || (remainder == halfway && retained & 1 != 0);
    let base = exponent.saturating_sub(1024) << fraction_bits;
    sign | (base + retained + u64::from(increment))
}

pub(crate) fn pack_float(
    value: f64,
    format: &str,
    endian: &str,
    span: Span,
) -> Result<Arc<[u8]>, RuntimeError> {
    let (format, little_endian) = float_layout(format, endian, "bytes-pack-float", span)?;
    let width = format.width();
    let bits = match format {
        FloatFormat::Binary16 => narrow_float(value, 10),
        FloatFormat::BFloat16 => narrow_float(value, 7),
        FloatFormat::Binary32 if value.is_nan() => 0x7fc0_0000,
        FloatFormat::Binary32 => u64::from((value as f32).to_bits()),
        FloatFormat::Binary64 if value.is_nan() => 0x7ff8_0000_0000_0000,
        FloatFormat::Binary64 => value.to_bits(),
    };
    Ok(encode_bits(bits, width, little_endian))
}

fn encode_bits(bits: u64, width: usize, little_endian: bool) -> Arc<[u8]> {
    if little_endian {
        Arc::from(&bits.to_le_bytes()[..width])
    } else {
        Arc::from(&bits.to_be_bytes()[8 - width..])
    }
}

pub(crate) fn unpack_float(
    bytes: &[u8],
    offset: i64,
    format: &str,
    endian: &str,
    span: Span,
) -> Result<f64, RuntimeError> {
    let kind = "bytes-unpack-float";
    let (format, little_endian) = float_layout(format, endian, kind, span)?;
    let width = format.width();
    if offset < 0 {
        return Err(RuntimeError::new(kind, "offset cannot be negative").with_span(span));
    }
    let offset = usize::try_from(offset)
        .map_err(|_| RuntimeError::new(kind, "offset is outside byte data").with_span(span))?;
    let end = offset.checked_add(width).ok_or_else(|| {
        RuntimeError::new(kind, "requested float extends past end of byte data").with_span(span)
    })?;
    let data = bytes.get(offset..end).ok_or_else(|| {
        RuntimeError::new(kind, "requested float extends past end of byte data").with_span(span)
    })?;

    let bits = match width {
        2 => {
            let raw: [u8; 2] = data.try_into().expect("validated binary16 width");
            (if little_endian { u16::from_le_bytes(raw) } else { u16::from_be_bytes(raw) }) as u64
        }
        4 => {
            let raw: [u8; 4] = data.try_into().expect("validated binary32 width");
            (if little_endian { u32::from_le_bytes(raw) } else { u32::from_be_bytes(raw) }) as u64
        }
        8 => {
            let raw: [u8; 8] = data.try_into().expect("validated binary64 width");
            if little_endian { u64::from_le_bytes(raw) } else { u64::from_be_bytes(raw) }
        }
        _ => unreachable!("format width validated above"),
    };

    Ok(match format {
        FloatFormat::Binary16 => f64::from(f32::from_bits(binary16_to_binary32(bits as u16))),
        FloatFormat::BFloat16 => f64::from(f32::from_bits((bits as u32) << 16)),
        FloatFormat::Binary32 => f64::from(f32::from_bits(bits as u32)),
        FloatFormat::Binary64 => f64::from_bits(bits),
    })
}

// Expand the IEEE binary16 exponent and fraction into binary32 before widening
// to f64, preserving subnormal values, infinities, signed zero, and NaNs.
fn binary16_to_binary32(bits: u16) -> u32 {
    let sign = u32::from(bits & 0x8000) << 16;
    let exponent = (bits >> 10) & 0x1f;
    let fraction = u32::from(bits & 0x03ff);
    match exponent {
        0 if fraction == 0 => sign,
        0 => {
            let mut normalized = fraction;
            let mut exponent = -14_i32;
            while normalized & 0x0400 == 0 {
                normalized <<= 1;
                exponent -= 1;
            }
            normalized &= 0x03ff;
            sign | (((exponent + 127) as u32) << 23) | (normalized << 13)
        }
        0x1f => sign | (0xff << 23) | (fraction << 13),
        _ => sign | (((i32::from(exponent) - 15 + 127) as u32) << 23) | (fraction << 13),
    }
}

// Check the opened descriptor so changing a pathname cannot substitute a
// device after validation. Nonblocking opens keep FIFO guards from hanging.
fn guard_regular_file(
    file: &std::fs::File,
    regular: bool,
    kind: &str,
    span: Span,
) -> Result<(), RuntimeError> {
    if regular {
        let metadata = file.metadata()
            .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
        if !metadata.is_file() {
            return Err(RuntimeError::host(kind,
                &std::io::Error::from_raw_os_error(libc::ENOTSUP)).with_span(span));
        }
    }
    Ok(())
}

pub(crate) fn read_at(
    path: PathBuf,
    offset: i64,
    length: i64,
    regular: bool,
    span: Span,
) -> Result<SharedBytes, RuntimeError> {
    let kind = "bytes-read-at";
    if offset < 0 {
        return Err(RuntimeError::new(kind, "offset cannot be negative").with_span(span));
    }
    let length = usize::try_from(length)
        .map_err(|_| RuntimeError::new(kind, "length must fit a non-negative byte count").with_span(span))?;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(if regular { libc::O_NONBLOCK } else { 0 })
        .open(&path)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    guard_regular_file(&file, regular, kind, span)?;
    file.seek(SeekFrom::Start(offset as u64))
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    let mut data = shared_zeroed(length).ok_or_else(|| {
        RuntimeError::host(kind, &std::io::Error::from_raw_os_error(libc::ENOMEM)).with_span(span)
    })?;
    file.read_exact(data.make_mut())
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    Ok(data)
}

// Mutating byte operations reject symlinks at open, rather than checking a
// pathname that another process could replace before the descriptor is opened.
fn open_byte_output(
    path: &PathBuf,
    create: bool,
    regular: bool,
    kind: &str,
    span: Span,
) -> Result<std::fs::File, RuntimeError> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(create)
        .custom_flags(libc::O_NOFOLLOW | if regular { libc::O_NONBLOCK } else { 0 })
        .open(path)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    guard_regular_file(&file, regular, kind, span)?;
    Ok(file)
}

pub(crate) fn write_at(
    path: PathBuf,
    offset: i64,
    data: &[u8],
    create: bool,
    regular: bool,
    span: Span,
) -> Result<i64, RuntimeError> {
    let kind = "bytes-write-at";
    if offset < 0 {
        return Err(RuntimeError::new(kind, "offset cannot be negative").with_span(span));
    }
    let mut file = open_byte_output(&path, create, regular, kind, span)?;
    file.seek(SeekFrom::Start(offset as u64))
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    file.write_all(data)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    Ok(data.len() as i64)
}

pub(crate) fn zero_at(
    path: PathBuf,
    offset: i64,
    length: i64,
    create: bool,
    regular: bool,
    span: Span,
) -> Result<i64, RuntimeError> {
    let kind = "bytes-zero-at";
    if offset < 0 || length < 0 {
        return Err(RuntimeError::new(kind, "offset and length cannot be negative").with_span(span));
    }
    let mut file = open_byte_output(&path, create, regular, kind, span)?;
    file.seek(SeekFrom::Start(offset as u64))
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    let zeros = [0_u8; 65_536];
    let mut remaining = length as u64;
    while remaining > 0 {
        let count = remaining.min(zeros.len() as u64) as usize;
        file.write_all(&zeros[..count])
            .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
        remaining -= count as u64;
    }
    Ok(length)
}

pub(crate) fn resize(
    path: PathBuf,
    size: i64,
    create: bool,
    exclusive: bool,
    regular: bool,
    span: Span,
) -> Result<(), RuntimeError> {
    let kind = "bytes-resize";
    if size < 0 {
        return Err(RuntimeError::new(kind, "size cannot be negative").with_span(span));
    }
    if exclusive && !create {
        return Err(RuntimeError::new(kind, "exclusive requires create: true").with_span(span));
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(create)
        .create_new(exclusive)
        .custom_flags(libc::O_NOFOLLOW | if regular { libc::O_NONBLOCK } else { 0 })
        .open(&path)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))?;
    guard_regular_file(&file, regular, kind, span)?;
    file.set_len(size as u64)
        .map_err(|error| RuntimeError::host(kind, &error).with_span(span))
}

fn pack_int(
    value: i64,
    width: i64,
    little_endian: bool,
    span: Span,
) -> Result<Arc<[u8]>, RuntimeError> {
    match encode_int(value, width, little_endian) {
        Ok((bytes, width)) => Ok(Arc::from(&bytes[..width])),
        Err(IntEncodeFailure::Width) => {
            Err(RuntimeError::new("bytes-pack", INVALID_INT_WIDTH).with_span(span))
        }
        Err(IntEncodeFailure::Range) => Err(RuntimeError::new(
            "bytes-pack",
            "value does not fit in requested width",
        )
        .with_span(span)),
    }
}

fn unpack_int(
    bytes: &[u8],
    offset: i64,
    width: i64,
    little_endian: bool,
    span: Span,
) -> Result<i64, RuntimeError> {
    read_int_bits(bytes, offset, width, little_endian)
        .map_err(|failure| failure.error("bytes-unpack", span))
}

#[derive(Clone, Copy)]
enum UnpackFailure {
    NegativeOffset,
    InvalidWidth,
    OutOfBounds,
    InvalidEndian,
}

impl UnpackFailure {
    fn error(self, kind: &'static str, span: Span) -> RuntimeError {
        let message = match self {
            Self::NegativeOffset => "offset cannot be negative",
            Self::InvalidWidth => INVALID_INT_WIDTH,
            Self::OutOfBounds => "requested integer extends past end of byte data",
            Self::InvalidEndian => INVALID_ENDIAN,
        };
        RuntimeError::new(kind, message).with_span(span)
    }
}

const INVALID_INT_WIDTH: &str = "width must be 1, 2, 4, or 8";
const INVALID_ENDIAN: &str = "endian must be little or big";

fn read_int_bits(
    bytes: &[u8],
    offset: i64,
    width: i64,
    little_endian: bool,
) -> Result<i64, UnpackFailure> {
    if offset < 0 {
        return Err(UnpackFailure::NegativeOffset);
    }
    let width = int_width(width).ok_or(UnpackFailure::InvalidWidth)?;
    let offset = offset as usize;
    let end = offset.saturating_add(width);
    if end > bytes.len() {
        return Err(UnpackFailure::OutOfBounds);
    }
    let mut raw = [0_u8; 8];
    if little_endian {
        raw[..width].copy_from_slice(&bytes[offset..end]);
        Ok(u64::from_le_bytes(raw) as i64)
    } else {
        raw[8 - width..].copy_from_slice(&bytes[offset..end]);
        Ok(u64::from_be_bytes(raw) as i64)
    }
}

fn read_int_signed_bits(
    bytes: &[u8],
    offset: i64,
    width: i64,
    endian: &str,
) -> Result<i64, UnpackFailure> {
    let little = parse_endian(endian).ok_or(UnpackFailure::InvalidEndian)?;
    let bits = read_int_bits(bytes, offset, width, little)?;
    let shift = (8 - width) * 8;
    Ok((bits << shift) >> shift)
}

fn int_width(width: i64) -> Option<usize> {
    match width {
        1 | 2 | 4 | 8 => Some(width as usize),
        _ => None,
    }
}

fn checked_int_width(width: i64, kind: &str, span: Span) -> Result<usize, RuntimeError> {
    int_width(width)
        .ok_or_else(|| RuntimeError::new(kind, INVALID_INT_WIDTH).with_span(span))
}

pub(crate) fn copy_blocks(
    source: PathBuf,
    dest: PathBuf,
    block_size: i64,
    count: Option<i64>,
    skip: i64,
    seek: i64,
    overwrite: bool,
    span: Span,
) -> Result<Value, RuntimeError> {
    if block_size <= 0 {
        return Err(RuntimeError::new("bytes-copy", "block_size must be positive").with_span(span));
    }
    if let Some(count) = count
        && count < 0
    {
        return Err(RuntimeError::new("bytes-copy", "count cannot be negative").with_span(span));
    }
    if skip < 0 {
        return Err(RuntimeError::new("bytes-copy", "skip cannot be negative").with_span(span));
    }
    if seek < 0 {
        return Err(RuntimeError::new("bytes-copy", "seek cannot be negative").with_span(span));
    }

    let source_metadata = std::fs::symlink_metadata(&source)
        .map_err(|error| RuntimeError::host("bytes-copy", &error).with_span(span))?;
    if !source_metadata.file_type().is_file() {
        return Err(
            RuntimeError::new("bytes-copy", "source is not a regular file").with_span(span),
        );
    }
    if let Ok(dest_metadata) = std::fs::symlink_metadata(&dest) {
        if dest_metadata.file_type().is_symlink() {
            return Err(RuntimeError::new("bytes-copy", "destination is a symlink").with_span(span));
        }
        if !overwrite {
            return Err(RuntimeError::new("bytes-copy", "destination exists").with_span(span));
        }
    }

    let mut input = std::fs::File::open(&source)
        .map_err(|error| RuntimeError::host("bytes-copy", &error).with_span(span))?;
    input
        .seek(SeekFrom::Start(
            (skip as u64).saturating_mul(block_size as u64),
        ))
        .map_err(|error| RuntimeError::host("bytes-copy", &error).with_span(span))?;

    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .create_new(!overwrite)
        .truncate(overwrite)
        .open(&dest)
        .map_err(|error| RuntimeError::host("bytes-copy", &error).with_span(span))?;
    output
        .seek(SeekFrom::Start(
            (seek as u64).saturating_mul(block_size as u64),
        ))
        .map_err(|error| RuntimeError::host("bytes-copy", &error).with_span(span))?;

    let mut buffer = vec![0_u8; block_size as usize];
    let mut copied = 0_i64;
    let mut blocks = 0_i64;
    loop {
        if count.is_some_and(|limit| blocks >= limit) {
            break;
        }
        let read = input
            .read(&mut buffer)
            .map_err(|error| RuntimeError::host("bytes-copy", &error).with_span(span))?;
        if read == 0 {
            break;
        }
        output
            .write_all(&buffer[..read])
            .map_err(|error| RuntimeError::host("bytes-copy", &error).with_span(span))?;
        copied += read as i64;
        blocks += 1;
        if read < buffer.len() {
            break;
        }
    }

    Ok(Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("bytes"), Value::Int(copied)),
        (Arc::from("blocks"), Value::Int(blocks)),
    ])))
}

pub(crate) fn copy_file(
    source: PathBuf,
    dest: PathBuf,
    source_offset: i64,
    dest_offset: i64,
    length: Option<i64>,
    create: bool,
    truncate: bool,
    span: Span,
) -> Result<Value, RuntimeError> {
    if source_offset < 0 {
        return Err(
            RuntimeError::new("bytes-copy-file", "source_offset cannot be negative")
                .with_span(span),
        );
    }
    if dest_offset < 0 {
        return Err(
            RuntimeError::new("bytes-copy-file", "dest_offset cannot be negative").with_span(span),
        );
    }
    if let Some(length) = length
        && length < 0
    {
        return Err(
            RuntimeError::new("bytes-copy-file", "length cannot be negative").with_span(span),
        );
    }

    let source_metadata = std::fs::symlink_metadata(&source)
        .map_err(|error| RuntimeError::host("bytes-copy-file", &error).with_span(span))?;
    if !source_metadata.file_type().is_file() {
        return Err(
            RuntimeError::new("bytes-copy-file", "source is not a regular file").with_span(span),
        );
    }
    if let Ok(dest_metadata) = std::fs::symlink_metadata(&dest)
        && dest_metadata.file_type().is_symlink()
    {
        return Err(
            RuntimeError::new("bytes-copy-file", "destination is a symlink").with_span(span),
        );
    }

    let mut input = std::fs::File::open(&source)
        .map_err(|error| RuntimeError::host("bytes-copy-file", &error).with_span(span))?;
    input
        .seek(SeekFrom::Start(source_offset as u64))
        .map_err(|error| RuntimeError::host("bytes-copy-file", &error).with_span(span))?;

    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create(create)
        .truncate(truncate)
        .open(&dest)
        .map_err(|error| RuntimeError::host("bytes-copy-file", &error).with_span(span))?;
    output
        .seek(SeekFrom::Start(dest_offset as u64))
        .map_err(|error| RuntimeError::host("bytes-copy-file", &error).with_span(span))?;

    let copied = match length {
        Some(length) => std::io::copy(&mut input.take(length as u64), &mut output),
        None => std::io::copy(&mut input, &mut output),
    }
    .map_err(|error| RuntimeError::host("bytes-copy-file", &error).with_span(span))?;

    Ok(Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("bytes"), Value::Int(copied as i64)),
        (
            Arc::from("blocks"),
            Value::Int(((copied as i64).saturating_add(511)) / 512),
        ),
    ])))
}

fn compare_fields(equal: bool, byte: i64, line: i64, left: i64, right: i64) -> Value {
    Value::Record(crate::runtime::value::RecordMap::from([
        (Arc::from("equal"), Value::Bool(equal)),
        (Arc::from("byte"), Value::Int(byte)),
        (Arc::from("line"), Value::Int(line)),
        (Arc::from("left"), Value::Int(left)),
        (Arc::from("right"), Value::Int(right)),
    ]))
}

pub(crate) fn base32_encode(bytes: &[u8]) -> String {
    BASE32.encode(bytes)
}

pub(crate) fn base32_decode(text: &str) -> Result<Vec<u8>, String> {
    let data: Cow<'_, [u8]> = if text.bytes().any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_lowercase()) {
        Cow::Owned(
            text.bytes()
                .filter(|byte| !byte.is_ascii_whitespace())
                .map(|byte| byte.to_ascii_uppercase())
                .collect(),
        )
    } else {
        Cow::Borrowed(text.as_bytes())
    };
    if data.contains(&b'=') {
        BASE32
            .decode(data.as_ref())
            .map_err(|error| format!("invalid base32: {error}"))
    } else {
        BASE32_NOPAD
            .decode(data.as_ref())
            .map_err(|error| format!("invalid base32: {error}"))
    }
}

pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(TABLE[(byte >> 4) as usize] as char);
        output.push(TABLE[(byte & 0x0f) as usize] as char);
    }
    output
}

pub(crate) fn base64_encode(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}

pub(crate) fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let data: Cow<'_, [u8]> = if text.bytes().any(|byte| byte.is_ascii_whitespace()) {
        Cow::Owned(
            text.bytes()
                .filter(|byte| !byte.is_ascii_whitespace())
                .collect(),
        )
    } else {
        Cow::Borrowed(text.as_bytes())
    };
    if data.contains(&b'=') {
        BASE64
            .decode(data.as_ref())
            .map_err(|error| format!("invalid base64: {error}"))
    } else {
        BASE64_NOPAD
            .decode(data.as_ref())
            .map_err(|error| format!("invalid base64: {error}"))
    }
}

fn canonical_dump(bytes: &[u8]) -> String {
    let mut output = String::new();
    for (index, chunk) in bytes.chunks(16).enumerate() {
        let offset = index * 16;
        output.push_str(&format!("{offset:08x}  "));
        for column in 0..16 {
            if column == 8 {
                output.push(' ');
            }
            match chunk.get(column) {
                Some(byte) => output.push_str(&format!("{byte:02x} ")),
                None => output.push_str("   "),
            }
        }
        output.push(' ');
        output.push('|');
        for byte in chunk {
            if byte.is_ascii_graphic() || *byte == b' ' {
                output.push(char::from(*byte));
            } else {
                output.push('.');
            }
        }
        output.push_str("|\n");
    }
    output.push_str(&format!("{:08x}", bytes.len()));
    output
}

fn radix_dump(bytes: &[u8], radix: u32) -> String {
    let mut output = String::new();
    for (index, chunk) in bytes.chunks(16).enumerate() {
        if index > 0 {
            output.push('\n');
        }
        output.push_str(&format!("{:07o}", index * 16));
        for byte in chunk {
            if radix == 16 {
                output.push_str(&format!(" {byte:02x}"));
            } else {
                output.push_str(&format!(" {byte:03o}"));
            }
        }
    }
    if bytes.is_empty() {
        output.push_str("0000000");
    }
    output
}

fn push_string_run(output: &mut Vec<Value>, current: &mut Vec<u8>, min_len: usize) {
    if current.len() >= min_len {
        let text = String::from_utf8(std::mem::take(current)).expect("ASCII printable run");
        output.push(Value::Str(text.into()));
    } else {
        current.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceId;
    use crate::symbol::SymbolOwner;

    fn test_span() -> Span {
        Span::new(SourceId::new(0), 0, 0)
    }

    #[test]
    fn float16_encodings_and_rounding_boundaries() {
        for (format, nan, infinity) in [("binary16", 0x7e00, 0x7c00), ("bfloat16", 0x7fc0, 0x7f80)] {
            let decode = |bits: u16| {
                unpack_float(&bits.to_be_bytes(), 0, format, "big", test_span()).unwrap()
            };
            let check = |value: f64, expected: u16| {
                let bytes = pack_float(value, format, "little", test_span()).unwrap();
                assert_eq!(bytes.as_ref(), expected.to_le_bytes().as_slice(), "{format} {value:?}");
            };
            for bits in 0..=u16::MAX {
                let value = decode(bits);
                check(value, if value.is_nan() { nan } else { bits });
            }
            for lower in 0..infinity {
                let upper = lower + 1;
                let midpoint = if upper == infinity {
                    decode(lower) + (decode(lower) - decode(lower - 1)) / 2.0
                } else {
                    (decode(lower) + decode(upper)) / 2.0
                };
                check(midpoint.next_down(), lower);
                check(midpoint, lower + (lower & 1));
                check(midpoint.next_up(), upper);
            }
        }
    }

    #[test]
    fn optional_integer_reads_match_unpack_and_return_none_on_failure() {
        assert_eq!(read_int_le(b"\xff", 0, 1), Some(255));
        assert_eq!(read_int_le(b"\xff\xff\xff\xff\xff\xff\xff\xff", 0, 8), Some(-1));
        assert_eq!(read_int_be(b"\x80\0", 0, 2), Some(0x8000));
        assert_eq!(read_signed(b"\x80\0", 0, 2, "big"), Some(-32768));
        assert_eq!(read_int_le(b"\x80", 0, 1), Some(128));
        assert_eq!(read_int_le(b"\x80", 0, 2), None);
        assert_eq!(read_int_le(b"\x80", -1, 1), None);
        assert_eq!(read_int_le(b"\x80", 0, 3), None);
        assert_eq!(read_signed(b"\x80", 0, 1, "native"), None);

        let data = b"\x80\xff\x7f\0\x01\x02\x03\x04\xfe\xdc\xba\x98\x76\x54\x32\x10";
        for offset in -2..=20 {
            for width in [0, 1, 2, 3, 4, 8, 16] {
                assert_eq!(
                    read_int_le(data, offset, width),
                    unpack_int_le(data, offset, width, test_span()).ok()
                );
                assert_eq!(
                    read_int_be(data, offset, width),
                    unpack_int_be(data, offset, width, test_span()).ok()
                );
                for endian in ["little", "big", "native"] {
                    assert_eq!(
                        read_signed(data, offset, width, endian),
                        unpack_signed(data, offset, width, endian, test_span()).ok()
                    );
                }
            }
        }
    }

    fn spliced(data: &[u8], offset: i64, patch: &[u8]) -> Option<Vec<u8>> {
        let offset = usize::try_from(offset).ok()?;
        let end = offset.checked_add(patch.len())?;
        if end > data.len() {
            return None;
        }
        let mut output = data.to_vec();
        output[offset..end].copy_from_slice(patch);
        Some(output)
    }

    #[test]
    fn in_place_byte_writes_match_pack_and_splice() {
        let data = SharedBytes::from(&b"\x80\xff\x7f\0\x01\x02\x03\x04"[..]);
        for value in [
            0,
            1,
            255,
            256,
            65535,
            65536,
            4_294_967_295,
            i64::MAX,
            -1,
        ] {
            for width in [0, 1, 2, 3, 4, 8, 16] {
                for offset in [-1, 0, 1, 2, 3, 4, 8, 9] {
                    let expected_le = pack_int_le(value, width, test_span())
                        .ok()
                        .and_then(|encoded| spliced(&data, offset, &encoded));
                    let expected_be = pack_int_be(value, width, test_span())
                        .ok()
                        .and_then(|encoded| spliced(&data, offset, &encoded));
                    let actual_le = with_int_le_arc(data.clone(), value, width, offset)
                        .ok()
                        .map(|bytes| bytes.to_vec());
                    let actual_be = with_int_be_arc(data.clone(), value, width, offset)
                        .ok()
                        .map(|bytes| bytes.to_vec());
                    assert_eq!(actual_le, expected_le, "le value={value} width={width} offset={offset}");
                    assert_eq!(actual_be, expected_be, "be value={value} width={width} offset={offset}");
                    assert_eq!(
                        with_int_le_vec(data.to_vec(), value, width, offset),
                        expected_le,
                        "vec le value={value} width={width} offset={offset}"
                    );
                    assert_eq!(
                        with_int_be_vec(data.to_vec(), value, width, offset),
                        expected_be,
                        "vec be value={value} width={width} offset={offset}"
                    );
                }
            }
        }
        for offset in [-1, 0, 1, 2, 3, 4, 8, 9] {
            for patch in [b"".as_slice(), b"a", b"ab", b"\x01\x02\x03\x04"] {
                let expected = spliced(&data, offset, patch);
                assert_eq!(
                    with_bytes_arc(data.clone(), offset, patch).ok().map(|bytes| bytes.to_vec()),
                    expected,
                    "arc offset={offset} patch={patch:?}"
                );
                assert_eq!(
                    with_bytes_vec(data.to_vec(), offset, patch),
                    expected,
                    "vec offset={offset} patch={patch:?}"
                );
            }
        }
    }

    #[test]
    fn in_place_byte_writes_copy_only_on_shared_storage_and_leave_failures_untouched() {
        let unique = SharedBytes::from(&b"\0\0\0\0"[..]);
        let pointer = unique.as_ptr();
        let patched = with_int_le_arc(unique, 0x1122_3344, 4, 0).expect("valid write");
        assert_eq!(patched.as_ptr(), pointer);
        assert_eq!(&*patched, b"\x44\x33\x22\x11");

        let shared = SharedBytes::from(&b"\0\0\0\0"[..]);
        let alias = shared.clone();
        let pointer = shared.as_ptr();
        let patched = with_int_be_arc(shared, 65535, 2, 1).expect("valid write");
        assert_ne!(patched.as_ptr(), pointer);
        assert_eq!(&*patched, b"\0\xff\xff\0");
        assert_eq!(&*alias, b"\0\0\0\0");

        let unique = SharedBytes::from(&b"abcd"[..]);
        let pointer = unique.as_ptr();
        let patched = with_bytes_arc(unique, 1, b"XY").expect("valid patch");
        assert_eq!(patched.as_ptr(), pointer);
        assert_eq!(&*patched, b"aXYd");

        let shared = SharedBytes::from(&b"abcd"[..]);
        let alias = shared.clone();
        let pointer = shared.as_ptr();
        let patched = with_bytes_arc(shared, 1, b"XY").expect("valid patch");
        assert_ne!(patched.as_ptr(), pointer);
        assert_eq!(&*patched, b"aXYd");
        assert_eq!(&*alias, b"abcd");

        let original = SharedBytes::from(&b"\x01\x02"[..]);
        let pointer = original.as_ptr();
        let failed = with_int_le_arc(original, 1, 4, 0).expect_err("short buffer");
        assert_eq!(failed.as_ptr(), pointer);
        assert_eq!(&*failed, b"\x01\x02");
        let failed = with_int_be_arc(failed.clone(), 256, 1, 0).expect_err("value too wide");
        assert_eq!(&*failed, b"\x01\x02");
        let failed = with_bytes_arc(failed.clone(), 1, b"xyz").expect_err("patch too long");
        assert_eq!(&*failed, b"\x01\x02");

        let unique = SharedBytes::from(b"abc".as_slice());
        let pointer = unique.as_ptr();
        let unchanged = with_bytes_arc(unique, 3, b"").expect("empty patch at end");
        assert_eq!(unchanged.as_ptr(), pointer);
        assert_eq!(&*unchanged, b"abc");
        assert!(with_bytes_vec(b"abc".to_vec(), 4, b"").is_none());
        assert_eq!(with_bytes_vec(b"abc".to_vec(), 1, b""), Some(b"abc".to_vec()));
    }

    #[test]
    fn read_at_reports_allocation_refusal_before_reading() {
        let span = test_span();
        let path = std::env::current_exe().unwrap();
        let error = read_at(path, 0, i64::MAX, true, span).unwrap_err();
        assert_eq!(error.kind, "bytes-read-at");
        assert_eq!(error.errno(), Some(i64::from(libc::ENOMEM)));
        assert_eq!(error.span, Some(span));
    }

    #[test]
    fn zero_arc_preserves_zero_fill_and_errors() {
        let span = test_span();
        let length = 1usize << 20;
        let bytes = zero_arc(length as i64, span).expect("zeroed shared bytes");
        assert_eq!(bytes.len(), length);
        assert!(bytes.iter().all(|byte| *byte == 0));

        let error = zero_arc(-1, span).expect_err("negative length");
        assert_eq!(error.kind, "bytes-zero");
        assert_eq!(error.message, "length cannot be negative");
        assert_eq!(error.span, Some(span));
        let error = zero_arc(i64::MAX, span).expect_err("unaddressable length");
        assert_eq!(error.kind, "bytes-zero");
        assert_eq!(error.errno(), Some(i64::from(libc::ENOMEM)));
        assert_eq!(error.span, Some(span));
        assert_eq!(&*zero_arc(0, span).expect("empty"), b"");
        assert_eq!(&*zero_arc(3, span).expect("small"), b"\0\0\0");
    }

    #[test]
    #[should_panic(expected = "integer iterator shorter than advertised")]
    fn from_ints_rejects_an_incorrect_size_before_assuming_initialization() {
        struct Short;
        impl Iterator for Short {
            type Item = i64;
            fn next(&mut self) -> Option<i64> { None }
            fn size_hint(&self) -> (usize, Option<usize>) { (1, Some(1)) }
        }
        impl ExactSizeIterator for Short {}
        let _ = from_ints(Short, test_span());
    }

    #[test]
    fn byte_constructors_preserve_values_in_shared_bytes() {
        let span = test_span();
        let first = [b'a'; 4096];
        let second = [b'b'; 8192];
        let parts: [&[u8]; 2] = [&first, &second];
        let total = first.len() + second.len();
        let joined = concat(&parts);
        assert_eq!(joined.len(), total);
        assert!(joined[..first.len()].iter().all(|byte| *byte == b'a'));
        assert!(joined[first.len()..].iter().all(|byte| *byte == b'b'));
        assert_eq!(&*concat(&[]), b"");

        assert_eq!(&*from_ints([65_i64, 66, 67].into_iter(), span).expect("bytes from ints"), b"ABC");
        assert_eq!(&*squeeze(b"\xff\xffx\xff", 255, span).expect("squeezed bytes"), b"\xffx\xff");
        assert_eq!(&*pack_int_le(0x1122_3344, 4, span).expect("packed int"), b"\x44\x33\x22\x11");
    }

    #[test]
    fn byte_slice_helpers_cover_script_methods() {
        SymbolOwner::new().with_current(|| {
            assert_eq!(len(b"abc"), 3);
            assert_eq!(
                &b"abcdef"[slice_range(6, 2, Some(3), test_span()).expect("slice bytes")],
                b"cde"
            );
            assert_eq!(
                &b"abcdef"[slice_range(6, 4, None, test_span()).expect("slice rest")],
                b"ef"
            );
            assert_eq!(
                slice_range(3, -1, None, test_span())
                    .expect_err("negative offset")
                    .kind,
                "bytes-slice"
            );
        });
    }
}
