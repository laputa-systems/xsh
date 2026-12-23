use super::Checker;
use crate::diagnostic::{DiagnosticCode, Severity};
use crate::source::{SourceId, Span};
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_result_control_typing() {
    let lines = crate::lean_corpus::lines("ResultControlCases", "XSH_LEAN_RESULT_CONTROL_CORPUS");
    let corpus = lines.collect::<Result<Vec<_>, _>>().unwrap().join("\n");
    let (header, cases) = corpus.split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors, observed expression, checked type or condition use");
    let source_id = SourceId::new(0);
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, diagnostics, expression, expected_type] = fields.as_slice() else {
            panic!("invalid case header {header}");
        };
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(source_id, &source);
        assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let mut actual = checked.diagnostics.iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.code.expect("checker error without code").name())
            .collect::<Vec<_>>();
        let mut expected = diagnostics.split(',').filter(|code| *code != "-").collect::<Vec<_>>();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected, "{label}: {:?}", checked.diagnostics);

        if *expression != "-" {
            // A handler binder can share the spelling of its later use.
            let start = source.rfind(*expression).expect("missing observed expression");
            let span = Span::new(source_id, start, start + expression.len());
            if matches!(*expected_type, "condition-propagates" | "condition-data") {
                assert!(checked.expr_types.get(&span).is_some(), "{label}: observed operand was not checked: {expression}");
                assert_eq!(
                    checked.propagating_conditions.contains(&span),
                    *expected_type == "condition-propagates",
                    "{label}: {expression}",
                );
                continue;
            }
            let actual_type = parsed.arena.symbol_owner().with_current(|| {
                checked.expr_types.get(&span).map(ToString::to_string)
            });
            assert_eq!(actual_type.as_deref(), Some(*expected_type), "{label}: {expression}");
        }
    }
}

#[test]
fn generic_stream_propagation_checks_its_resolved_error_domain() {
    for (body, expected) in [
        ("stream samples(unused, status: Result[Unit, Int]) [error] -> Stream[Int] { let _ = unused; let _ = status?; yield 1 }\n", Some(DiagnosticCode::CheckTryError)),
        ("stream samples(unused, ready: Result[Bool, Int]) [error] -> Stream[Int] { let _ = unused; if ready { yield 1 }; yield 2 }\n", Some(DiagnosticCode::CheckTryError)),
        ("stream samples(unused, batch: Result[List[Int], Int]) [error] -> Stream[Int] { let _ = unused; for sample in batch { yield sample } }\n", Some(DiagnosticCode::CheckTryError)),
        ("stream samples(unused, status: Result[Unit, Str]) [error] -> Stream[Int] { let _ = unused; let _ = status?; yield 1 }\n", None),
        ("error SampleError = Failed(message: Str)\nstream samples(unused, status: Result[Unit, SampleError]) [error] -> Stream[Int] { let _ = unused; let _ = status?; yield 1 }\n", None),
        ("error SampleError = Failed(message: Str)\nerror OtherError = Broken(message: Str)\nstream samples(unused, status: Result[Unit, Union[SampleError, OtherError]]) [error] -> Stream[Int] { let _ = unused; let _ = status?; yield 1 }\n", None),
        ("error SampleError = Failed(message: Str)\nstream samples(unused, status: Result[Unit, Union[SampleError, Str]]) [error] -> Stream[Int] { let _ = unused; let _ = status?; yield 1 }\n", Some(DiagnosticCode::CheckTryError)),
        ("stream samples(unused, status: Result[Unit, Int]) [error] -> Stream[Int] { let _ = unused; let _ = try { status? }; yield 1 }\n", None),
    ] {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), body);
        assert!(parsed.diagnostics.is_empty(), "{body}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, body);
        let errors = checked.diagnostics.iter().filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.code.expect("checker error without a code"))
            .collect::<Vec<_>>();
        assert_eq!(errors, expected.into_iter().collect::<Vec<_>>(), "{body}: {:?}", checked.diagnostics);
    }
}

#[test]
fn production_matches_lean_authored_result_tails() {
    use crate::execution::script::{RunOptions, run_script};

    let corpus = include_str!("../../../formal/corpora/AuthoredTailCases.txt");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("authored_result_tail.xsh");
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let (label, codes) = header.split_once('\t').unwrap();
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let mut actual = checked.diagnostics.iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.code.expect("checker error without code").name())
            .collect::<Vec<_>>();
        let mut expected = codes.split(',').filter(|code| *code != "-").collect::<Vec<_>>();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected, "{label}: {:?}", checked.diagnostics);
        if expected.is_empty() {
            std::fs::write(&path, &source).unwrap();
            let output = run_script(RunOptions {
                script: path.to_str().unwrap().to_owned(),
                args: Vec::new(),
                coverage_trace_dir: None,
            });
            assert_eq!(output.status, 0, "{label}: {}", String::from_utf8_lossy(&output.stderr));
            assert!(output.stdout.is_empty(), "{label}: {:?}", output.stdout);
        }
    }
}
