//! The committed Lean corpora under `formal/corpora`, which the
//! `production_matches_lean_*` tests compare the Rust code against. Each is
//! the output of `formal/scripts/<name>.lean`; CI's formal job regenerates
//! every one with `lean --run` and fails when it differs from the committed
//! file (`formal/scripts/check-corpora.sh`).

use std::io::{BufRead, BufReader};
use std::path::Path;

/// The lines of the committed corpus `formal/corpora/<name>.txt`, or of
/// `<name>.txt.gz` for a corpus large enough to be committed gzipped. When the
/// environment variable `variable` is set, it names a file to read instead,
/// such as a freshly generated or deliberately altered corpus.
pub(crate) fn lines(name: &str, variable: &str) -> std::io::Lines<Box<dyn BufRead>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("formal/corpora");
    let path = match std::env::var_os(variable) {
        Some(path) => path.into(),
        None if dir.join(format!("{name}.txt.gz")).exists() => dir.join(format!("{name}.txt.gz")),
        None => dir.join(format!("{name}.txt")),
    };
    let file = std::fs::File::open(&path).unwrap_or_else(|error| panic!("cannot open {}: {error}", path.display()));
    let reader: Box<dyn BufRead> = if path.extension().is_some_and(|extension| extension == "gz") {
        Box::new(BufReader::new(flate2::read::GzDecoder::new(file)))
    } else {
        Box::new(BufReader::new(file))
    };
    reader.lines()
}

/// Every `finite_conformance` case in `formal/coverage.json` names a test that
/// CI runs: a library test of this binary that is not ignored, or a test in a
/// `tests/xsh` file, which the native half of CI runs.
#[test]
fn finite_conformance_cases_are_tests_ci_runs() {
    use std::collections::BTreeSet;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(root.join("formal/coverage.json")).expect("cannot read formal/coverage.json");
    let coverage = crate::host_json::parse(&text).expect("formal/coverage.json is JSON");
    let cases = coverage
        .get("finite_conformance")
        .and_then(|value| value.get("cases"))
        .and_then(|value| value.as_seq())
        .expect("finite_conformance.cases is an array");
    let listed = |extra: &[&str]| -> BTreeSet<String> {
        let exe = std::env::current_exe().expect("test binary path");
        let output = std::process::Command::new(exe)
            .args(["--list", "--format", "terse"])
            .args(extra)
            .output()
            .expect("cannot list the library tests");
        assert!(output.status.success(), "listing the library tests failed");
        String::from_utf8(output.stdout)
            .expect("test names are UTF-8")
            .lines()
            .filter_map(|line| line.strip_suffix(": test"))
            .map(str::to_owned)
            .collect()
    };
    let tests = listed(&[]);
    let ignored = listed(&["--ignored"]);
    assert!(!tests.is_empty(), "the library test list is empty");
    for case in cases.iter() {
        let id = case.get("test_id").and_then(|value| value.as_str()).expect("a case has a test_id");
        match id.split_once("::") {
            Some((file, name)) if file.ends_with(".xsh") => {
                let source = std::fs::read_to_string(root.join(file))
                    .unwrap_or_else(|error| panic!("finite conformance case {id}: cannot read {file}: {error}"));
                let declared = source.lines().any(|line| {
                    line.strip_prefix("test ")
                        .and_then(|rest| rest.strip_prefix(name))
                        .is_some_and(|rest| rest.starts_with([' ', '{']))
                });
                assert!(declared, "finite conformance case {id}: {file} declares no test {name}");
            }
            _ => {
                assert!(tests.contains(id), "finite conformance case {id} is not a library test");
                assert!(!ignored.contains(id), "finite conformance case {id} is ignored, so CI never runs it");
            }
        }
    }
}
