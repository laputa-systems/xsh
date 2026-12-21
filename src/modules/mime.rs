use crate::runtime::value::{RecordMap, RuntimeError, Value};
use crate::source::Span;
use rustc_hash::FxHashMap;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MimeEntry {
    pub(crate) mime: String,
    pub(crate) exts: Vec<String>,
}

pub(crate) fn lookup_ext(ext: &str) -> Option<Value> {
    lookup_ext_with(ext, read_host_mime_types)
}

fn lookup_ext_with(ext: &str, read_overlay: impl FnOnce() -> Option<String>) -> Option<Value> {
    let key = ext.trim_start_matches('.');
    if key.is_empty() {
        return None;
    }
    if let Some(text) = read_overlay()
        && let Some(entry) = host_mime_entry(&text, key)
    {
        return Some(mime_entry_value(&entry));
    }

    let table = builtin_table();
    if key.bytes().any(|byte| byte.is_ascii_uppercase()) {
        table.get(&key.to_ascii_lowercase()).map(mime_entry_value)
    } else {
        table.get(key).map(mime_entry_value)
    }
}

pub(crate) fn lookup_path(path: &str) -> Option<Value> {
    lookup_path_with(path, read_host_mime_types)
}

fn lookup_path_with(path: &str, mut read_overlay: impl FnMut() -> Option<String>) -> Option<Value> {
    let name = path.rsplit('/').next()?;
    name.match_indices('.')
        .find_map(|(index, _)| lookup_ext_with(&name[index + 1..], &mut read_overlay))
}

pub(crate) fn parse(value: &str, span: Span) -> Result<Value, RuntimeError> {
    let parsed = parse_media_type(value)
        .ok_or_else(|| RuntimeError::new("mime-parse", "malformed media type").with_span(span))?;
    let mut params = BTreeMap::new();
    for (name, value) in parsed.params {
        params.insert(name.into(), Value::Str(value.into()));
    }
    Ok(Value::Record(RecordMap::from([
        (Arc::from("type"), Value::Str(parsed.mime.into())),
        (Arc::from("params"), Value::Map(params)),
    ])))
}

// Observe the host overlay afresh for each extension, including every
// nonempty suffix lookup. Only the built-in table persists between calls.
fn read_host_mime_types() -> Option<String> {
    std::fs::read_to_string("/etc/mime.types").ok()
}

fn builtin_table() -> &'static FxHashMap<String, MimeEntry> {
    static TABLE: OnceLock<FxHashMap<String, MimeEntry>> = OnceLock::new();
    TABLE.get_or_init(build_builtin_table)
}

fn build_builtin_table() -> FxHashMap<String, MimeEntry> {
    let mut table = FxHashMap::default();
    for (mime, exts) in [
        ("application/gzip", &["gz"][..]),
        ("application/json", &["json"]),
        ("application/octet-stream", &["bin"]),
        ("application/pdf", &["pdf"]),
        ("application/tar+gzip", &["tar.gz", "tgz"]),
        ("application/x-tar", &["tar"]),
        ("application/xml", &["xml"]),
        ("application/zip", &["zip"]),
        ("image/gif", &["gif"]),
        ("image/jpeg", &["jpg", "jpeg"]),
        ("image/png", &["png"]),
        ("image/svg+xml", &["svg"]),
        ("text/css", &["css"]),
        ("text/csv", &["csv"]),
        ("text/html", &["html", "htm"]),
        ("text/markdown", &["md", "markdown"]),
        ("text/plain", &["txt", "text", "log"]),
        ("text/x-shellscript", &["sh"]),
    ] {
        insert_entry(&mut table, mime, exts.iter().copied());
    }
    table
}

fn host_mime_entry(text: &str, key: &str) -> Option<MimeEntry> {
    // Later valid rows replace earlier rows for the same normalized key.
    // Scan in that order and allocate only for the row that wins.
    text.lines().rev().find_map(|line| {
        let raw = line.split_once('#').map_or(line, |(before, _)| before);
        let mut fields = raw.split_whitespace();
        let mime = fields.next()?;
        if !fields
            .clone()
            .any(|ext| ext.trim_start_matches('.').eq_ignore_ascii_case(key))
            || parse_media_type(mime).is_none()
        {
            return None;
        }
        Some(MimeEntry {
            mime: mime.to_ascii_lowercase(),
            exts: fields.map(normalize_ext).filter(|ext| !ext.is_empty()).collect(),
        })
    })
}

fn insert_entry<'a>(
    table: &mut FxHashMap<String, MimeEntry>,
    mime: &str,
    exts: impl IntoIterator<Item = &'a str>,
) {
    let exts = exts
        .into_iter()
        .map(normalize_ext)
        .filter(|ext| !ext.is_empty())
        .collect::<Vec<_>>();
    for ext in &exts {
        table.insert(
            ext.clone(),
            MimeEntry {
                mime: mime.to_string(),
                exts: exts.clone(),
            },
        );
    }
}

fn mime_entry_value(entry: &MimeEntry) -> Value {
    Value::Record(RecordMap::from([
        (Arc::from("mime"), Value::Str(entry.mime.as_str().into())),
        (
            Arc::from("exts"),
            Value::List(
                entry
                    .exts
                    .iter()
                    .map(|ext| Value::Str(ext.as_str().into()))
                    .collect(),
            ),
        ),
    ]))
}

fn normalize_ext(ext: &str) -> String {
    ext.trim_start_matches('.').to_ascii_lowercase()
}

#[derive(Debug, Eq, PartialEq)]
struct ParsedMediaType {
    mime: String,
    params: BTreeMap<String, String>,
}

