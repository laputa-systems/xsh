use crate::execution::script::{RunOptions, run_script};

#[test]
fn production_matches_lean_guarded_postfix_order() {
    let corpus = include_str!("../../../formal/corpora/GuardedPostfixCases.txt");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# Guarded postfix observations v1");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("guarded-postfix.xsh");
    let mut count = 0;
    for case in cases.split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let (name, expected) = header.split_once('\t').unwrap();
        std::fs::write(&path, source).unwrap();
        let output = run_script(RunOptions {
            script: path.to_str().unwrap().to_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        assert_eq!(output.status, 0, "{name}: {}", String::from_utf8_lossy(&output.stderr));
        let expected = format!("{}\n", expected.replace(',', "\n"));
        assert_eq!(output.stdout, expected.as_bytes(), "{name}");
        assert!(output.stderr.is_empty(), "{name}: {:?}", output.stderr);
        count += 1;
    }
    assert_eq!(count, 19);
}
