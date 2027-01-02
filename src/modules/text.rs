use crate::runtime::value::{RuntimeError, Value};
use crate::source::Span;
use rustc_hash::FxHashSet;
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization as _;

pub(crate) fn percent_decode(text: &str, plus_as_space: bool) -> Result<Option<String>, std::string::FromUtf8Error> {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }

    let input = text.as_bytes();
    let first = if plus_as_space {
        memchr::memchr2(b'%', b'+', input)
    } else {
        memchr::memchr(b'%', input)
    };
    let Some(first) = first else { return Ok(None); };
    let mut output = Vec::with_capacity(input.len());
    output.extend_from_slice(&input[..first]);
    let mut rest = &input[first..];
    while let Some((&byte, tail)) = rest.split_first() {
        match byte {
            b'%' if let [high, low, suffix @ ..] = tail
                && let (Some(high), Some(low)) = (hex(*high), hex(*low)) =>
            {
                output.push(high * 16 + low);
                rest = suffix;
                continue;
            }
            b'+' if plus_as_space => output.push(b' '),
            _ => output.push(byte),
        }
        rest = tail;
    }
    String::from_utf8(output).map(Some)
}

pub(crate) fn percent_encode(text: &str, keep: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut output = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || "-._~".contains(ch) || keep.contains(ch) {
            output.push(ch);
            continue;
        }
        for &byte in ch.encode_utf8(&mut [0; 4]).as_bytes() {
            output.push('%');
            output.push(char::from(HEX[usize::from(byte >> 4)]));
            output.push(char::from(HEX[usize::from(byte & 15)]));
        }
    }
    output
}

// The fixed conversion and length modifier determine the C vararg type.
// Caller code owns printf syntax, flags, padding and argument selection.
pub(crate) fn format_number(value: f64, conversion: &str, precision: i64, span: Span) -> Result<String, RuntimeError> {
    let fail = |message: &str| RuntimeError::new("text-format-number", message).with_span(span);
    if !(0..=1_000_000).contains(&precision) {
        return Err(fail("precision must be between zero and 1000000"));
    }
    let integer = matches!(conversion, "d" | "i" | "o" | "u" | "x" | "X");
    if !integer && !matches!(conversion, "g" | "G" | "e" | "E" | "f" | "F") {
        return Err(fail("unsupported numeric conversion"));
    }
    if integer && (!value.is_finite() || value < i64::MIN as f64 || value >= -(i64::MIN as f64)) {
        return Err(fail("integer conversion requires a finite signed 64-bit value"));
    }
    let modifier = if integer { "ll" } else { "" };
    let format = std::ffi::CString::new(format!("%.{precision}{modifier}{conversion}"))
        .map_err(|_| fail("invalid numeric conversion"))?;
    let render = |buffer: *mut libc::c_char, length: usize| unsafe {
        match conversion {
            "d" | "i" => libc::snprintf(buffer, length, format.as_ptr(), value as libc::c_longlong),
            "o" | "u" | "x" | "X" => libc::snprintf(buffer, length, format.as_ptr(), value as i64 as libc::c_ulonglong),
            _ => libc::snprintf(buffer, length, format.as_ptr(), value),
        }
    };
    let size = render(std::ptr::null_mut(), 0);
    if !(0..=1_000_000).contains(&size) {
        return Err(fail("numeric conversion failed or exceeded the output limit"));
    }
    let mut bytes = vec![0u8; size as usize + 1];
    let written = render(bytes.as_mut_ptr().cast(), bytes.len());
    if written != size {
        return Err(fail("numeric conversion changed between sizing and rendering"));
    }
    bytes.pop();
    String::from_utf8(bytes).map_err(|_| fail("numeric conversion produced invalid UTF-8"))
}

