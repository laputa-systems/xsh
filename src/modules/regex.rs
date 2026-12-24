use crate::runtime::value::RuntimeError;
use crate::source::Span;

pub(crate) mod posix;

pub(crate) fn find_bytes(pattern: &str, input: &[u8], extended: bool, ignore_case: bool, span: Span) -> Result<crate::runtime::value::Value, RuntimeError> {
    use crate::runtime::value::{RecordMap, Value};
    let fail = |message| RuntimeError::new("regex-match", message).with_span(span);
    let regex = posix::PosixRegex::compile(pattern, extended, ignore_case).map_err(fail)?;
    let mut matches = Vec::new();
    regex.for_each_match(input, |start, end| {
        let mut record = RecordMap::new();
        record.insert("start".into(), Value::Int(start as i64));
        record.insert("end".into(), Value::Int(end as i64));
        matches.push(Value::Record(record));
    }).map_err(fail)?;
    Ok(Value::List(matches))
}

pub(crate) fn captures_bytes(pattern: &str, input: &[u8], offset: i64, extended: bool, ignore_case: bool, span: Span) -> Result<crate::runtime::value::Value, RuntimeError> {
    captures_with_dialect(pattern, input, offset, extended, ignore_case, span, false)
}

pub(crate) fn captures_host_bytes(pattern: &str, input: &[u8], offset: i64, extended: bool, ignore_case: bool, span: Span) -> Result<crate::runtime::value::Value, RuntimeError> {
    captures_with_dialect(pattern, input, offset, extended, ignore_case, span, true)
}

fn captures_with_dialect(pattern: &str, input: &[u8], offset: i64, extended: bool, ignore_case: bool, span: Span, host_dialect: bool) -> Result<crate::runtime::value::Value, RuntimeError> {
    use crate::runtime::value::{RecordMap, Value};
    let fail = |message| RuntimeError::new("regex-match", message).with_span(span);
    let regex = if host_dialect {
        posix::PosixRegex::compile_host(pattern, extended, ignore_case)
    } else {
        posix::PosixRegex::compile(pattern, extended, ignore_case)
    }
    .map_err(fail)?;
    let offset = usize::try_from(offset).map_err(|_| fail("match offset must be nonnegative".to_string()))?;
    let found = regex.captures(input, offset).map_err(fail)?;
    Ok(Value::List(found.unwrap_or_default().into_iter().map(|capture| match capture {
        Some((start, end)) => Value::Record(RecordMap::from([("start".into(), Value::Int(start as i64)), ("end".into(), Value::Int(end as i64))])),
        None => Value::Null,
    }).collect()))
}

#[allow(clippy::single_call_fn)]
pub(crate) fn compile(pattern: &str, span: Span) -> Result<regex_lite::Regex, RuntimeError> {
    regex_lite::Regex::new(pattern)
        .map_err(|error| RuntimeError::new("regex-compile", error.to_string()).with_span(span))
}

// Checked preparation owns compilation; lowering only borrows the completed cell.
pub(crate) fn prepare_literal(
    literal: &crate::syntax::arena::ArenaRegexLiteral,
) -> &Result<std::sync::Arc<regex_lite::Regex>, String> {
    literal.prepared.get_or_init(|| {
        compile(&literal.pattern, literal.span)
            .map(std::sync::Arc::new)
            .map_err(|error| error.message.clone())
    })
}

#[cfg(test)]
mod tests {
    use crate::diagnostic::DiagnosticCode;
    use crate::sema::check::Checker;
    use crate::source::{SourceId, SourceMap};
    use crate::syntax::parser::Parser;
    use std::sync::Arc;

