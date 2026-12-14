use super::{CheckOutput, Checker};
use crate::diagnostic::Severity;
use crate::execution::script::{RunOptions, run_script};
use crate::sema::arguments::StaticArgumentKind;
use crate::sema::schemes::SchemeType;
use crate::sema::types::{CallableKind, Type};
use crate::source::{SourceId, Span};
use crate::syntax::parser::Parser;

const CORPUS: &str = include_str!("../../../formal/corpora/ApplicationProvenanceCases.txt");

fn check_scheme(checked: &CheckOutput, kind: &str, origin: &str, sites: &str, case: &str) {
    let declaration = checked.checked_declarations.functions.values()
        .find(|decl| decl.name.as_str() == "probe").expect("missing probe declaration");
    let scheme = declaration.scheme.as_ref().expect("missing inferred scheme");
    let kind = match kind {
        "pure" => CallableKind::Pure,
        "proc" => CallableKind::Proc,
        _ => panic!("{case}: invalid kind"),
    };
    assert_eq!(scheme.kind(), kind, "{case}");
    let value = &scheme.params().iter()
        .find(|parameter| parameter.name.as_str() == "value").unwrap().ty;
    let SchemeType::Parameter(binder) = value else {
        panic!("{case}: the formal must retain a type variable, got {value:?}");
    };
    assert!(scheme.type_parameters().contains(binder), "{case}");
    let action = scheme.params().iter().find(|parameter| parameter.name.as_str() == "action");
    let applications = &scheme.callable().requirements().applications;
    let mut observed = Vec::new();
    for application in applications {
        let invocation = application.invocation().expect("expected an invocation requirement");
        assert_eq!(Some(&invocation.callee), action.map(|parameter| &parameter.ty), "{case}");
        let [argument] = invocation.arguments.as_ref() else {
            panic!("{case}: expected a unary callback");
        };
        assert_eq!(&argument.ty, value, "{case}: application should use the formal");
        let site = match argument.kind {
            StaticArgumentKind::Named(name) => name.as_str().to_string(),
            StaticArgumentKind::Positional => "-".to_owned(),
            StaticArgumentKind::Splice => panic!("{case}: unexpected splice"),
        };
        let suffix = if invocation.proc_returns.is_empty() { "" } else { "+" };
        observed.push(format!("{site}{suffix}"));
        for envelope in invocation.proc_returns.iter() {
            assert!(envelope.propagated_errors.is_empty(), "{case}");
            assert_eq!(&envelope.result, scheme.return_type(), "{case}: envelope result");
        }
        if origin == "application" && kind == CallableKind::Pure {
            assert_eq!(&invocation.result, scheme.return_type(), "{case}: application result");
        }
    }
    observed.sort_unstable();
    let mut expected = sites.split(',').filter(|site| !site.is_empty()).collect::<Vec<_>>();
    expected.sort_unstable();
    assert_eq!(observed, expected, "{case}: invocation requirements");

    if origin == "formal" {
        match kind {
            CallableKind::Pure => assert_eq!(scheme.return_type(), value, "{case}"),
            CallableKind::Proc => {
                let SchemeType::Result(success, error) = scheme.return_type() else {
                    panic!("{case}: the formal should be wrapped in Result");
                };
                assert_eq!(success.as_ref(), value, "{case}: Result payload");
                assert_eq!(error.as_ref(), &SchemeType::Ground(Type::Error), "{case}: error type");
            }
            CallableKind::Stream => unreachable!(),
        }
    }
}

#[test]
fn production_matches_lean_application_provenance() {
    let (header, cases) = CORPUS.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# case, error, kind, return origin, invocation sites, observed types");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("application_provenance.xsh");
    let source_id = SourceId::new(0);
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let columns = header.split('\t').collect::<Vec<_>>();
        let [label, error, kind, origin, sites, types] = columns.as_slice() else {
            panic!("invalid case header {header}");
        };
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(source_id, &source);
        assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let errors: Vec<_> = checked.diagnostics.iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.code.expect("checker error without code").name())
            .collect();
        if *error != "-" {
            assert_eq!(errors, [*error], "{label}: {:?}", checked.diagnostics);
            continue;
        }

        assert!(errors.is_empty(), "{label}: {:?}", checked.diagnostics);
        parsed.arena.symbol_owner().with_current(|| {
            check_scheme(&checked, kind, origin, sites, label);
            for (index, expected) in types.split(';').enumerate() {
                let binding = format!("let observed_{index} = ");
                let start = source.find(&binding).expect("missing observation") + binding.len();
                let end = start + source[start..].find('\n').unwrap();
                let span = Span::new(source_id, start, end);
                let actual = checked.expr_types.get(&span).map(ToString::to_string);
                assert_eq!(actual.as_deref(), Some(expected), "{label}: {}", &source[start..end]);
            }
        });
        std::fs::write(&path, &source).unwrap();
        let output = run_script(RunOptions {
            script: path.to_str().unwrap().to_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        assert_eq!(output.status, 0, "{label}: {}", String::from_utf8_lossy(&output.stderr));
    }
}