pub(crate) fn split_text<T>(text: &str, separator: &str, maxsplit: Option<i64>, mut make: impl FnMut(&str) -> T) -> Vec<T> {
    if separator.is_empty() {
        let Some(maxsplit) = maxsplit.filter(|value| *value >= 0) else {
            return text.char_indices().map(|(start, ch)| make(&text[start..start + ch.len_utf8()])).collect();
        };
        if maxsplit == 0 {
            return vec![make(text)];
        }
        let mut output = Vec::new();
        let mut chars = text.char_indices();
        for _ in 0..(maxsplit as usize) {
            let Some((start, ch)) = chars.next() else { return output };
            output.push(make(&text[start..start + ch.len_utf8()]));
        }
        if let Some((start, _)) = chars.next() {
            output.push(make(&text[start..]));
        }
        return output;
    }

    let limit = maxsplit.and_then(|value| usize::try_from(value).ok()).unwrap_or(usize::MAX);
    let mut output = Vec::new();
    split_literal(text, separator, limit, |piece| output.push(make(piece)));
    output
}

/// Gives `visit` the pieces of `text` that `str::split` would yield, after at
/// most `limit` splits. `separator` is not empty.
fn split_literal<'a>(text: &'a str, separator: &str, limit: usize, mut visit: impl FnMut(&'a str)) {
    let mut cursor = 0;
    let mut cut = |at: usize| {
        visit(&text[cursor..at]);
        cursor = at + separator.len();
    };
    match separator.as_bytes() {
        [byte] => memchr::memchr_iter(*byte, text.as_bytes()).take(limit).for_each(&mut cut),
        bytes => memchr::memmem::find_iter(text.as_bytes(), bytes).take(limit).for_each(&mut cut),
    }
    visit(&text[cursor..]);
}

pub(crate) fn fields_text<T>(text: &str, delimiter: &str, mut make: impl FnMut(&str) -> T) -> Vec<T> {
    if delimiter.is_empty() {
        text.split_whitespace().map(make).collect()
    } else {
        let mut output = Vec::new();
        split_literal(text, delimiter, usize::MAX, |field| {
            if !field.is_empty() {
                output.push(make(field));
            }
        });
        output
    }
}

pub(crate) fn wrap_text(text: &str, width: i64, span: Span) -> Result<Vec<Value>, RuntimeError> {
    if width <= 0 {
        return Err(RuntimeError::new("text-wrap", "width must be positive").with_span(span));
    }
    let width = width as usize;
    let mut output = Vec::new();
    for line in text.lines() {
        wrap_line(line, width, &mut output);
    }
    if text.ends_with('\n') {
        output.push(Value::Str("".into()));
    }
    Ok(output)
}

fn wrap_line(line: &str, width: usize, output: &mut Vec<Value>) {
    let mut current = String::new();
    let mut current_width = 0;
    for word in line.split_whitespace() {
        let mut start = 0;
        let mut chunk_width = 0;
        for (index, _) in word.char_indices() {
            if chunk_width == width {
                append_wrap_chunk(
                    &word[start..index],
                    chunk_width,
                    width,
                    &mut current,
                    &mut current_width,
                    output,
                );
                start = index;
                chunk_width = 0;
            }
            chunk_width += 1;
        }
        append_wrap_chunk(
            &word[start..],
            chunk_width,
            width,
            &mut current,
            &mut current_width,
            output,
        );
    }
    output.push(Value::Str(current.into()));
}

fn append_wrap_chunk(
    chunk: &str,
    chunk_width: usize,
    width: usize,
    current: &mut String,
    current_width: &mut usize,
    output: &mut Vec<Value>,
) {
    if current.is_empty() {
        current.push_str(chunk);
        *current_width = chunk_width;
    } else if *current_width + 1 + chunk_width <= width {
        current.push(' ');
        current.push_str(chunk);
        *current_width += 1 + chunk_width;
    } else {
        output.push(Value::Str(std::mem::take(current).into()));
        current.push_str(chunk);
        *current_width = chunk_width;
    }
}

