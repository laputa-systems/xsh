use crate::diagnostic::{DiagnosticCode, LabelStyle, Severity};
use crate::sema::check::Checker;
use crate::source::SourceId;
use crate::syntax::parser::Parser;

fn cases() -> impl Iterator<Item = (&'static str, &'static str)> {
    let corpus = include_str!("../../../formal/corpora/ResultDiagnosticsCases.txt");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# Result diagnostic observations v1");
    cases.split("\n\n").map(|case| case.split_once('\n').unwrap())
}

#[test]
fn production_matches_lean_public_result_diagnostics() {
    let source_id = SourceId::new(0);
    for (header, source) in cases() {
        let Some(header) = header.strip_prefix("checker\t") else {
            continue;
        };
        let (name, expected) = header.split_once('\t').unwrap();
        let parsed = Parser::parse_source_arena_only(source_id, source);
        assert!(parsed.diagnostics.is_empty(), "{name}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, source);
        let mut actual = Vec::new();
        for diagnostic in checked.diagnostics.iter().filter(|d| d.severity == Severity::Error) {
            assert_eq!(diagnostic.code, Some(DiagnosticCode::CheckPublicResultError), "{name}");
            let label = diagnostic.labels.iter().find(|label| label.style == LabelStyle::Primary)
                .expect("missing public Result primary range");
            let [fix] = diagnostic.fix_hints.as_slice() else {
                panic!("{name}: expected one explicit Error fix");
            };
            let fix_span = fix.span.expect("missing insertion point");
            assert_eq!(label.span.source_id, source_id, "{name}");
            assert_eq!(fix_span.source_id, source_id, "{name}");
            assert_eq!(fix_span.start(), fix_span.end(), "{name}");
            assert_eq!(fix.replacement.as_deref(), Some(", Error"), "{name}");
            assert!(!fix.dangerous, "{name}");
            actual.push(format!("{}:{}:{}", label.span.start(), label.span.end(), fix_span.start()));
        }
        let mut expected: Vec<_> = expected.split(',').filter(|expected| *expected != "-").collect();
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(actual, expected, "{name}: {:?}", checked.diagnostics);
    }
}

#[cfg(feature = "native-tests")]
#[test]
fn production_matches_lean_result_context_provenance() {
    use super::{Evaluator, TestCancellation};
    use crate::runtime::value::{ResultValue, Value};
    use crate::source::Span;
    use std::sync::Arc;

    let file = "result-diagnostics.xsh";
    for (header, source) in cases() {
        let Some(header) = header.strip_prefix("runtime\t") else {
            continue;
        };
        let (name, expected) = header.split_once('\t').unwrap();
        let entry = crate::loader::entry_source_from_text(file, format!("{source}\n"));
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(file, entry, Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{name}: {:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{name}: {:?}", checked.diagnostics);
        let prepared = Evaluator::new_with_sources(Vec::new(), sources)
            .prepare_test_program(Arc::new(parsed.arena), source_id, checked)
            .expect("local diagnostic fixture should prepare");
        let columns: Vec<_> = expected.split('\t').collect();
        for force_frames in [false, true] {
            let result = prepared.eval_test(
                "observed",
                Value::Unit,
                false,
                force_frames,
                Vec::new(),
                TestCancellation::default(),
            );
            assert_eq!(result.output.status, 0, "{name}: {:?}", result.output.diagnostics);
            let Some(Value::Result(result)) = result.result else {
                panic!("{name}: expected the returned Result");
            };
            match (columns.as_slice(), result) {
                (["ok", integer], ResultValue::Ok(value)) => {
                    assert_eq!(*value, Value::Int(integer.parse().unwrap()), "{name}");
                }
                (
                    ["err", family, variant, kind, message, code, payload_message, cause_family, cause_variant, cause_message, frame_rows],
                    ResultValue::Err(value),
                ) => {
                    let Value::Error(error) = value.as_ref() else {
                        panic!("{name}: expected the nominal error value");
                    };
                    assert_eq!(
                        (&*error.family, &*error.variant, &*error.kind, &*error.message),
                        (*family, *variant, *kind, *message),
                        "{name}"
                    );
                    assert_eq!(
                        error.payload.get("code"),
                        Some(&Value::Int(code.parse().unwrap())),
                        "{name}"
                    );
                    assert!(
                        matches!(error.payload.get("message"), Some(Value::Str(text)) if text.as_ref() == *payload_message),
                        "{name}: expected the original message payload"
                    );
                    let Some(Value::Error(cause)) = error.cause.as_ref().map(|cause| cause.as_value()) else {
                        panic!("{name}: expected the nominal cause");
                    };
                    assert_eq!(
                        (&*cause.family, &*cause.variant, &*cause.message),
                        (*cause_family, *cause_variant, *cause_message),
                        "{name}"
                    );
                    assert!(cause.contexts.is_empty(), "{name}: cause gained a frame");
                    let expected_frames: Vec<_> = frame_rows.split(';').map(|row| {
                        let (kind, rest) = row.split_once('|').unwrap();
                        let (message, range) = rest.split_once('|').unwrap();
                        let span = if range == "-" {
                            None
                        } else {
                            let (start, end) = range.split_once(':').expect("invalid frame range");
                            Some(Span::new(source_id, start.parse().unwrap(), end.parse().unwrap()))
                        };
                        (kind, (message != "-").then_some(message), span)
                    }).collect();
                    let actual_frames: Vec<_> = error.contexts.iter().map(|frame| {
                        (frame.kind.as_str(), frame.message.as_deref(), frame.span)
                    }).collect();
                    assert_eq!(actual_frames, expected_frames, "{name}, force_frames={force_frames}");
                }
                (_, other) => panic!("{name}: unexpected runtime result {other:?}"),
            }
        }
    }
}

#[cfg(feature = "native-tests")]
#[test]
fn production_matches_lean_assertion_reports() {
    use super::{Evaluator, TestCancellation};
    use crate::runtime::value::{ResultValue, Value};
    use std::fmt::Write;
    use std::sync::Arc;

    let file = "assertion-diagnostics.xsh";
    for (header, source) in cases() {
        let Some(header) = header.strip_prefix("assertion\t") else {
            continue;
        };
        let (name, expected) = header.split_once('\t').unwrap();
        let entry = crate::loader::entry_source_from_text(file, format!("{source}\nproc report() -> Result[Unit, AssertionError] {{ observed() }}\n"));
        let (sources, parsed) = crate::loader::parse_load_entry_source_arena_only(file, entry, Vec::new());
        assert!(parsed.diagnostics.is_empty(), "{name}: {:?}", parsed.diagnostics);
        let source_id = parsed.arena.source_text_source_id().unwrap();
        let checked = Checker::check_compact_declarations(&parsed.arena, &sources, source_id);
        assert!(checked.diagnostics.is_empty(), "{name}: {:?}", checked.diagnostics);
        let prepared = Evaluator::new_with_sources(Vec::new(), sources)
            .prepare_test_program(Arc::new(parsed.arena), source_id, checked)
            .expect("assertion fixture should prepare");
        for force_frames in [false, true] {
            let result = prepared.eval_test(
                "report",
                Value::Unit,
                false,
                force_frames,
                Vec::new(),
                TestCancellation::default(),
            );
            assert_eq!(result.output.status, 0, "{name}: {:?}", result.output.diagnostics);
            let Some(Value::Result(result)) = result.result else {
                panic!("{name}: expected the returned Result");
            };
            match result {
                ResultValue::Ok(value) => {
                    assert_eq!(expected, "ok", "{name}, force_frames={force_frames}");
                    assert_eq!(*value, Value::Unit, "{name}");
                }
                ResultValue::Err(value) => {
                    let expected = expected.strip_prefix("err\t").expect("expected success");
                    let Value::Error(error) = value.as_ref() else {
                        panic!("{name}: expected a nominal assertion failure");
                    };
                    assert_eq!(
                        (&*error.family, &*error.variant, &*error.kind),
                        ("AssertionError", "Failed", "AssertionError.Failed"),
                        "{name}"
                    );
                    let mut actual = String::new();
                    for byte in error.message.as_bytes() {
                        write!(&mut actual, "{byte:02x}").unwrap();
                    }
                    assert_eq!(actual, expected, "{name}, force_frames={force_frames}: {}", error.message);
                    assert!(
                        matches!(error.payload.get("message"), Some(Value::Str(text)) if text.as_ref() == &*error.message),
                        "{name}: expected the reported message in the payload"
                    );
                }
            }
        }
    }
}
