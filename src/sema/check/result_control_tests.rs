use super::Checker;
use crate::diagnostic::Severity;
use crate::source::{SourceId, Span};
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_result_control_typing() {
    let lines = crate::lean_corpus::lines("ResultControlCases", "XSH_LEAN_RESULT_CONTROL_CORPUS");
    let corpus = lines.collect::<Result<Vec<_>, _>>().unwrap().join("\n");
    let (header, cases) = corpus.split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors, observed expression, checked type");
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
            let actual_type = parsed.arena.symbol_owner().with_current(|| {
                checked.expr_types.get(&span).map(ToString::to_string)
            });
            assert_eq!(actual_type.as_deref(), Some(*expected_type), "{label}: {expression}");
        }
    }
}
