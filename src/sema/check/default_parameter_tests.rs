use super::Checker;
use crate::diagnostic::Severity;
use crate::execution::script::{RunOptions, run_script};
use crate::source::SourceId;
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_default_parameters() {
    let corpus = include_str!("../../../formal/corpora/DefaultParameterCases.txt");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("default_parameter.xsh");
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
