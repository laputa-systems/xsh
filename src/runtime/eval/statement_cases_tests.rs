use crate::execution::script::{RunOptions, run_script};

const CORPUS: &str = include_str!("../../../formal/corpora/StatementCases.txt");

#[test]
fn statement_case_runtime_digest_matches_lean() {
    let mut hash = blake3::Hasher::new();
    let spans = [
        (include_str!("../eval.rs"), "fn script_status_from_value(", "fn trace_epoch_us("),
        (include_str!("lowered_run/indexed_run/values.rs"), "    pub(super) fn indexed_question_value(", "    fn eval_indexed_registered_method_value("),
        (include_str!("lowered_run/indexed_run/cleanup_policy.rs"), "pub(in crate::runtime::eval) fn next_due_defer(", "#[derive(Debug, PartialEq, Eq)]"),
    ];
    for (source, start, end) in spans {
        let offset = source.find(start).expect(start);
        let (span, _) = source[offset..].split_once(end).expect(end);
        hash.update(span.as_bytes());
    }
    assert_eq!(Some(hash.finalize().to_hex().as_str()), CORPUS.lines().next());
}

#[test]
fn production_matches_lean_statement_cases() {
    let (_, cases) = CORPUS.split_once('\n').unwrap();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("statement.xsh");
    let mut count = 0;
    for case in cases.trim_end().split("\n\n") {
        let (header, source) = case.split_once('\n').unwrap();
        let mut fields = header.split('\t');
        let label = fields.next().unwrap();
        let status: u8 = fields.next().unwrap().parse().unwrap();
        let log: i64 = fields.next().unwrap().parse().unwrap();
        assert!(fields.next().is_none());
        let (counter, body) = source.split_once('\n').unwrap();
        assert_eq!(counter, "var log = 0");
        // Register first so the observer prints after every cleanup in the case.
        let observed = format!("{counter}\ndefer {{ print ${{log}} }}\n{body}\n");
        std::fs::write(&path, observed).unwrap();
        let output = run_script(RunOptions {
            script: path.to_str().unwrap().to_owned(),
            args: Vec::new(),
            coverage_trace_dir: None,
        });
        assert_eq!(output.status, status, "{label}: {}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(output.stdout, format!("{log}\n").as_bytes(), "{label}");
        if label == "question failure unwinds script" {
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains("question cleanup original error"), "{stderr}");
        } else if label == "optional fallback raises" {
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stderr.contains("optional fallback tail marker"), "{stderr}");
        } else if matches!(
            label,
            "present optional skips failing tail" | "captured failure cleans up before recovery"
        ) {
            assert!(output.stderr.is_empty(), "{:?}", output.stderr);
        }
        count += 1;
    }
    assert_eq!(count, 19);
}

#[test]
fn production_matches_lean_ordinary_scope_contexts() {
    let program = include_str!("../../../formal/tests/spec/ordinary_scopes.xsh");
    let observations = include_str!("../../../formal/corpora/OrdinaryScopeCases.txt");
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("ordinary_scopes.xsh");
    std::fs::write(&path, format!("{program}\n{observations}")).unwrap();

    let output = run_script(RunOptions {
        script: path.to_str().unwrap().to_owned(),
        args: Vec::new(),
        coverage_trace_dir: None,
    });
    assert_eq!(
        output.status,
        0,
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
