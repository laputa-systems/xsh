use super::Checker;
use crate::diagnostic::Severity;
use crate::execution::script::{RunOptions, run_script};
use crate::source::{SourceId, Span};
use crate::syntax::parser::Parser;

const CORPUS: &str = include_str!("../../../formal/corpora/ConversionCases.txt");

fn cases() -> impl Iterator<Item = (&'static str, &'static str)> {
    let (header, cases) = CORPUS.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# Concrete conversion observations v1");
    cases.split("\n\n").map(|case| case.split_once('\n').unwrap())
}

#[test]
fn production_matches_lean_concrete_conversion_admission() {
    let source_id = SourceId::new(0);
    let mut count = 0;
    let mut accepted = 0;
    for (header, source) in cases() {
        let Some(header) = header.strip_prefix("checker\t") else { continue; };
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, operation, result_type, expression, expected] = fields.as_slice() else {
            panic!("invalid case header: {header}");
        };
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(source_id, &source);
        assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let span_start = source.rfind(*expression).expect("missing conversion");
        let span = Span::new(source_id, span_start, span_start + expression.len());
        let actual = checked.diagnostics.iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| {
                let note = if diagnostic.notes.is_empty() {
                    "-"
                } else {
                    assert_eq!(diagnostic.notes.len(), 1, "{label}: {:?}", diagnostic.notes);
                    &diagnostic.notes[0]
                };
                format!("{}~{}", diagnostic.code.expect("checker error without code").name(), note)
            }).collect::<Vec<_>>();
        let mut actual_sorted = actual;
        actual_sorted.sort_unstable();
        let mut expected_sorted = expected.split('|').filter(|row| *row != "-").collect::<Vec<_>>();
        expected_sorted.sort_unstable();
        assert_eq!(actual_sorted, expected_sorted, "{label}: {:?}", checked.diagnostics);
        let selected = checked.conversions.get(&span).map(|conversion| format!("{conversion:?}"));
        if *operation == "-" {
            assert!(selected.is_none(), "{label}: rejected conversion published an operation");
        } else {
            assert_eq!(selected.as_deref(), Some(*operation), "{label}");
            accepted += 1;
        }
        if *result_type != "-" {
            let actual = parsed.arena.symbol_owner().with_current(|| {
                checked.expr_types.get(&span).map(ToString::to_string)
            });
            assert_eq!(actual.as_deref(), Some(*result_type), "{label}");
        }
        count += 1;
    }
    assert_eq!(count, 234);
    assert_eq!(accepted, 24);
}

#[test]
fn production_matches_lean_concrete_conversion_operations() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("conversion.xsh");
    let mut count = 0;
    for (header, source) in cases() {
        let Some(label) = header.strip_prefix("runtime\t") else { continue; };
        std::fs::write(&path, format!("{source}\n")).unwrap();
        let output = run_script(RunOptions {
            script: path.to_str().unwrap().to_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        assert_eq!(output.status, 0, "{label}: {}", String::from_utf8_lossy(&output.stderr));
        assert!(output.stdout.is_empty(), "{label}: {:?}", output.stdout);
        assert!(output.stderr.is_empty(), "{label}: {:?}", output.stderr);
        count += 1;
    }
    assert_eq!(count, 21);
}

#[test]
fn production_matches_lean_conversion_failure_rendering() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("conversion.xsh");
    let mut count = 0;
    for (header, source) in cases() {
        let Some(header) = header.strip_prefix("failure\t") else { continue; };
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, target, operation] = fields.as_slice() else {
            panic!("invalid failure header: {header}");
        };
        let mut summaries = Vec::new();
        for expression in [format!("value as {target}"), format!("{operation}?")] {
            std::fs::write(&path, format!("{source}\nlet _ = {expression}\n")).unwrap();
            let output = run_script(RunOptions {
                script: path.to_str().unwrap().to_owned(),
                args: Vec::new(),
                coverage_trace_dir: None,
            });
            assert_eq!(output.status, 3, "{label}: {}", String::from_utf8_lossy(&output.stderr));
            assert!(output.stdout.is_empty(), "{label}: {:?}", output.stdout);
            // The error kind/message must be identical. Source positions and
            // tracebacks legitimately differ between the two spellings.
            let summary = String::from_utf8(output.stderr).unwrap();
            let first = summary.lines().next().expect("missing error summary");
            assert!(first.starts_with("err: "), "{label}: {summary}");
            summaries.push(first.to_owned());
        }
        assert_eq!(summaries[0], summaries[1], "{label}");
        count += 1;
    }
    assert_eq!(count, 9);
}