pub(crate) fn translate_text(text: &str, from: &str, to: &str) -> String {
    // ASCII fast path (e.g. case folding): scan the byte slices directly. Same
    // O(text * from) shape as the char fallback below, but with none of its two
    // per-call `Vec<char>` allocations — which matters when `translate` runs once
    // per stream item. (A 256-byte lookup table would be a loss here: building it
    // every call dwarfs the work of translating a short string like a file ext.)
    if from.len() == to.len() && text.is_ascii() && from.is_ascii() && to.is_ascii() {
        let from = from.as_bytes();
        let to = to.as_bytes();
        return text
            .bytes()
            .map(
                |byte| match from.iter().position(|&candidate| candidate == byte) {
                    Some(index) => to[index] as char,
                    None => byte as char,
                },
            )
            .collect();
    }
    let from = from.chars().collect::<Vec<_>>();
    let to = to.chars().collect::<Vec<_>>();
    text.chars()
        .filter_map(|ch| {
            if let Some(index) = from.iter().position(|candidate| candidate == &ch) {
                to.get(index).copied()
            } else {
                Some(ch)
            }
        })
        .collect()
}

// Unicode case folding. An `is_ascii()` byte fast path was measured to make no
// difference on real workloads (short strings like file extensions), so it isn't
// worth the extra scan + branch — `to_lowercase` is already cheap for them.
pub(crate) fn lower_text(text: &str) -> String {
    text.to_lowercase()
}

pub(crate) fn upper_text(text: &str) -> String {
    text.to_uppercase()
}

pub(crate) fn nfc_text(text: &str) -> String {
    text.nfc().collect()
}

pub(crate) fn nfd_text(text: &str) -> String {
    text.nfd().collect()
}

pub(crate) fn nfkc_text(text: &str) -> String {
    text.nfkc().collect()
}

pub(crate) fn nfkd_text(text: &str) -> String {
    text.nfkd().collect()
}

pub(crate) fn remove_combining_text(text: &str) -> String {
    text.chars()
        .filter(|ch| canonical_combining_class(*ch) == 0)
        .collect()
}

pub(crate) fn delete_text(text: &str, chars: &str) -> String {
    let deletes = chars.chars().collect::<FxHashSet<_>>();
    text.chars().filter(|ch| !deletes.contains(ch)).collect()
}

pub(crate) fn squeeze_text(text: &str, chars: &str) -> String {
    let squeezes = chars.chars().collect::<FxHashSet<_>>();
    let squeeze_all = squeezes.is_empty();
    let mut output = String::new();
    let mut previous = None;
    for ch in text.chars() {
        if previous == Some(ch) && (squeeze_all || squeezes.contains(&ch)) {
            continue;
        }
        output.push(ch);
        previous = Some(ch);
    }
    output
}

pub(crate) fn parse_int_text(text: &str, span: Span) -> Result<i64, RuntimeError> {
    let trimmed = text.trim();
    // One optional sign, read with the digits so `Int`'s least value parses.
    let (negative, unsigned) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else {
        (false, trimmed.strip_prefix('+').unwrap_or(trimmed))
    };
    let (base, digits) = if let Some(rest) = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
    {
        (16, rest)
    } else if let Some(rest) = unsigned
        .strip_prefix("0o")
        .or_else(|| unsigned.strip_prefix("0O"))
    {
        (8, rest)
    } else if let Some(rest) = unsigned
        .strip_prefix("0b")
        .or_else(|| unsigned.strip_prefix("0B"))
    {
        (2, rest)
    } else {
        (10, unsigned)
    };
    let digits = digits.replace('_', "");
    if digits.is_empty() {
        return Err(RuntimeError::new("parse-int", "expected integer").with_span(span));
    }
    let invalid =
        || RuntimeError::new("parse-int", format!("invalid integer `{text}`")).with_span(span);
    // `from_str_radix` reads a sign of its own; a second sign is not an integer.
    if digits.starts_with(['+', '-']) {
        return Err(invalid());
    }
    let magnitude = u64::from_str_radix(&digits, base).map_err(|_| invalid())?;
    if negative {
        0i64.checked_sub_unsigned(magnitude).ok_or_else(invalid)
    } else {
        i64::try_from(magnitude).map_err(|_| invalid())
    }
}

pub(crate) fn parse_int_decimal_text(text: &str, span: Span) -> Result<i64, RuntimeError> {
    let valid_digits = !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    if !valid_digits {
        return Err(
            RuntimeError::new("parse-int", format!("invalid integer `{text}`")).with_span(span),
        );
    }
    text.parse::<i64>().map_err(|_| {
        RuntimeError::new("parse-int", format!("invalid integer `{text}`")).with_span(span)
    })
}

