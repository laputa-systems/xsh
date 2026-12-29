use super::Checker;
use crate::diagnostic::Severity;
use crate::execution::script::{RunOptions, run_script};
use crate::source::{SourceId, Span};
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_return_domains() {
    let corpus = crate::lean_corpus::lines("ReturnDomainCases", "XSH_LEAN_RETURN_DOMAIN_CORPUS")
        .collect::<Result<Vec<_>, _>>().unwrap().join("\n");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors, expression, checked type, exit status, stderr substring");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("return_domain.xsh");
    let source_id = SourceId::new(0);
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, codes, expression, expected_type, status, expected_stderr] = fields.as_slice() else {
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
        let mut expected = codes.split(',').filter(|code| *code != "-").collect::<Vec<_>>();
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected, "{label}: {:?}", checked.diagnostics);
        if !expected.is_empty() { continue; }
        if *expression != "-" {
            let start = source.rfind(*expression).expect("missing observed expression");
            let span = Span::new(source_id, start, start + expression.len());
            let actual_type = parsed.arena.symbol_owner().with_current(|| {
                checked.expr_types.get(&span).map(ToString::to_string)
            });
            assert_eq!(actual_type.as_deref(), Some(*expected_type), "{label}: {expression}");
        }
        std::fs::write(&path, &source).unwrap();
        let output = run_script(RunOptions {
            script: path.to_str().unwrap().to_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        assert_eq!(output.status, status.parse::<u8>().unwrap(), "{label}: {}", String::from_utf8_lossy(&output.stderr));
        assert!(output.stdout.is_empty(), "{label}: {:?}", output.stdout);
        if *expected_stderr == "-" {
            assert!(output.stderr.is_empty(), "{label}: {:?}", output.stderr);
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains(*expected_stderr), "{label}: {stderr}");
        }
    }
}
