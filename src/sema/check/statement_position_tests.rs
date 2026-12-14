use super::Checker;
use crate::diagnostic::Severity;
use crate::execution::script::{RunOptions, run_script};
use crate::source::SourceId;
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_statement_positions() {
    let lines = crate::lean_corpus::lines(
        "StatementPositionCases",
        "XSH_LEAN_STATEMENT_POSITION_CORPUS",
    );
    let corpus = lines.collect::<Result<Vec<_>, _>>().unwrap().join("\n");
    let (header, cases) = corpus.split_once("\n\n").unwrap();
    assert_eq!(header, "# case, checker errors and optional script status");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("position.xsh");
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let fields = header.split('\t').collect::<Vec<_>>();
        let [label, diagnostic, status] = fields.as_slice() else {
            panic!("invalid case header {header}");
        };
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{label}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let errors = checked.diagnostics.iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.code.expect("checker error without code").name())
            .collect::<Vec<_>>();
        let expected = if *diagnostic == "-" { &[][..] } else { &[*diagnostic][..] };
        assert_eq!(errors, expected, "{label}: {:?}", checked.diagnostics);

        if *status != "-" {
            std::fs::write(&path, &source).unwrap();
            let output = run_script(RunOptions {
                script: path.to_str().unwrap().to_owned(),
                args: Vec::new(),
                coverage_trace_dir: None,
            });
            assert_eq!(output.status, status.parse::<u8>().unwrap(), "{label}: {}", String::from_utf8_lossy(&output.stderr));
            assert!(output.stdout.is_empty(), "{label}: {:?}", output.stdout);
        }
    }
}