pub(crate) fn parse_uint_positive_text(text: &str, span: Span) -> Result<i64, RuntimeError> {
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(RuntimeError::new(
            "parse-uint-positive",
            format!("invalid positive integer `{text}`"),
        )
        .with_span(span));
    }
    let value = trimmed.parse::<i64>().map_err(|_| {
        RuntimeError::new(
            "parse-uint-positive",
            format!("invalid positive integer `{text}`"),
        )
        .with_span(span)
    })?;
    if value == 0 {
        return Err(
            RuntimeError::new("parse-uint-positive", "expected positive integer").with_span(span),
        );
    }
    Ok(value)
}

pub(crate) fn parse_uint_text(text: &str, span: Span) -> Result<i64, RuntimeError> {
    let trimmed = text.trim();
    if trimmed.starts_with('+') || trimmed.starts_with('-') {
        return Err(RuntimeError::new("parse-uint", "expected unsigned integer").with_span(span));
    }
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(
            RuntimeError::new("parse-uint", format!("invalid unsigned integer `{text}`"))
                .with_span(span),
        );
    }
    trimmed.parse::<i64>().map_err(|_| {
        RuntimeError::new("parse-uint", format!("invalid unsigned integer `{text}`"))
            .with_span(span)
    })
}

pub(crate) fn parse_float_text(text: &str, span: Span) -> Result<f64, RuntimeError> {
    let trimmed = text.trim();
    let cleaned = trimmed.replace('_', "");
    if cleaned.is_empty() {
        return Err(RuntimeError::new("parse-float", "expected number").with_span(span));
    }
    cleaned.parse::<f64>().map_err(|_| {
        RuntimeError::new("parse-float", format!("invalid float `{text}`")).with_span(span)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceId;

    fn test_span() -> Span {
        Span::new(SourceId::new(0), 0, 0)
    }

    fn strings(values: Vec<Value>) -> Vec<String> {
        values
            .into_iter()
            .map(|value| match value {
                Value::Str(text) => text.to_string(),
                other => panic!("expected Str, found {}", other.type_name()),
            })
            .collect()
    }

    #[test]
    fn text_helpers_cover_native_methods() {
        crate::symbol::SymbolOwner::new().with_current(|| {
            assert_eq!(strings(split_text("ab", "", None, |part| Value::Str(part.into()))), ["a", "b"]);
            assert_eq!(strings(split_text("a,b", ",", None, |part| Value::Str(part.into()))), ["a", "b"]);
            assert_eq!(strings(split_text("a,b,c", ",", Some(1), |part| Value::Str(part.into()))), ["a", "b,c"]);
            assert_eq!(strings(split_text("a,b,c", ",", Some(0), |part| Value::Str(part.into()))), ["a,b,c"]);
            assert_eq!(strings(split_text("a,b,c", ",", Some(-1), |part| Value::Str(part.into()))), ["a", "b", "c"]);
            assert_eq!(lower_text("HeLLo"), "hello");
            assert_eq!(upper_text("HeLLo"), "HELLO");
            assert_eq!(parse_int_text("0x2a", test_span()).expect("parse int"), 42);
            assert_eq!(
                parse_int_decimal_text("42", test_span()).expect("decimal parse"),
                42
            );
            assert_eq!(
                parse_uint_positive_text("42", test_span()).expect("positive uint"),
                42
            );
            assert_eq!(
                parse_uint_positive_text(" 5 ", test_span()).expect("positive uint"),
                5
            );
            for input in ["0", "+5", "-1", "0x10", "", "9223372036854775808"] {
                assert_eq!(
                    parse_uint_positive_text(input, test_span())
                        .expect_err("invalid positive uint")
                        .kind,
                    "parse-uint-positive"
                );
            }
            for input in ["0x10", "+5", " 5 ", "05", ""] {
                assert_eq!(
                    parse_int_decimal_text(input, test_span())
                        .expect_err("invalid decimal int")
                        .kind,
                    "parse-int"
                );
            }
            assert_eq!(
                parse_int_text("nope", test_span())
                    .expect_err("invalid int")
                    .kind,
                "parse-int"
            );
        });
    }
}
