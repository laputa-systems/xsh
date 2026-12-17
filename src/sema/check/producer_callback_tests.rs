use super::Checker;
use crate::diagnostic::{DiagnosticCode, LabelStyle, Severity};
use crate::execution::script::{RunOptions, run_script};
use crate::source::SourceId;
use crate::syntax::parser::Parser;

#[test]
fn production_matches_lean_producer_callback_effects() {
    let corpus = include_str!("../../../formal/corpora/ProducerCallbackCases.txt");
    let (header, cases) = corpus.trim_end().split_once("\n\n").unwrap();
    assert_eq!(header, "# case, denied effect@expression");

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("producer_callback.xsh");
    for case in cases.split("\n\n") {
        let (row, source) = case.split_once('\n').unwrap();
        let (name, observation) = row.split_once('\t').unwrap();
        let (denials, stdout) = observation
            .split_once('\t')
            .map_or((observation, None), |(denials, stdout)| (denials, Some(stdout)));
        if let Some((caller, module)) = source.split_once("\n# fixture: helper.xsh\n") {
            check_imported_callback(directory.path(), &path, name, caller, module, denials, stdout);
            continue;
        }
        let source = format!("{source}\n");
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), &source);
        assert!(parsed.diagnostics.is_empty(), "{name}: {:?}", parsed.diagnostics);
        let checked = Checker::check_arena(&parsed.arena, &source);
        let mut actual = Vec::new();
        for diagnostic in checked.diagnostics.iter().filter(|d| d.severity == Severity::Error) {
            assert_eq!(
                diagnostic.code,
                Some(DiagnosticCode::CheckEffectViolation),
                "{name}: {diagnostic:?}"
            );
            let effect = ["time", "error", "io"]
                .into_iter()
                .find(|effect| diagnostic.message.contains(&format!("`{effect}`")))
                .unwrap_or_else(|| panic!("{name}: unexpected effect in {diagnostic:?}"));
            let primary = diagnostic
                .labels
                .iter()
                .find(|label| label.style == LabelStyle::Primary)
                .expect("effect diagnostic without a primary label");
            let expression = &source[primary.span.start()..primary.span.end()];
            actual.push(format!("{effect}@{expression}"));
        }
        let mut expected: Vec<_> = denials.split('|').filter(|denial| *denial != "-").collect();
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(actual, expected, "{name}: {:?}", checked.diagnostics);

        if expected.is_empty() {
            std::fs::write(&path, &source).unwrap();
            let output = run_script(RunOptions {
                script: path.to_str().unwrap().to_owned(),
                args: Vec::new(),
                coverage_trace_dir: None,
            });
            assert_eq!(
                output.status,
                0,
                "{name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            if let Some(stdout) = stdout {
                let expected = stdout.replace('|', "\n") + "\n";
                assert_eq!(output.stdout, expected.as_bytes(), "{name}: stdout");
            }
        }
    }
}

fn check_imported_callback(
    directory: &std::path::Path,
    path: &std::path::Path,
    name: &str,
    caller: &str,
    module: &str,
    denials: &str,
    stdout: Option<&str>,
) {
    // Exercise the real module loader; the single-arena replay does not resolve imports.
    std::fs::write(directory.join("helper.xsh"), format!("{module}\n")).unwrap();
    std::fs::write(path, format!("{caller}\n")).unwrap();
    let output = run_script(RunOptions {
        script: path.to_str().unwrap().to_owned(),
        args: Vec::new(),
        coverage_trace_dir: None,
    });
    let stderr = String::from_utf8_lossy(&output.stderr);
    if denials == "-" {
        assert_eq!(output.status, 0, "{name}: {stderr}");
        assert!(stderr.is_empty(), "{name}: {stderr}");
        let expected = stdout.expect("imported success needs a trace").replace('|', "\n") + "\n";
        assert_eq!(output.stdout, expected.as_bytes(), "{name}: stdout");
        return;
    }

    assert_eq!(output.status, 2, "{name}: {stderr}");
    assert!(output.stdout.is_empty(), "{name}: stdout");
    let diagnostics: Vec<_> = stderr.lines().filter(|line| line.starts_with("err[")).collect();
    let mut expected = Vec::new();
    for denial in denials.split('|') {
        let (effect, expression) = denial.split_once('@').unwrap();
        assert!(stderr.contains(expression), "{name}: {stderr}");
        expected.push(format!(
            "err[check.effect-violation]: effect `{effect}` required by `helper.relay` is not in caller's declared effects"
        ));
    }
    assert_eq!(diagnostics, expected, "{name}: {stderr}");
}
