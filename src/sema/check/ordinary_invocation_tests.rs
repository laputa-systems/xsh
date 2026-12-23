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

#[test]
fn production_matches_lean_contextual_results() {
    production_matches_replay_corpus(
        include_str!("../../../formal/corpora/ContextualResultCases.txt"),
        "# case, checker errors, observed expression, observed type",
    );
}

#[test]
fn production_matches_lean_quantified_rows() {
    production_matches_replay_corpus(
        include_str!("../../../formal/corpora/QuantifiedRowCases.txt"),
        "# case, checker errors, observed expression, observed type",
    );
}

#[test]
fn recursive_row_schemes_keep_open_tails_and_independent_clients() {
    use crate::sema::schemes::{SchemeRowTail, SchemeType};
    use crate::sema::types::Type;
    use crate::symbol::Name;

    let source = concat!(
        "pure left(row, count) { if count == 0 { let {outer: {payload, ..}, ..} = row; payload } else { right(row, count - 1) } }\n",
        "pure right(row, count) { if count == 0 { let {outer: {payload, ..}, ..} = row; payload } else { left(row, count - 1) } }\n",
        "let n = left({outer: {payload: 7}}, 2)\n",
        "let s = right(row: {spare: false, outer: {spare: 6, payload: \"row\"}}, count: 3)\n",
        "assert n == 7\nassert s == \"row\"\n",
    );
    let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    parsed.arena.symbol_owner().with_current(|| {
        let checked = Checker::check_arena(&parsed.arena, source);
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        assert_eq!(checked.function_body_check_entries, 2);
        assert_eq!(checked.checked_declarations.functions.len(), 2);
        let outer = Name::intern("outer");
        let payload = Name::intern("payload");
        for declaration in checked.checked_declarations.functions.values() {
            let scheme = declaration.scheme.as_ref().expect("missing recursive row scheme");
            assert_eq!(scheme.type_parameters().len(), 1);
            assert_eq!(scheme.row_parameters().len(), 2);
            let SchemeType::Record { fields, tail: SchemeRowTail::Parameter(outer_tail) } =
                &scheme.params()[0].ty
            else {
                panic!("expected open outer row for {}", declaration.name);
            };
            let SchemeType::Record { fields: nested, tail: SchemeRowTail::Parameter(inner_tail) } =
                fields.get(&outer).expect("missing outer field")
            else {
                panic!("expected open inner row for {}", declaration.name);
            };
            assert_ne!(outer_tail, inner_tail);
            assert_eq!(nested.get(&payload), Some(scheme.return_type()));
            assert_eq!(scheme.params()[1].ty, SchemeType::Ground(Type::Int));
        }
        let calls: Vec<_> = checked.call_instantiations.values()
            .flat_map(|evidence| evidence.instances())
            .collect();
        assert_eq!(calls.len(), 4);
        let peer_edges = calls.iter().filter(|call| {
            call.type_arguments().values().any(SchemeType::contains_parameter) &&
                call.row_arguments().values().all(|row| matches!(row.tail(), SchemeRowTail::Parameter(_)))
        });
        assert_eq!(peer_edges.count(), 2);
        for expected in [Type::Int, Type::Str] {
            let client = calls.iter().find(|call| {
                call.type_arguments().values().any(|ty| ty == &SchemeType::Ground(expected.clone()))
            }).expect("missing independent client instantiation");
            assert_eq!(client.row_arguments().len(), 2);
            assert!(client.row_arguments().values().all(|row| row.tail() == SchemeRowTail::Closed));
        }
    });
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
        let binding = source.match_indices("let observed")
            .find(|(start, _)| *start == 0 || source.as_bytes()[start - 1] == b'\n')
            .map(|(start, _)| start)
            .expect("missing observed binding");
        let line = source[binding..].lines().next().unwrap();
        let (declaration, initializer) = line.split_once(" = ").expect("missing initializer");
        let offset = initializer.find(call).expect("missing observed expression");
        let start = binding + declaration.len() + " = ".len() + offset;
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


#[test]
fn production_matches_lean_authored_callable_contracts() {
    let corpus = include_str!("../../../formal/corpora/AuthoredCallableCases.txt");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors, exact message or -");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("authored_callable.xsh");
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, codes, message] = fields.as_slice() else {
            panic!("invalid case header {header}");
        };
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let errors: Vec<_> = checked.diagnostics.iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .collect();
        let mut actual: Vec<_> = errors.iter()
            .map(|diagnostic| diagnostic.code.expect("checker error without code").name())
            .collect();
        if *codes != "-" {
            let mut expected: Vec<_> = codes.split(',').collect();
            actual.sort_unstable();
            expected.sort_unstable();
            assert_eq!(actual, expected, "{label}: {:?}", checked.diagnostics);
            if *message != "-" {
                assert_eq!(errors.len(), 1, "{label}: {:?}", checked.diagnostics);
                assert_eq!(errors[0].message, *message, "{label}");
            }
            continue;
        }

        assert!(errors.is_empty(), "{label}: {:?}", checked.diagnostics);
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
