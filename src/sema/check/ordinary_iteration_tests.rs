use super::{CheckedBuiltinCall, Checker};
use crate::diagnostic::Severity;
use crate::source::{SourceId, Span};
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_ordinary_iteration() {
    let corpus = crate::lean_corpus::lines("OrdinaryIterationCases", "XSH_LEAN_ORDINARY_ITERATION_CORPUS")
        .collect::<Result<Vec<_>, _>>().unwrap().join("\n");
    let (header, cases) = corpus.split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors, item expression, item type, checked range call");
    let source_id = SourceId::new(0);
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, diagnostics, expression, expected_type, range] = fields.as_slice() else {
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

        let observed_span = |text: &str| {
            let start = source.rfind(text).expect("missing observed expression");
            Span::new(source_id, start, start + text.len())
        };
        if *expression != "-" {
            let span = observed_span(expression);
            let actual_type = parsed.arena.symbol_owner().with_current(|| {
                checked.expr_types.get(&span).map(ToString::to_string)
            });
            assert_eq!(actual_type.as_deref(), Some(*expected_type), "{label}: {expression}");
        }
        if *range != "-" {
            let (selection, expression) = range.split_at(1);
            assert!(matches!(selection, "+" | "-"), "{label}: invalid range marker");
            let selected = checked.checked_control_flow.builtin_calls.get(&observed_span(expression))
                == Some(&CheckedBuiltinCall::Range);
            assert_eq!(selected, selection == "+", "{label}: {expression}");
        }
    }
}

#[test]
fn production_matches_lean_finite_iteration() {
    use crate::execution::script::{RunOptions, run_script};

    let corpus = include_str!("../../../formal/corpora/FiniteIterationCases.txt");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors, observed expressions, observed types");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("finite_iteration.xsh");
    let source_id = SourceId::new(0);
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, diagnostics, expressions, types] = fields.as_slice() else {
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
        if !expected.is_empty() {
            continue;
        }

        let expressions: Vec<_> = expressions.split(';').collect();
        let types: Vec<_> = types.split(';').collect();
        assert_eq!(expressions.len(), types.len(), "{label}");
        for (expression, expected) in expressions.into_iter().zip(types) {
            let start = source.rfind(expression).expect("missing observed item");
            let span = Span::new(source_id, start, start + expression.len());
            let actual = parsed.arena.symbol_owner().with_current(|| {
                checked.expr_types.get(&span).map(ToString::to_string)
            });
            assert_eq!(actual.as_deref(), Some(expected), "{label}: {expression}");
        }

        std::fs::write(&path, &source).unwrap();
        let output = run_script(RunOptions {
            script: path.to_str().unwrap().to_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        assert_eq!(output.status, 0, "{label}: {}", String::from_utf8_lossy(&output.stderr));
    }
}
