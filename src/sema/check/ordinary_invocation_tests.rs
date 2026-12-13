use super::Checker;
use crate::diagnostic::Severity;
use crate::execution::script::{RunOptions, run_script};
use crate::source::{SourceId, Span};
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_ordinary_invocation() {
    production_matches_replay_corpus(
        include_str!("../../../formal/corpora/OrdinaryInvocationCases.txt"),
        "# case, checker error, call expression, call type",
    );
}

#[test]
fn production_matches_lean_variadic_layout() {
    production_matches_replay_corpus(
        include_str!("../../../formal/corpora/VariadicLayoutCases.txt"),
        "# case, checker errors, call expression, call type",
    );
}

#[test]
fn production_matches_lean_ordinary_joins() {
    production_matches_replay_corpus(
        include_str!("../../../formal/corpora/OrdinaryJoinCases.txt"),
        "# case, checker errors, observed expression, observed type",
    );
}

fn production_matches_replay_corpus(corpus: &str, expected_header: &str) {
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, expected_header);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ordinary_invocation.xsh");
    let source_id = SourceId::new(0);
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, error, call, result] = fields.as_slice() else {
            panic!("invalid case header {header}");
        };
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(source_id, &source);
        assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let mut errors: Vec<_> = checked
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.code.expect("checker error without code").name())
            .collect();
        if *error != "-" {
            let mut expected: Vec<_> = error.split(',').collect();
            errors.sort_unstable();
            expected.sort_unstable();
            assert_eq!(errors, expected, "{label}: {:?}", checked.diagnostics);
            continue;
        }

        assert!(errors.is_empty(), "{label}: {:?}", checked.diagnostics);
        let start = source.find(&format!("let observed = {call}"))
            .expect("missing observed call") + "let observed = ".len();
        let span = Span::new(source_id, start, start + call.len());
        let actual = parsed.arena.symbol_owner().with_current(|| {
            checked.expr_types.get(&span).map(ToString::to_string)
        });
        assert_eq!(actual.as_deref(), Some(*result), "{label}: {call}");

        std::fs::write(&path, &source).unwrap();
        let output = run_script(RunOptions {
            script: path.to_str().unwrap().to_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        assert_eq!(output.status, 0, "{label}: {}", String::from_utf8_lossy(&output.stderr));
    }
}