fn parse_media_type(value: &str) -> Option<ParsedMediaType> {
    let mut parts = value.split(';');
    let mime = parts.next()?.trim();
    let (ty, subtype) = mime.split_once('/')?;
    if !is_token(ty) || !is_token(subtype) {
        return None;
    }
    let mut params = BTreeMap::new();
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (name, raw_value) = part.split_once('=')?;
        let name = name.trim().to_ascii_lowercase();
        if !is_token(&name) {
            return None;
        }
        let value = parse_param_value(raw_value.trim())?;
        params.insert(name, value);
    }
    Some(ParsedMediaType {
        mime: format!(
            "{}/{}",
            ty.to_ascii_lowercase(),
            subtype.to_ascii_lowercase()
        ),
        params,
    })
}

fn parse_param_value(value: &str) -> Option<String> {
    if let Some(inner) = value.strip_prefix('"') {
        if !inner.ends_with('"') {
            return None;
        }
        let inner = &inner[..inner.len() - 1];
        let mut output = String::new();
        let mut escaped = false;
        for ch in inner.chars() {
            if escaped {
                output.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                return None;
            } else {
                output.push(ch);
            }
        }
        if escaped {
            return None;
        }
        Some(output)
    } else if is_token(value) {
        Some(value.to_string())
    } else {
        None
    }
}

fn is_token(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| matches!(byte, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'!' | b'#' | b'$' | b'&' | b'^' | b'_' | b'.' | b'+' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::{builtin_table, host_mime_entry, lookup_ext_with, lookup_path_with, parse_media_type};

    #[test]
    fn lookup_path_prefers_known_multi_extensions() {
        let value = lookup_path_with("dist/package..TAR.GZ", || {
            Some("text/vnd.demo gz\n".to_owned())
        })
        .unwrap();
        assert_eq!(value.get_field("mime"), Some("application/tar+gzip"));
    }

    #[test]
    fn builtin_rows_keep_media_types_and_ordered_extensions() {
        let table = builtin_table();
        for (key, mime, extensions) in [
            ("tar.gz", "application/tar+gzip", &["tar.gz", "tgz"][..]),
            ("tgz", "application/tar+gzip", &["tar.gz", "tgz"]),
            ("gz", "application/gzip", &["gz"]),
            ("txt", "text/plain", &["txt", "text", "log"]),
            ("jpeg", "image/jpeg", &["jpg", "jpeg"]),
        ] {
            let entry = table.get(key).unwrap_or_else(|| panic!("missing builtin MIME row for {key}"));
            assert_eq!(entry.mime, mime, "{key}");
            let actual = entry.exts.iter().map(String::as_str).collect::<Vec<_>>();
            assert_eq!(actual.as_slice(), extensions, "{key}");
        }
    }

    #[test]
    fn host_mime_types_override_builtins_by_extension() {
        let text = concat!(
            "text/earlier txt\n",
            "Text/Vnd.Demo ..TXT demo TXT ... ÄBC äBC # txt\n",
            "not-a-mime TXT\n",
            "text/final other # txt\n",
        );
        let actual = lookup_ext_with("..TxT", || Some(text.to_owned())).unwrap();
        assert_eq!(actual.get_field("mime"), Some("text/vnd.demo"));
        let entry = host_mime_entry(text, "TxT").unwrap();
        assert_eq!(entry.exts, ["txt", "demo", "txt", "Äbc", "äbc"]);
        assert!(host_mime_entry("text/plain ÄBC", "äbc").is_none());
        assert!(host_mime_entry("text/plain ÄBC", "Äbc").is_some());
    }

    #[test]
    fn path_observes_the_overlay_at_each_tried_suffix() {
        let first = Some("text/first gz\n".to_owned());
        let second = Some("text/latest gz\n".to_owned());
        let mut reads = [first, second].into_iter();
        let value = lookup_path_with("dir.with.dots/out.unknown.gz", || {
            reads.next().expect("read only for the two suffixes")
        })
        .unwrap();
        assert_eq!(value.get_field("mime"), Some("text/latest"));
        assert!(reads.next().is_none());

        assert!(lookup_path_with("dir.with.dots/no-suffix.", || {
            panic!("an empty suffix must not read the overlay")
        })
        .is_none());
    }

    #[test]
    fn unreadable_overlay_falls_back_to_builtins() {
        let value = lookup_ext_with(".GZ", || String::from_utf8(vec![0xff]).ok()).unwrap();
        assert_eq!(value.get_field("mime"), Some("application/gzip"));
    }

    #[test]
    fn parse_media_type_normalizes_type_and_params() {
        let parsed = parse_media_type("Text/Plain; Charset=UTF-8; name=\"a b\"").unwrap();
        assert_eq!(parsed.mime, "text/plain");
        assert_eq!(parsed.params["charset"], "UTF-8");
        assert_eq!(parsed.params["name"], "a b");
    }

    #[test]
    fn parse_media_type_rejects_malformed_values() {
        for value in [
            "text",
            "text/",
            "text/plain; bad",
            "text/plain; name=\"open",
        ] {
            assert!(parse_media_type(value).is_none());
        }
    }

    trait FieldText {
        fn get_field(&self, name: &str) -> Option<&str>;
    }

    impl FieldText for crate::runtime::value::Value {
        fn get_field(&self, name: &str) -> Option<&str> {
            let crate::runtime::value::Value::Record(fields) = self else {
                return None;
            };
            let crate::runtime::value::Value::Str(value) = fields.get(name)? else {
                return None;
            };
            Some(value)
        }
    }
}