    #[test]
    fn checked_regex_literals_share_preparation_across_frontend_passes_and_clones() {
        let source = r#"pure prepared() -> Regex { rx"(?i)^\s*[a-z]+$" }"#;
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        let mut sources = SourceMap::new();
        let source_id = sources.add_file("regex.xsh", source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let cloned = parsed.arena.clone();
        let literal = &parsed.arena.arena.regex_literals[0];
        assert!(literal.prepared.get().is_none());
        assert_eq!(literal.pattern.as_ref(), r"(?i)^\s*[a-z]+$");
        assert_eq!(&source[literal.span.range()], literal.source_text.as_ref());
        let checked = Checker::check_arena(&parsed.arena, source);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let first = Arc::clone(literal.prepared.get().unwrap().as_ref().unwrap());
        let checked = Checker::check_arena(&cloned, source);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        let declarations = Checker::check_compact_declarations(&cloned, &sources, source_id);
        assert!(
            declarations.diagnostics.is_empty(),
            "{:?}",
            declarations.diagnostics
        );
        assert!(Arc::ptr_eq(
            &first,
            cloned.arena.regex_literals[0]
                .prepared
                .get()
                .unwrap()
                .as_ref()
                .unwrap()
        ));
    }

    #[test]
    fn invalid_regex_literals_are_diagnosed_even_in_unreachable_functions() {
        let source =
            "pure never_called() -> Regex { rx\"(\" }\npure another() -> Regex { rx\"[\" }\n";
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        for checked in [
            Checker::check_arena(&parsed.arena, source),
            Checker::check_arena(&parsed.arena, source),
        ] {
            let errors = checked
                .diagnostics
                .iter()
                .filter(|error| error.code == Some(DiagnosticCode::CheckRegexLiteral))
                .collect::<Vec<_>>();
            assert_eq!(errors.len(), 2, "{:?}", checked.diagnostics);
            for (error, literal) in errors.iter().zip(&parsed.arena.arena.regex_literals) {
                assert_eq!(error.labels[0].span, literal.span);
            }
        }
        assert!(
            parsed
                .arena
                .arena
                .regex_literals
                .iter()
                .all(|literal| literal.prepared.get().unwrap().is_err())
        );
    }

    #[test]
    fn searches_ask_whether_to_stop_between_bounded_amounts_of_text() {
        let text = "ab".repeat(3 << 19);
        for pattern in ["(?:a|b)*c", "a", "(?=a)a", "(?=b)(?:a|b)*c", "^[ab]*c"] {
            let regex = regex_lite::Regex::new(pattern).unwrap();
            let mut asked = 0;
            let mut stop = || { asked += 1; asked == 2 };
            let mut interrupt = regex_lite::Interrupt::new(&mut stop);
            let mut matches = regex.find_iter(&text);
            let stopped = loop {
                match matches.try_next(&mut interrupt) {
                    Ok(Some(_)) => {}
                    Ok(None) => panic!("{pattern} read the whole text"),
                    Err(stopped) => break stopped,
                }
            };
            assert_eq!(stopped, regex_lite::SearchStopped::Interrupted, "{pattern}");
            assert_eq!(asked, 2, "{pattern}");
        }
    }

    #[test]
    fn anchored_linear_regex_matches_unicode_crlf_and_boundaries() {
        let cap_re = regex_lite::Regex::new(
            r"^#define[ \t]+(CAP_[A-Z0-9_]+)[ \t]+([0-9]+)[ \t]*$",
        )
        .unwrap();
        let mut locs = cap_re.capture_locations();
        for (input, expected) in [
            ("#define CAP_CHOWN 0", Some(("CAP_CHOWN", "0"))),
            ("#define\tCAP_NET_BIND_SERVICE\t  10  \t", Some(("CAP_NET_BIND_SERVICE", "10"))),
            ("#define CAP_CHOWN 0\r", None),
            ("#define CAP_CHOWN 0\n", None),
            (" #define CAP_CHOWN 0", None),
            ("#define CAP_CHOWN 0 extra", None),
            ("#define CAP_Ü 0", None),
            ("#define CAP_CHOWN", None),
            ("/* comment */", None),
            ("", None),
        ] {
            let caps = cap_re.captures(input);
            let read = cap_re.captures_read(&mut locs, input);
            assert_eq!(cap_re.is_match(input), expected.is_some(), "is_match: {input:?}");
            assert_eq!(cap_re.find(input).is_some(), expected.is_some(), "find: {input:?}");
            assert_eq!(read.is_some(), expected.is_some(), "captures_read: {input:?}");
            match expected {
                Some((g1, g2)) => {
                    let caps = caps.expect("captures");
                    assert_eq!(&caps[1], g1);
                    assert_eq!(&caps[2], g2);
                    let r1 = locs.get(1).unwrap();
                    let r2 = locs.get(2).unwrap();
                    assert_eq!(&input[r1.0..r1.1], g1);
                    assert_eq!(&input[r2.0..r2.1], g2);
                }
                None => assert!(caps.is_none()),
            }
        }
        assert!(cap_re.captures_read_at(&mut locs, "#define CAP_CHOWN 0", 1).is_none());
        let opt_re = regex_lite::Regex::new(r"^prefix([a-z]+)?([0-9]+)$").unwrap();
        let caps = opt_re.captures("prefix42").unwrap();
        assert!(caps.get(1).is_none());
        assert_eq!(&caps[2], "42");
        assert!(opt_re.captures("other42").is_none());
        let overlap_re = regex_lite::Regex::new(r"^([a-z]*)a$").unwrap();
        let caps = overlap_re.captures("abca").unwrap();
        assert_eq!(&caps[1], "abc");
    }
}
