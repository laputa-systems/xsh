#![allow(clippy::single_call_fn)]

use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

#[derive(deser::Deserialize)]
struct RouteWitnessArtifact {
    version: u64,
    test_id: String,
    source_hash: String,
    records: Vec<RouteWitnessRecord>,
}

#[derive(deser::Deserialize)]
struct RouteWitnessRecord {
    tag_name: String,
    tag_ordinal: u32,
    route: String,
    mode: String,
}

fn route_witness_files(root: &Path) -> Vec<PathBuf> {
    fn collect(directory: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(directory).expect("read route-witness output directory") {
            let entry = entry.expect("read route-witness directory entry");
            if entry.file_type().expect("inspect route-witness entry").is_dir() {
                collect(&entry.path(), files);
            } else if entry.file_name() == "route-witness.json" {
                files.push(entry.path());
            }
        }
    }

    let mut files = Vec::new();
    collect(root, &mut files);
    files
}

fn assert_route_witness(
    output_dir: &Path,
    test_id: &str,
    source: &[u8],
    route: &str,
    mode: &str,
) {
    let files = route_witness_files(output_dir);
    assert_eq!(files.len(), 1, "expected one child witness artifact");
    let text = fs::read_to_string(&files[0]).expect("read route-witness artifact");
    let artifact: RouteWitnessArtifact =
        deser_json::from_str(&text).expect("parse route-witness artifact");
    assert_eq!(artifact.version, 1);
    assert_eq!(artifact.test_id, test_id);
    assert_eq!(artifact.source_hash, sha256_hex(source));
    assert!(!artifact.records.is_empty());
    assert!(artifact.records.iter().any(|record| {
        record.tag_name == "ExprEmptyMap"
            && record.tag_ordinal == 49
            && record.route == route
            && record.mode == mode
    }));
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut encoded = String::with_capacity(digest.len() * 2);
    for byte in digest {
        encoded.push(char::from(HEX_DIGITS[(byte >> 4) as usize]));
        encoded.push(char::from(HEX_DIGITS[(byte & 0x0f) as usize]));
    }
    encoded
}

fn cli_tempdir() -> TempDir {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let scratch = repository.join(".work/tmp");
    fs::create_dir_all(&scratch).expect("create repository scratch directory");
    TempDir::new_in(scratch).expect("create CLI test fixture")
}

#[test]
fn xsht_reports_non_utf8_argument_without_panicking() {
    let raw_path = std::ffi::OsString::from_vec(b"raw\xffpath.xsh".to_vec());
    let output = Command::new(test_bin!("xsht"))
        .arg("check")
        .arg(raw_path)
        .output()
        .expect("run xsht");

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "xsht: argument 2 is not valid UTF-8\n"
    );
}

#[test]
fn test_list_returns_test_and_invalid_file_ids_in_sorted_order() {
    let root = TempDir::new().expect("temporary native test project");
    let tests = root.path().join("tests");
    fs::create_dir(&tests).expect("create native test root");
    fs::write(tests.join("z.xsh"), "test zeta { |_| }\n").expect("write z test");
    fs::write(tests.join("a.xsh"), "test alpha { |_| }\n").expect("write a test");
    fs::write(tests.join("m.xsh"), "test mu { |_| }\n").expect("write m test");
    fs::write(tests.join("bad.xsh"), "test broken { |ctx| let value: Int = \"wrong\" }\n")
        .expect("write invalid test");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--list"])
        .current_dir(root.path())
        .output()
        .expect("list native tests");

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).expect("UTF-8 test list"),
        "tests/a.xsh::alpha\ntests/bad.xsh\ntests/m.xsh::mu\ntests/z.xsh::zeta\n"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn test_exact_filter_with_no_matching_tests_fails() {
    let root = cli_tempdir();
    let tests = root.path().join("tests");
    fs::create_dir(&tests).expect("create native test root");
    fs::write(tests.join("present.xsh"), "test present { |_| }\n")
        .expect("write native test");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--exact", "tests/present.xsh::missing"])
        .current_dir(root.path())
        .output()
        .expect("run exact native test filter");

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "xsht: no native tests matched exact filter: tests/present.xsh::missing\n"
    );

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--list", "--exact", "tests/present.xsh::missing"])
        .current_dir(root.path())
        .output()
        .expect("list unmatched exact native test filter");

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "xsht: no native tests matched exact filter: tests/present.xsh::missing\n"
    );
}

#[test]
fn test_filters_select_the_union_of_their_matches() {
    let root = cli_tempdir();
    let tests = root.path().join("tests");
    fs::create_dir(&tests).unwrap();
    fs::write(tests.join("a.xsh"), "test alpha { |_| }\n").unwrap();
    fs::write(tests.join("b.xsh"), "test beta { |_| }\n").unwrap();
    fs::write(tests.join("c.xsh"), "test gamma { |_| }\ntest delta { |_| }\n").unwrap();
    let list = |args: &[&str]| Command::new(test_bin!("xsht")).args(["test", "--list"]).args(args).current_dir(root.path()).output().unwrap();

    let listed = list(&["tests/c.xsh", "alpha", "tests/c.xsh::gamma"]);
    assert_eq!(listed.status.code(), Some(0), "{}", String::from_utf8_lossy(&listed.stderr));
    assert_eq!(listed.stdout, b"tests/a.xsh::alpha\ntests/c.xsh::delta\ntests/c.xsh::gamma\n");

    let exact = list(&["--exact", "tests/c.xsh::gamma", "tests/a.xsh::alpha"]);
    assert_eq!(exact.status.code(), Some(0), "{}", String::from_utf8_lossy(&exact.stderr));
    assert_eq!(exact.stdout, b"tests/a.xsh::alpha\ntests/c.xsh::gamma\n");

    let missing = list(&["--exact", "tests/a.xsh::alpha", "tests/b.xsh::missing"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(missing.stdout.is_empty());
    assert_eq!(String::from_utf8(missing.stderr).unwrap(), "xsht: no native tests matched exact filter: tests/b.xsh::missing\n");
}

#[test]
fn test_exact_sets_validate_the_same_inventory_for_listing_and_execution() {
    let root = cli_tempdir();
    let tests = root.path().join("tests");
    fs::create_dir(&tests).unwrap();
    fs::write(tests.join("a.xsh"), "test alpha { |_| }\ntest excluded { |_| assert false }\n").unwrap();
    fs::write(tests.join("b.xsh"), "test beta { |_| }\n").unwrap();
    let selected = ["tests/b.xsh::beta", "tests/a.xsh::alpha"];
    let mut args = vec!["test", "--jobs", "1"];
    for id in selected { args.extend(["--exact-id", id]); }
    let listed = Command::new(test_bin!("xsht")).args(&args).arg("--list").current_dir(root.path()).output().unwrap();
    assert_eq!(listed.status.code(), Some(0), "{}", String::from_utf8_lossy(&listed.stderr));
    assert_eq!(listed.stdout, b"tests/a.xsh::alpha\ntests/b.xsh::beta\n");
    let executed = Command::new(test_bin!("xsht")).args(&args).current_dir(root.path()).output().unwrap();
    assert_eq!(executed.status.code(), Some(0), "{}", String::from_utf8_lossy(&executed.stderr));
    let text = String::from_utf8(executed.stdout).unwrap();
    assert!(text.contains("running 2 tests"), "{text}");
    assert!(text.contains("tests/a.xsh::alpha") && text.contains("tests/b.xsh::beta"), "{text}");
    assert!(!text.contains("excluded"), "{text}");
    for list in [false, true] {
        for (second, diagnostic) in [("tests/a.xsh::alpha", "duplicate exact test ID"), ("tests/b.xsh::missing", "missing exact test ID")] {
            let mut command = Command::new(test_bin!("xsht"));
            command.args(["test", "--exact-id", "tests/a.xsh::alpha", "--exact-id", second]);
            if list { command.arg("--list"); }
            let output = command.current_dir(root.path()).output().unwrap();
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty(), "{}", String::from_utf8_lossy(&output.stdout));
            assert!(String::from_utf8_lossy(&output.stderr).contains(diagnostic), "{}", String::from_utf8_lossy(&output.stderr));
        }
    }
    for conflict in ["alpha", "--exact"] {
        let output = Command::new(test_bin!("xsht")).args(["test", "--exact-id", "tests/a.xsh::alpha", conflict]).current_dir(root.path()).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot combine"));
    }
}

#[test]
fn test_json_listing_preserves_newline_in_test_id_for_file_selection() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    fs::write(root.path().join("tests/with\nnewline.xsh"), "test chosen { |_| }\ntest excluded { |_| assert false }\n").unwrap();
    let listed = Command::new(test_bin!("xsht")).args(["test", "--list-json", "chosen"]).current_dir(root.path()).output().unwrap();
    assert_eq!(listed.status.code(), Some(0), "{}", String::from_utf8_lossy(&listed.stderr));
    let json = deser_json::from_str::<xsh::host::json::Value>(std::str::from_utf8(&listed.stdout).unwrap()).unwrap();
    let ids = json.as_seq().unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0].as_str(), Some("tests/with\nnewline.xsh::chosen"));
    let path = root.path().join("ids.json");
    fs::write(&path, &listed.stdout).unwrap();
    let selected = Command::new(test_bin!("xsht")).args(["test", "--list-json", "--exact-ids-file"]).arg(&path).current_dir(root.path()).output().unwrap();
    assert_eq!(selected.status.code(), Some(0), "{}", String::from_utf8_lossy(&selected.stderr));
    assert_eq!(selected.stdout, listed.stdout);
    let executed = Command::new(test_bin!("xsht")).args(["test", "--exact-ids-file"]).arg(&path).current_dir(root.path()).output().unwrap();
    assert_eq!(executed.status.code(), Some(0), "{}", String::from_utf8_lossy(&executed.stderr));
    for extra in [vec!["--list"], vec!["--events-jsonl", "events.jsonl"]] {
        let output = Command::new(test_bin!("xsht")).args(["test", "--list-json"]).args(extra).current_dir(root.path()).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot combine"));
    }
}

#[test]
fn test_exact_ids_file_matches_repeated_ids_and_reports_events() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    fs::write(root.path().join("tests/cases.xsh"), "test alpha { |_| }\ntest beta { |_| }\ntest excluded { |_| assert false }\n").unwrap();
    let ids = root.path().join("ids.json");
    fs::write(&ids, "[\"tests/cases.xsh::beta\",\"tests/cases.xsh::alpha\"]").unwrap();
    let repeated = Command::new(test_bin!("xsht")).args(["test", "--list", "--exact-id", "tests/cases.xsh::beta", "--exact-id", "tests/cases.xsh::alpha"]).current_dir(root.path()).output().unwrap();
    let file = Command::new(test_bin!("xsht")).args(["test", "--list", "--exact-ids-file"]).arg(&ids).current_dir(root.path()).output().unwrap();
    assert_eq!(file.status.code(), Some(0), "{}", String::from_utf8_lossy(&file.stderr));
    assert_eq!(file.stdout, repeated.stdout);
    assert_eq!(file.stdout, b"tests/cases.xsh::alpha\ntests/cases.xsh::beta\n");
    let events = root.path().join("events.jsonl");
    let output = Command::new(test_bin!("xsht")).args(["test", "--exact-ids-file"]).arg(&ids).arg("--events-jsonl").arg(&events).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    let (outcomes, _) = reconciled_native_events(&events, 0);
    assert_eq!(outcomes.len(), 2);
    assert_eq!(outcomes["tests/cases.xsh::alpha"], "passed");
    assert_eq!(outcomes["tests/cases.xsh::beta"], "passed");
}

#[test]
fn test_exact_ids_file_rejects_invalid_input_and_conflicts() {
    let root = cli_tempdir();
    let ids = root.path().join("ids.json");
    for (input, diagnostic) in [
        ("[", "invalid exact IDs JSON"),
        ("{}", "nonempty JSON array of strings"),
        ("[]", "nonempty JSON array of strings"),
        ("[1]", "nonempty JSON array of strings"),
        ("[\"\"]", "exact test ID must not be empty"),
        ("[\"a\",\"a\"]", "duplicate exact test ID"),
        ("[\"tests/missing.xsh::case\"]", "missing exact test ID"),
    ] {
        fs::write(&ids, input).unwrap();
        let output = Command::new(test_bin!("xsht")).args(["test", "--exact-ids-file"]).arg(&ids).current_dir(root.path()).output().unwrap();
        assert_eq!(output.status.code(), Some(2), "{input}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(diagnostic), "{input}: {}", String::from_utf8_lossy(&output.stderr));
    }
    fs::write(&ids, "[\"a\"]").unwrap();
    for extra in [vec!["filter"], vec!["--exact"], vec!["--exact-id", "a"]] {
        let output = Command::new(test_bin!("xsht")).args(["test", "--exact-ids-file"]).arg(&ids).args(extra).current_dir(root.path()).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot combine"));
    }
    fs::remove_file(&ids).unwrap();
    let output = Command::new(test_bin!("xsht")).args(["test", "--exact-ids-file"]).arg(&ids).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot read exact IDs file"));
}

#[test]
fn test_exact_ids_file_rejects_nonregular_and_oversized_files() {
    let root = cli_tempdir();
    let fifo = root.path().join("ids.fifo");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    for path in [&fifo, root.path()] {
        let mut child = Command::new(test_bin!("xsht")).args(["test", "--exact-ids-file"]).arg(path).current_dir(root.path()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if child.try_wait().unwrap().is_some() { break; }
            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("nonregular exact IDs input blocked");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("must be a regular file"));
    }
    let oversized = root.path().join("oversized.json");
    fs::File::create(&oversized).unwrap().set_len(16 * 1024 * 1024 + 1).unwrap();
    let output = Command::new(test_bin!("xsht")).args(["test", "--exact-ids-file"]).arg(&oversized).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("exceeds 16 MiB"));
}

#[test]
fn test_exact_ids_file_accepts_selection_larger_than_argument_limit() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    let mut source = String::new();
    let mut ids = Vec::new();
    for index in 0..4000 {
        let name = format!("selected_case_number_{index:04}");
        source.push_str(&format!("test {name} {{ |_| }}\n"));
        ids.push(format!("\"tests/cases.xsh::{name}\""));
    }
    fs::write(root.path().join("tests/cases.xsh"), source).unwrap();
    let json = format!("[{}]", ids.join(","));
    assert!(json.len() > 131_072);
    let path = root.path().join("ids.json");
    fs::write(&path, json).unwrap();
    let output = Command::new(test_bin!("xsht")).args(["test", "--list", "--exact-ids-file"]).arg(&path).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout.iter().filter(|byte| **byte == b'\n').count(), ids.len());
}

fn native_event_field<'a>(event: &'a xsh::host::json::Value, name: &str) -> &'a xsh::host::json::Value {
    event.get(name).unwrap_or_else(|| panic!("event is missing {name}"))
}

fn native_event_text(value: &xsh::host::json::Value) -> &str {
    value.as_str().expect("event field is not a string")
}

fn native_event_number(value: &xsh::host::json::Value) -> u64 {
    value.as_u64().expect("event field is not an unsigned integer")
}

fn reconciled_native_events(path: &Path, status: u64) -> (std::collections::BTreeMap<String, String>, xsh::host::json::Value) {
    let text = fs::read_to_string(path).unwrap();
    assert!(text.ends_with('\n'), "the event stream must end at a complete record");
    let events = text.lines().map(|line| deser_json::from_str::<xsh::host::json::Value>(line).unwrap()).collect::<Vec<_>>();
    let first = events.first().unwrap();
    assert_eq!(native_event_text(native_event_field(first, "event")), "run_started");
    let run_id = native_event_text(native_event_field(first, "run_id"));
    let workers = native_event_number(native_event_field(first, "workers"));
    assert!(workers > 0);
    let Some(selected) = (native_event_field(first, "selected")).as_seq() else { panic!("run selection is not frozen") };
    let selected = selected.iter().map(|id| native_event_text(id).to_owned()).collect::<std::collections::BTreeSet<_>>();
    let mut active = std::collections::BTreeSet::new();
    let mut outcomes = std::collections::BTreeMap::new();
    let mut final_event = None;
    for (index, event) in events.iter().enumerate() {
        assert_eq!(native_event_number(native_event_field(event, "schema")), 1);
        assert_eq!(native_event_text(native_event_field(event, "run_id")), run_id);
        match native_event_text(native_event_field(event, "event")) {
            "run_started" => assert_eq!(index, 0),
            "case_started" => {
                let id = native_event_text(native_event_field(event, "case_id"));
                assert!(native_event_number(native_event_field(event, "worker")) < workers);
                native_event_number(native_event_field(event, "start_offset_ns"));
                assert!(selected.contains(id) && !outcomes.contains_key(id));
                assert!(active.insert(id.to_owned()));
            }
            "case_finished" => {
                let id = native_event_text(native_event_field(event, "case_id"));
                let outcome = native_event_text(native_event_field(event, "outcome"));
                assert!(matches!(outcome, "passed" | "failed" | "skipped" | "timed_out" | "cancelled" | "not_executed"));
                assert!(selected.contains(id));
                if outcome == "not_executed" { assert!(!active.contains(id)); }
                else { assert!(active.remove(id), "{id} finished without starting"); }
                assert!(outcomes.insert(id.to_owned(), outcome.to_owned()).is_none());
                native_event_number(native_event_field(event, "duration_ns"));
                native_event_field(event, "reason");
            }
            "run_finished" => { assert_eq!(index + 1, events.len()); assert!(final_event.replace(event.clone()).is_none()); }
            other => panic!("unknown event {other}"),
        }
    }
    let summary = final_event.expect("a truncated stream cannot establish a result");
    assert!(active.is_empty());
    assert_eq!(selected, outcomes.keys().cloned().collect());
    assert_eq!(native_event_number(native_event_field(&summary, "status")), status);
    assert_eq!(native_event_number(native_event_field(&summary, "selected")), selected.len() as u64);
    assert_eq!(native_event_number(native_event_field(&summary, "completed")), selected.len() as u64);
    let counts = native_event_field(&summary, "counts");
    for kind in ["passed", "failed", "skipped", "timed_out", "cancelled", "not_executed"] {
        assert_eq!(native_event_number(native_event_field(counts, kind)), outcomes.values().filter(|outcome| outcome.as_str() == kind).count() as u64);
    }
    native_event_number(native_event_field(&summary, "duration_ns"));
    (outcomes, summary)
}

#[test]
fn test_exact_set_events_reconcile_pass_skip_failure_timeout_and_unstarted_cases() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    fs::write(root.path().join("tests/cases.xsh"), "test pass { |_| }\ntest skip { |_| test.skip(\"capability unavailable\") }\ntest fail { |_| assert false }\ntest timeout { |_| var n = 0; while true { n += 1 } }\ntest unstarted { |_| assert false }\n").unwrap();
    for (name, selected, extra, status, expected) in [
        ("pass", vec!["pass"], vec![], 0, vec!["passed"]),
        ("skip", vec!["pass", "skip"], vec![], 2, vec!["passed", "skipped"]),
        ("fail-fast", vec!["fail", "unstarted"], vec!["--fail-fast"], 1, vec!["failed", "not_executed"]),
        ("timeout", vec!["pass", "timeout"], vec!["--timeout", "100ms"], 1, vec!["passed", "timed_out"]),
    ] {
        let events = root.path().join(format!("{name}.jsonl"));
        let mut command = Command::new(test_bin!("xsht"));
        command.args(["test", "--jobs", "2", "--events-jsonl"]).arg(&events).args(extra);
        for selected in &selected { command.arg("--exact-id").arg(format!("tests/cases.xsh::{selected}")); }
        let output = command.current_dir(root.path()).output().unwrap();
        assert_eq!(output.status.code(), Some(status), "{name}: {}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        let (outcomes, _) = reconciled_native_events(&events, status as u64);
        for (id, expected) in selected.iter().zip(expected) { assert_eq!(outcomes[&format!("tests/cases.xsh::{id}")], expected); }
    }
    let legacy = Command::new(test_bin!("xsht")).args(["test", "--exact", "tests/cases.xsh::skip"]).current_dir(root.path()).output().unwrap();
    assert_eq!(legacy.status.code(), Some(0));
    let existing = root.path().join("existing.jsonl");
    fs::write(&existing, "retained result").unwrap();
    let output = Command::new(test_bin!("xsht")).args(["test", "--exact-id", "tests/cases.xsh::pass", "--events-jsonl"]).arg(&existing).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read_to_string(&existing).unwrap(), "retained result");
    let output = Command::new(test_bin!("xsht")).args(["test", "--list", "--events-jsonl"]).arg(root.path().join("list.jsonl")).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!root.path().join("list.jsonl").exists());
}

#[test]
fn test_exact_sets_preserve_selected_module_diagnostics() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    fs::write(root.path().join("tests/good.xsh"), "test good { |_| }\n").unwrap();
    fs::write(root.path().join("tests/malformed.xsh"), "pure").unwrap();
    fs::write(root.path().join("tests/bad.xsh"), r#"test bad { |_| let value: Int = "wrong"; assert value == 1 }"#).unwrap();
    for list in [false, true] {
        let run = |id: &str| {
            let mut command = Command::new(test_bin!("xsht"));
            command.args(["test", "--exact-id", id]).current_dir(root.path());
            if list { command.arg("--list"); }
            command.output().unwrap()
        };
        let bad = run("tests/bad.xsh::bad");
        assert_eq!(bad.status.code(), Some(2));
        let diagnostic = String::from_utf8_lossy(&bad.stderr);
        assert!(diagnostic.contains("wrong"), "{diagnostic}");
        assert!(!diagnostic.contains("missing exact test ID"), "{diagnostic}");
        let malformed = run("tests/malformed.xsh::requested");
        assert_eq!(malformed.status.code(), Some(2));
        let parse_error = String::from_utf8_lossy(&malformed.stderr);
        assert!(parse_error.contains("pure"), "{parse_error}");
        assert!(!parse_error.contains("missing exact test ID"), "{parse_error}");
        let good = run("tests/good.xsh::good");
        assert!(good.status.success(), "{}", String::from_utf8_lossy(&good.stderr));
        let missing = run("tests/good.xsh::missing");
        assert_eq!(missing.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&missing.stderr).contains("missing exact test ID"));
    }
}

#[test]
fn test_coverage_output_failure_preserves_case_results_and_run_failure() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    fs::write(root.path().join("tests/pass.xsh"), "test pass { |_| }\n").unwrap();
    let destination = root.path().join("coverage-directory");
    fs::create_dir(&destination).unwrap();
    for structured in [false, true] {
        let events = root.path().join("coverage-events.jsonl");
        let mut command = Command::new(coverage_xsht_binary());
        command.args(["test", "--exact-id", "tests/pass.xsh::pass", "--cov-json"]).arg(&destination).current_dir(root.path());
        if structured { command.arg("--events-jsonl").arg(&events); }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stdout).contains("coverage-json ... FAILED"));
        if structured {
            let (outcomes, summary) = reconciled_native_events(&events, 1);
            assert_eq!(outcomes.len(), 1);
            assert_eq!(outcomes["tests/pass.xsh::pass"], "passed");
            assert_eq!(native_event_text(native_event_field(native_event_field(&summary, "reason"), "kind")), "coverage_failure");
            assert_eq!(native_event_number(native_event_field(native_event_field(&summary, "counts"), "failed")), 0);
        }
    }
}

#[test]
fn test_event_summary_does_not_pass_when_native_directory_cleanup_fails() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    let temp = root.path().join("runner-temp");
    fs::create_dir(&temp).unwrap();
    fs::write(root.path().join("tests/cleanup.xsh"), r#"test interferes { |ctx| run sh -c "rmdir \"$1\"; : > \"$1\"" -- ${ctx.temp_root.display()} }
test unstarted { |_| }
"#).unwrap();
    let events = root.path().join("cleanup.jsonl");
    let output = Command::new(test_bin!("xsht")).args(["test", "--jobs", "1", "--events-jsonl"]).arg(&events).args(["--exact-id", "tests/cleanup.xsh::interferes", "--exact-id", "tests/cleanup.xsh::unstarted"]).env("TMPDIR", &temp).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let (outcomes, summary) = reconciled_native_events(&events, 2);
    assert_eq!(outcomes["tests/cleanup.xsh::unstarted"], "not_executed");
    assert_eq!(native_event_text(native_event_field(native_event_field(&summary, "reason"), "kind")), "cleanup_failure");

    fs::write(root.path().join("tests/cleanup.xsh"), r#"test interferes { |ctx| run sh -c "rmdir \"$1\"; : > \"$1\"" -- ${ctx.temp_root.display()}; assert false }
"#).unwrap();
    let failed_events = root.path().join("failed-cleanup.jsonl");
    let output = Command::new(test_bin!("xsht")).args(["test", "--jobs", "1", "--events-jsonl"]).arg(&failed_events)
        .args(["--exact-id", "tests/cleanup.xsh::interferes"]).env("TMPDIR", &temp).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let (outcomes, summary) = reconciled_native_events(&failed_events, 1);
    assert_eq!(outcomes["tests/cleanup.xsh::interferes"], "failed");
    assert_eq!(native_event_text(native_event_field(native_event_field(&summary, "reason"), "kind")), "cleanup_failure");

    fs::write(root.path().join("tests/cleanup.xsh"), r#"test interferes { |ctx| run sh -c "rmdir \"$1\"; : > \"$1\"" -- ${ctx.temp_root.display()} }
"#).unwrap();
    let coverage = root.path().join("coverage-directory");
    fs::create_dir(&coverage).unwrap();
    let coverage_events = root.path().join("coverage-cleanup.jsonl");
    let output = Command::new(test_bin!("xsht")).args(["test", "--jobs", "1", "--events-jsonl"]).arg(&coverage_events)
        .args(["--exact-id", "tests/cleanup.xsh::interferes", "--cov-json"]).arg(&coverage)
        .env("TMPDIR", &temp).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let (outcomes, summary) = reconciled_native_events(&coverage_events, 1);
    assert_eq!(outcomes["tests/cleanup.xsh::interferes"], "passed");
    let reason = native_event_field(&summary, "reason");
    assert_eq!(native_event_text(native_event_field(reason, "kind")), "coverage_failure");
    assert!(native_event_text(native_event_field(reason, "detail")).contains("cleanup"));
}

#[cfg(target_os = "linux")]
#[test]
fn test_event_write_failure_preserves_failed_case_status() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    let script = format!("test fails {{ assert false, {:?} }}\n", "x".repeat(4096));
    fs::write(root.path().join("tests/failed.xsh"), script).unwrap();
    let events = root.path().join("limited-events.jsonl");
    let output = Command::new("/bin/sh")
        .args(["-c", "ulimit -f 1; trap '' XFSZ; exec \"$@\"", "limited"])
        .arg(test_bin!("xsht"))
        .args(["test", "--exact-id", "tests/failed.xsh::fails", "--events-jsonl"])
        .arg(&events).current_dir(root.path()).output().unwrap();
    assert_eq!(output.status.code(), Some(1), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("FAILED"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot write test events"));
    assert!(!fs::read_to_string(events).unwrap().contains("run_finished"));
}

#[test]
fn test_exact_requires_filter_for_execution_and_listing() {
    let empty_root = cli_tempdir();
    fs::create_dir(empty_root.path().join("tests")).expect("create empty native test root");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--exact"])
        .current_dir(empty_root.path())
        .output()
        .expect("run exact native tests without a filter");

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "xsht: `--exact` requires FILTER\n"
    );

    let populated_root = cli_tempdir();
    let tests = populated_root.path().join("tests");
    fs::create_dir(&tests).expect("create native test root");
    fs::write(tests.join("present.xsh"), "test present { |_| }\n")
        .expect("write native test");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--list", "--exact"])
        .current_dir(populated_root.path())
        .output()
        .expect("list exact native tests without a filter");

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "xsht: `--exact` requires FILTER\n"
    );
}

#[test]
fn test_roots_share_imported_modules_during_parallel_discovery() {
    let root = TempDir::new().expect("temporary native test project");
    let tests = root.path().join("tests");
    fs::create_dir(&tests).expect("create native test root");
    fs::write(
        tests.join("shared.xsh"),
        "##! Shared native test value.\n## Return its fixed value.\nexport pure answer() -> Int { 42 }\n",
    )
    .expect("write shared module");
    fs::write(
        tests.join("a.xsh"),
        "use shared\ntest first_root { |_| assert shared.answer() == 42 }\n",
    )
    .expect("write first test root");
    fs::write(
        tests.join("b.xsh"),
        "use shared\ntest second_root { |_| assert shared.answer() == 42 }\n",
    )
    .expect("write second test root");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--jobs", "4"])
        .current_dir(root.path())
        .output()
        .expect("run test roots that share an imported module");

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(output.stderr.is_empty());
    assert!(String::from_utf8_lossy(&output.stdout).contains("2 passed; 0 failed; 0 skipped"));
}

// The trace accounts for the bundled declaration-only policy as well as
// caller project modules. Two rules and any number of roots share its check.
fn assert_lint_policy_checked_once(trace: &str) {
    let private = trace.lines().filter_map(|line| {
        let fields = line.split('\t').collect::<Vec<_>>();
        (fields.len() == 13 && fields[5] == "private").then(|| {
            if fields[6] != "cache" {
                assert_eq!((fields[7], fields[11], fields[12]), ("\"<entry>\"", "Entry", "Str"), "{line}");
            }
            (fields[4], fields[6])
        })
    }).collect::<Vec<_>>();
    assert_eq!(private.iter().map(|&(_, event)| event).collect::<Vec<_>>(),
        ["cache", "requested", "prepared", "checked"], "{trace}");
    assert!(private.iter().all(|&(owner, _)| owner == private[0].0), "{trace}");
}

#[test]
fn lint_trace_validator_accepts_two_roots_reusing_one_shared_module() {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let temporary_directory = repository.join(".work/tmp");
    fs::create_dir_all(&temporary_directory).expect("create ignored W9 trace test directory");
    let root = TempDir::new_in(&temporary_directory).expect("temporary lint project");
    fs::write(
        root.path().join("shared.xsh"),
        "##! A shared module.\n\n## The shared answer.\nexport pure answer() -> Int { 42 }\n",
    )
    .expect("write shared module");
    for name in ["a.xsh", "b.xsh"] {
        fs::write(
            root.path().join(name),
            "use shared\nprint shared.answer()\n",
        )
        .expect("write lint root");
    }

    let trace = root.path().join("cache.tsv");
    let lint = Command::new(test_bin!("xsht"))
        .args(["lint", "a.xsh", "b.xsh"])
        .current_dir(root.path())
        .env("XSH_W9_CACHE_TRACE", &trace)
        .env_remove("XSH_MODULE_PATH")
        .output()
        .expect("lint two roots with one shared module");
    assert_eq!(
        lint.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&lint.stderr)
    );
    assert_eq!(
        crate::stderr_before_timing_line("lint", &lint.stderr),
        ""
    );

    let trace_text = fs::read_to_string(&trace).expect("read real cache trace");
    let validator = repository.join("crates/xsht/tests/fixtures/w9-cache-trace-validate.awk");
    let validation = Command::new("awk")
        .args(["-F", "\t", "-f"])
        .arg(validator)
        .arg(&trace)
        .output()
        .expect("run cache trace validator");
    assert_eq!(
        validation.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&validation.stderr)
    );
    let summary = String::from_utf8(validation.stdout).expect("UTF-8 trace summary");
    let (private, source): (Vec<_>, Vec<_>) = summary.lines()
        .partition(|line| line.starts_with("private caches="));
    assert_eq!(source, [
        "shared caches=1 requests=4 records=3 cache_reuses=1 checks=3 check_hits=1",
        "shared module keys across multiple owners=0",
        "private repeated module keys across owners=0",
    ]);
    assert_eq!(private, ["private caches=1 requests=1 records=1 cache_reuses=0 checks=1 check_hits=0"]);
    assert_lint_policy_checked_once(&trace_text);

    let shared_module_events = trace_text
        .lines()
        .filter_map(|line| {
            let fields = line.split('\t').collect::<Vec<_>>();
            (fields.len() == 13
                && fields[7].ends_with("/shared.xsh\"")
                && fields[11] == "User"
                && fields[12] == "Str")
                .then_some(fields[6])
        })
        .collect::<Vec<_>>();
    for (event, expected) in [
        ("requested", 2),
        ("prepared", 1),
        ("reuse", 1),
        ("checked", 1),
        ("check_hit", 1),
    ] {
        assert_eq!(
            shared_module_events
                .iter()
                .filter(|actual| **actual == event)
                .count(),
            expected,
            "{event}: {trace_text}"
        );
    }
}

#[test]
fn test_roots_resolve_shared_modules_in_their_nearest_config_context() {
    let root = TempDir::new().expect("temporary native test project");
    let left_tests = root.path().join("tests/left");
    let right_tests = root.path().join("tests/right");
    let common_modules = root.path().join("common");
    let left_modules = root.path().join("left_modules");
    let right_modules = root.path().join("right_modules");
    for directory in [
        &left_tests,
        &right_tests,
        &common_modules,
        &left_modules,
        &right_modules,
    ] {
        fs::create_dir_all(directory).expect("create native test fixture directory");
    }
    fs::write(
        root.path().join("xsht-config.ini"),
        "test_roots = tests\n",
    )
    .expect("write root test configuration");
    fs::write(
        left_tests.join("xsht-config.ini"),
        "module_path = ../../left_modules\n",
    )
    .expect("write left module configuration");
    fs::write(
        right_tests.join("xsht-config.ini"),
        "module_path = ../../right_modules\n",
    )
    .expect("write right module configuration");
    fs::write(
        common_modules.join("shared.xsh"),
        "##! Shared native test module.\n##! Resolve its dependency from the importing test's project.\nuse nested\n## Return the value from the context-specific dependency.\nexport pure answer() -> Int { nested.value() }\n",
    )
    .expect("write shared module");
    fs::write(
        left_modules.join("nested.xsh"),
        "##! Left native test dependency.\n## Return the left context's value.\nexport pure value() -> Int { 11 }\n",
    )
    .expect("write left nested dependency");
    fs::write(
        right_modules.join("nested.xsh"),
        "##! Right native test dependency.\n## Return the right context's value.\nexport pure value() -> Int { 22 }\n",
    )
    .expect("write right nested dependency");
    fs::write(
        left_tests.join("first.xsh"),
        "use shared\ntest left_context { |_| assert shared.answer() == 11 }\n",
    )
    .expect("write left test root");
    fs::write(
        right_tests.join("second.xsh"),
        "use shared\ntest right_context { |_| assert shared.answer() == 22 }\n",
    )
    .expect("write right test root");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--jobs", "4"])
        .current_dir(root.path())
        .env("XSH_MODULE_PATH", &common_modules)
        .output()
        .expect("run test roots with different module search contexts");

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(output.stderr.is_empty());
    assert!(String::from_utf8_lossy(&output.stdout).contains("2 passed; 0 failed; 0 skipped"));
}

#[test]
fn test_roots_lower_contextual_nominal_imports_in_the_selected_scope() {
    let root = TempDir::new().expect("temporary native test project");
    let left_tests = root.path().join("tests/left");
    let right_tests = root.path().join("tests/right");
    let common_modules = root.path().join("common");
    let left_modules = root.path().join("left_modules");
    let right_modules = root.path().join("right_modules");
    for directory in [
        &left_tests,
        &right_tests,
        &common_modules,
        &left_modules,
        &right_modules,
    ] {
        fs::create_dir_all(directory).expect("create native test fixture directory");
    }
    fs::write(
        root.path().join("xsht-config.ini"),
        "test_roots = tests\n",
    )
    .expect("write root test configuration");
    fs::write(
        left_tests.join("xsht-config.ini"),
        "module_path = ../../left_modules\n",
    )
    .expect("write left module configuration");
    fs::write(
        right_tests.join("xsht-config.ini"),
        "module_path = ../../right_modules\n",
    )
    .expect("write right module configuration");
    fs::write(
        common_modules.join("shared.xsh"),
        "##! Shared test helpers over a context-specific nominal module.\nuse nested as n\n## Build this context's tagged value.\nexport pure state() -> n.State { n.Right }\n## Match this context's tag.\nexport pure is_right(state: n.State) -> Bool { match state { n.Right => true; else => false } }\n## Build this context's error family variant.\nexport pure failure() -> Result[Unit, n.ContextError] { Err(n.ContextError.Right(n.value())) }\n## Build its error value directly for a checked identity match.\nexport pure failure_value() -> n.ContextError { n.ContextError.Right(n.value()) }\n## Match this context's error family variant and payload.\nexport pure is_right_failure(failure: Result[Unit, n.ContextError]) -> Bool { match failure { Err(n.ContextError.Right { value }) => value == n.value(); else => false } }\n",
    )
    .expect("write shared module");
    fs::write(
        left_modules.join("nested.xsh"),
        "##! Left context nominal types.\n## The state tags resolved in the left context.\nexport enum State { Left, Right }\n## The error family resolved in the left context.\nexport error ContextError = Left | Right(value: Int)\n## Supply the left error variant's declared payload.\nexport pure value() -> Int { 11 }\n",
    )
    .expect("write left nested dependency");
    fs::write(
        right_modules.join("nested.xsh"),
        "##! Right context nominal types.\n## The state tags resolved in the right context.\nexport enum State { Left, Right }\n## The error family resolved in the right context.\nexport error ContextError = Left | Right(value: Str)\n## Supply the right error variant's declared payload.\nexport pure value() -> Str { \"twenty-two\" }\n",
    )
    .expect("write right nested dependency");
    fs::write(
        common_modules.join("other.xsh"),
        "##! A separate error declaration with the same visible family name.\n## Keep its same-shaped variant distinct from nested.ContextError.\nexport error ContextError = Left | Right(value: Int)\n",
    )
    .expect("write distinct error family");
    fs::write(
        common_modules.join("other_right.xsh"),
        "##! A separate right-shaped error declaration with the same visible family name.\n## Keep its same-shaped variant distinct from nested.ContextError.\nexport error ContextError = Left | Right(value: Str)\n",
    )
    .expect("write distinct right error family");
    fs::write(
        left_tests.join("first.xsh"),
        "use shared\nuse nested as n\nuse other as o\nlet root_failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value()))\ntest left_root_context { |_| let state: n.State = n.Right; assert state == n.Right; let failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value())); assert shared.is_right_failure(failure); assert match failure { Err(n.ContextError.Right { value }) => value == 11; else => false }; assert shared.is_right_failure(root_failure); let direct_error: n.ContextError = n.ContextError.Right(n.value()); let direct: Any = direct_error; assert match direct { o.ContextError.Right { .. } => false; else => true } }\ntest left_transitive_context { |_| assert shared.is_right(shared.state()); assert shared.is_right_failure(shared.failure()); let transitive: Any = shared.failure_value(); assert match transitive { n.ContextError.Right { value } => value == 11; else => false }; assert match transitive { o.ContextError.Right { .. } => false; else => true } }\n",
    )
    .expect("write left test root");
    fs::write(
        right_tests.join("second.xsh"),
        "use shared\nuse nested as n\nuse other_right as o\nlet root_failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value()))\ntest right_root_context { |_| let state: n.State = n.Right; assert state == n.Right; let failure: Result[Unit, n.ContextError] = Err(n.ContextError.Right(n.value())); assert shared.is_right_failure(failure); assert match failure { Err(n.ContextError.Right { value }) => value == \"twenty-two\"; else => false }; assert shared.is_right_failure(root_failure); let direct_error: n.ContextError = n.ContextError.Right(n.value()); let direct: Any = direct_error; assert match direct { o.ContextError.Right { .. } => false; else => true } }\ntest right_transitive_context { |_| assert shared.is_right(shared.state()); assert shared.is_right_failure(shared.failure()); let transitive: Any = shared.failure_value(); assert match transitive { n.ContextError.Right { value } => value == \"twenty-two\"; else => false }; assert match transitive { o.ContextError.Right { .. } => false; else => true } }\n",
    )
    .expect("write right test root");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--jobs", "4"])
        .current_dir(root.path())
        .env("XSH_MODULE_PATH", &common_modules)
        .output()
        .expect("run nominal imports in distinct module contexts");

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(output.stderr.is_empty());
    assert!(String::from_utf8_lossy(&output.stdout).contains("4 passed; 0 failed; 0 skipped"));
}

#[test]
fn test_help_describes_native_test_concurrency_bounds() {
    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--help"])
        .output()
        .expect("show native test help");

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    assert!(String::from_utf8(output.stdout)
        .expect("UTF-8 test help")
        .contains("default: one per CPU core capped at 32; per file half of N, 8 to 16"));
}

#[test]
fn test_runner_admits_another_file_while_one_file_is_at_its_active_limit() {
    let root = TempDir::new().expect("temporary native test project");
    let tests = root.path().join("tests");
    let markers = root.path().join("markers");
    fs::create_dir(&tests).expect("create native test root");
    fs::create_dir(&markers).expect("create marker root");

    let mut hot_tests = String::new();
    for index in 1..=12 {
        hot_tests.push_str(&format!(
            "test hot_{index:02} [fs, time, error] {{\n  p\"markers/hot-{index:02}\".write(\"\")?\n  wait until p\"markers/release\".exists()? within 5s every 10ms\n}}\n"
        ));
    }
    fs::write(tests.join("hot.xsh"), hot_tests).expect("write hot test file");
    fs::write(
        tests.join("cold.xsh"),
        "test cold_file_progresses_while_hot_file_runs [fs, time, error] {\n  wait until p\"markers/hot-08\".exists()? within 5s every 10ms\n  let ninth = try {\n    wait until p\"markers/hot-09\".exists()? within 2s every 10ms\n  }\n  p\"markers/release\".write(\"\")?\n  assert ninth is Err(_), \"the hot file must not exceed its active limit\"\n}\n",
    )
    .expect("write cold test file");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--jobs", "16", "--timeout", "10s"])
        .current_dir(root.path())
        .output()
        .expect("run native tests with the file-level active limit");

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(output.stderr.is_empty());
    assert!(String::from_utf8_lossy(&output.stdout)
        .contains("13 passed; 0 failed; 0 skipped"));
    assert!(markers.join("hot-12").exists());
}

// Linux refuses to exec a file another process holds open for writing. A
// sibling test thread that forks while fs::copy has the copy open passes that
// descriptor to its child until the child's own exec, so exec of a freshly
// copied binary fails with ETXTBSY for that window.
fn run_copied_binary(command: &mut Command) -> std::process::Output {
    for _ in 0..50 {
        match command.output() {
            Err(error) if error.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => return result.expect("run copied binary"),
        }
    }
    command.output().expect("run copied binary")
}

#[test]
fn copied_xsht_formats_and_lints_script_backed_calls_in_static_and_loaded_modules() {
    let root = TempDir::new().expect("create isolated source root");
    let xsht = root.path().join("xsht");
    fs::copy(test_bin!("xsht"), &xsht).expect("copy xsht");
    fs::write(
        root.path().join("helper.xsh"),
        "##! Static helper.\n## Return a terminal sequence.\nexport pure color() -> Str { tui.red() }\n",
    )
    .expect("write static module");
    fs::write(
        root.path().join("dynamic.xsh"),
        "##! Dynamic helper.\n## Return a terminal sequence.\nexport pure color() -> Str { tui.bold() }\n",
    )
    .expect("write loaded module");
    fs::write(
        root.path().join("main.xsh"),
        "use helper\ntype Loaded = module { export pure color() -> Str }\nproc main() [fs, io, error] {\n  let loaded = module.load(p\"dynamic.xsh\")?.require(Loaded)?\n  let both = helper.color() + loaded.color()\n  print $both\n}\n",
    )
    .expect("write entry script");

    for args in [
        vec!["check", "."],
        vec!["fmt", "."],
        vec!["fmt", "--check", "."],
        vec!["lint", "."],
    ] {
        let output = run_copied_binary(
            Command::new(&xsht)
                .args(&args)
                .current_dir(root.path())
                .env_remove("XSH_MODULE_PATH"),
        );
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(output.stdout.is_empty(), "{}", args.join(" "));
        // `check` and `lint` close stderr with their timing line; `fmt` prints nothing.
        let stderr = match args[0] {
            "fmt" => std::str::from_utf8(&output.stderr).expect("UTF-8 stderr"),
            command => crate::stderr_before_timing_line(command, &output.stderr),
        };
        assert!(stderr.is_empty(), "{}: {stderr}", args.join(" "));
    }
}

fn processes_with_marker(marker: &str) -> Vec<String> {
    let listing = Command::new("ps")
        .args(["-A", "-o", "pid=,args="])
        .output()
        .expect("list processes");
    String::from_utf8_lossy(&listing.stdout)
        .lines()
        .filter(|line| line.contains(marker))
        .map(str::to_owned)
        .collect()
}

#[test]
fn test_runner_cancellation_stops_run_script_descendants() {
    for signal in [libc::SIGTERM, libc::SIGINT] {
        let root = TempDir::new().expect("temporary descendant fixture");
        let marker = format!("xsht-descendant-{}-{signal}", std::process::id());
        fs::create_dir(root.path().join("tests")).expect("create test root");
        fs::write(
            root.path().join("tests/spawn.xsh"),
            format!(
                "\
test spawns_descendants {{ |ctx|
  let output = test.run_script(ctx, \"\"\"
run sh -c \"sleep 300; : {marker}-grandchild\"
\"\"\", [\"{marker}-child\"])?
  assert output.success
}}
"
            ),
        )
        .expect("write descendant fixture");
        let events = root.path().join("cancelled.jsonl");
        let mut runner = Command::new(test_bin!("xsht"))
            .args(["test", "--jobs", "1", "--events-jsonl"])
            .arg(&events)
            .current_dir(root.path())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start xsht test");
        let started = std::time::Instant::now();
        loop {
            let found = processes_with_marker(&marker);
            if found.iter().any(|line| line.contains("-child"))
                && found.iter().any(|line| line.contains("-grandchild"))
            {
                break;
            }
            if started.elapsed() > std::time::Duration::from_secs(120)
                || runner.try_wait().expect("poll runner").is_some()
            {
                let _ = runner.kill();
                panic!("descendants never started: {found:?}");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(unsafe { libc::kill(runner.id() as libc::pid_t, signal) }, 0);
        let status = runner.wait().expect("wait for runner");
        assert_eq!(
            std::os::unix::process::ExitStatusExt::signal(&status),
            None,
            "{status:?}"
        );
        assert_eq!(status.code(), Some(130));
        let (outcomes, _) = reconciled_native_events(&events, 130);
        assert_eq!(outcomes["tests/spawn.xsh::spawns_descendants"], "cancelled");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !processes_with_marker(&marker).is_empty() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(processes_with_marker(&marker), Vec::<String>::new());
    }
}

/// macOS assesses a newly linked executable on its first launch, which can
/// take seconds, so a signal sent a fixed delay after that launch can land
/// before xsht has installed its handlers.
fn launch_once() {
    let status = Command::new(test_bin!("xsht"))
        .arg("help")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .expect("launch xsht once");
    assert!(status.success(), "{status:?}");
}

/// A signal during a long `xsht lint --fix` ends the run between files or
/// fix rounds. Fixed files are written only after every file is done, so an
/// interrupted run leaves each file exactly as it was.
///
/// The signal goes to a spawned `xsht`. A cancellation request is state of
/// the whole process, and the tests of this target run as threads of one
/// process that call the same commands, so a request raised here would
/// interrupt whichever of them was running.
#[test]
fn lint_fix_cancellation_writes_no_file() {
    let mut functions = String::new();
    for index in 0..1000 {
        functions.push_str(&format!(
            "pure pick_{index}(n: Int) -> Int {{\n  let chosen = match n {{\n    1 => 10,\n    else => 20,\n  }}\n  chosen + 1\n}}\n\n"
        ));
    }
    functions.push_str("print ${pick_0(1)}\n");
    for signal in [libc::SIGTERM, libc::SIGINT] {
        let root = TempDir::new().expect("temporary lint fixture");
        for file in 0..96 {
            fs::write(root.path().join(format!("module_{file}.xsh")), &functions)
                .expect("write lint fixture");
        }
        launch_once();
        let mut lint = Command::new(test_bin!("xsht"))
            .args(["lint", "--fix", "."])
            .current_dir(root.path())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("start xsht lint");
        // Long enough for the handlers to be installed, far shorter than the
        // run: every file has a thousand fixes.
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(
            lint.try_wait().expect("poll lint").is_none(),
            "the lint run ended before it could be interrupted; the fixture is too small"
        );
        assert_eq!(unsafe { libc::kill(lint.id() as libc::pid_t, signal) }, 0);
        let started = std::time::Instant::now();
        let output = lint.wait_with_output().expect("wait for lint");
        assert_eq!(
            output.status.code(),
            Some(128 + signal),
            "{:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "");
        let name = if signal == libc::SIGINT {
            "SIGINT"
        } else {
            "SIGTERM"
        };
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(&format!("interrupted by {name}")),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        // One file's check and one fix round at most separate two looks at
        // the signal.
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
        for file in 0..96 {
            let path = root.path().join(format!("module_{file}.xsh"));
            assert!(
                fs::read_to_string(&path).expect("read lint fixture") == functions,
                "{} changed",
                path.display()
            );
        }
    }
}

/// One file is one unit of formatting work, so a signal that arrives while a
/// large file is being formatted is answered by the command and not by the
/// worker: `xsht fmt` leaves at once, and the file, which only the command
/// writes after every file is formatted, is untouched.
///
/// The signal goes to a spawned `xsht` for the reason given above.
#[test]
fn fmt_cancellation_during_one_large_file_is_prompt_and_writes_no_file() {
    // Every function needs formatting, and the file is large enough that
    // loading, checking, and formatting it takes seconds.
    let mut functions = String::new();
    for index in 0..100_000 {
        functions.push_str(&format!(
            "pure pick_{index}(n: Int) -> Int {{\n  let chosen = match n {{\n    1 => 10,\n    else => 20,\n  }}\n  chosen   + 1\n}}\n\n"
        ));
    }
    functions.push_str("print ${pick_0(1)}\n");
    for signal in [libc::SIGTERM, libc::SIGINT] {
        let root = TempDir::new().expect("temporary format fixture");
        let file = root.path().join("large.xsh");
        fs::write(&file, &functions).expect("write format fixture");
        launch_once();
        let mut format = Command::new(test_bin!("xsht"))
            .args(["fmt", "large.xsh"])
            .current_dir(root.path())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("start xsht fmt");
        // Long enough for the handlers to be installed, far shorter than the
        // run.
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(
            format.try_wait().expect("poll fmt").is_none(),
            "the format run ended before it could be interrupted; the fixture is too small"
        );
        assert_eq!(unsafe { libc::kill(format.id() as libc::pid_t, signal) }, 0);
        let started = std::time::Instant::now();
        let output = format.wait_with_output().expect("wait for fmt");
        assert_eq!(
            output.status.code(),
            Some(128 + signal),
            "{:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout), "");
        let name = if signal == libc::SIGINT {
            "SIGINT"
        } else {
            "SIGTERM"
        };
        assert!(
            String::from_utf8_lossy(&output.stderr).contains(&format!("interrupted by {name}")),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        // The command looks at the signal many times a second while the
        // worker is inside the file; it does not wait for the file.
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "{:?}",
            started.elapsed()
        );
        assert!(
            fs::read_to_string(&file).expect("read format fixture") == functions,
            "the interrupted run wrote the file"
        );
    }
}

#[test]
fn test_runner_times_out_hung_tests_and_stops_their_descendants() {
    let root = TempDir::new().expect("temporary timeout fixture");
    let marker = format!("xsht-timeout-{}", std::process::id());
    fs::create_dir(root.path().join("tests")).expect("create test root");
    fs::write(
        root.path().join("tests/hang.xsh"),
        format!(
            "\
test spins {{ |ctx|
  defer {{ print \"spins cleanup ran\" }}
  var n = 0
  while true {{ n += 1 }}
}}

test sleeping_script {{ |ctx|
  let output = test.run_script(ctx, \"\"\"
run sh -c \"sleep 300; : {marker}-grandchild\"
\"\"\", [\"{marker}-child\"])?
  assert output.success
}}

test sleeping_command {{ |ctx|
  run sh -c \"sleep 300; : {marker}-command\"
}}

test own_shorter_limit {{ |ctx|
  test.timeout(ctx, 200ms)
  time.sleep(30s)
}}

test own_longer_limit {{ |ctx|
  test.timeout(ctx, 30s)
  time.sleep(1500ms)
}}

test passes {{ |ctx|
  assert 1 == 1
}}
"
        ),
    )
    .expect("write timeout fixture");
    let started = std::time::Instant::now();
    let mut runner = Command::new(test_bin!("xsht"))
        .args(["test", "--jobs", "2", "--timeout", "1s"])
        .current_dir(root.path())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("start xsht test");
    let status = loop {
        if let Some(status) = runner.try_wait().expect("poll runner") {
            break status;
        }
        if started.elapsed() > std::time::Duration::from_secs(60) {
            let _ = runner.kill();
            panic!("hung tests did not time out");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let mut stdout = String::new();
    std::io::Read::read_to_string(
        &mut runner.stdout.take().expect("runner stdout"),
        &mut stdout,
    )
    .expect("read runner stdout");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(30),
        "{stdout}"
    );
    assert_eq!(status.code(), Some(1), "{stdout}");
    for name in [
        "spins",
        "sleeping_script",
        "sleeping_command",
        "own_shorter_limit",
    ] {
        assert!(
            stdout.contains(&format!("tests/hang.xsh::{name} ... TIMEOUT")),
            "{name}: {stdout}"
        );
    }
    assert!(
        stdout.contains(
            "---- tests/hang.xsh::spins ----\nstdout:\nspins cleanup ran\nTIMEOUT after 1s\n"
        ),
        "{stdout}"
    );
    assert!(stdout.contains("TIMEOUT after 200ms"), "{stdout}");
    assert!(
        stdout.contains("tests/hang.xsh::own_longer_limit ... ok"),
        "{stdout}"
    );
    assert!(stdout.contains("tests/hang.xsh::passes ... ok"), "{stdout}");
    assert!(
        stdout.contains("test result: FAILED. 2 passed; 4 failed; 0 skipped"),
        "{stdout}"
    );
    assert_eq!(processes_with_marker(&marker), Vec::<String>::new());

    let invalid = Command::new(test_bin!("xsht"))
        .args(["test", "--timeout", "soon"])
        .current_dir(root.path())
        .output()
        .expect("run xsht test with an invalid timeout");
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("`--timeout` expects a duration"));
}

#[test]
fn native_test_route_witness_captures_the_exact_oracle_in_both_modes() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root");
    let test_id = "tests/xsh/frame-apply-oracles.xsh::test_frame_apply_empty_map";
    let source = b"let empty: Map[Str, Int] = {}\nassert empty.len() == 0\n";
    let harness_prefix =
        xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_HARNESS_ENV_PREFIX;
    let test_id_env = format!("{harness_prefix}_TEST_ID");
    let output_dir_env = format!("{harness_prefix}_OUTPUT_DIR");

    for (forced, route, mode) in [
        (false, "explicit_frame_apply_path", "normal"),
        (true, "generic_operand_apply_path", "forced"),
    ] {
        let output_root = cli_tempdir();
        let mut command = Command::new(test_bin!("xsht"));
        command.args(["test"]);
        if forced {
            command.arg("--force-frames");
        }
        let output = command
            .args(["--exact", test_id])
            .current_dir(&workspace)
            .env(&test_id_env, test_id)
            .env(&output_dir_env, output_root.path())
            .output()
            .expect("run exact native test oracle");

        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(output.stderr.is_empty());
        assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed; 0 failed; 0 skipped"));
        assert_route_witness(output_root.path(), test_id, source, route, mode);
    }
}

#[test]
fn native_test_route_witness_descriptor_survives_script_environment_values() {
    let root = cli_tempdir();
    let tests = root.path().join("tests");
    fs::create_dir(&tests).expect("create native test root");
    let route_prefix = xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_ENV_PREFIX;
    let harness_prefix =
        xsh::execution::evaluator::NATIVE_TEST_ROUTE_WITNESS_HARNESS_ENV_PREFIX;
    let test_id_env = format!("{harness_prefix}_TEST_ID");
    let output_dir_env = format!("{harness_prefix}_OUTPUT_DIR");
    let child_source = format!(
        "assert env.get_or(\"{route_prefix}_TRANSPORT_TEST_ID\", \"absent\")? == \"forged\"\n\
         assert env.get_or(\"{route_prefix}_TRANSPORT_OUTPUT_DIR\", \"absent\")? == \"forged\"\n\
         assert env.get_or(\"{route_prefix}_TRANSPORT_SOURCE_HASH\", \"absent\")? == \"forged\"\n\
         assert env.get_or(\"{harness_prefix}_TEST_ID\", \"absent\")? == \"absent\"\n\
         assert env.get_or(\"{harness_prefix}_OUTPUT_DIR\", \"absent\")? == \"absent\"\n\
         let inherited = run.capture --text \"/usr/bin/env\"\n\
         assert \"{route_prefix}_TRANSPORT_TEST_ID=forged\" in inherited.stdout\n\
         assert \"{route_prefix}_TRANSPORT_OUTPUT_DIR=forged\" in inherited.stdout\n\
         assert \"{route_prefix}_TRANSPORT_SOURCE_HASH=forged\" in inherited.stdout\n\
         assert !(\"{harness_prefix}_TEST_ID\" in inherited.stdout)\n\
         assert !(\"{harness_prefix}_OUTPUT_DIR\" in inherited.stdout)\n\
         let empty: Map[Str, Int] = {{}}\nassert empty.len() == 0\nprint \"same\"\n"
    );
    let child_source = format!(
        "assert env.get_or(\"XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER\", \"absent\")? == \"absent\"\n{child_source}"
    );
    let child_source = format!(
        "{child_source}assert !(\"XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER\" in inherited.stdout)\n"
    );
    let fixture = format!(
        r#"test test_expr_empty_map {{ |ctx|
  assert env.get_or("{harness_prefix}_TEST_ID", "absent")? == "absent"
  assert env.get_or("{harness_prefix}_OUTPUT_DIR", "absent")? == "absent"
  assert env.get_or("XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER", "absent")? == "absent"
  let output = test.run_xsh(ctx, r"""{child_source}""", env: {{
    {route_prefix}_TRANSPORT_TEST_ID: "forged",
    {route_prefix}_TRANSPORT_OUTPUT_DIR: "forged",
    {route_prefix}_TRANSPORT_SOURCE_HASH: "forged",
    {harness_prefix}_TEST_ID: "forged",
    {harness_prefix}_OUTPUT_DIR: "forged",
    XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER: "forged",
  }})?
  assert output.success, output.stderr
  assert output.stdout_bytes == b"same\n"
  assert output.stderr_bytes == b""
}}

test unobserved {{ |ctx|
  assert env.get_or("{harness_prefix}_TEST_ID", "absent")? == "absent"
  assert env.get_or("{harness_prefix}_OUTPUT_DIR", "absent")? == "absent"
  assert env.get_or("XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER", "absent")? == "absent"
  let output = test.run_xsh(ctx, r"""{child_source}""", env: {{
    {route_prefix}_TRANSPORT_TEST_ID: "forged",
    {route_prefix}_TRANSPORT_OUTPUT_DIR: "forged",
    {route_prefix}_TRANSPORT_SOURCE_HASH: "forged",
    {harness_prefix}_TEST_ID: "forged",
    {harness_prefix}_OUTPUT_DIR: "forged",
    XSH_INTERNAL_ROUTE_WITNESS_FD_MARKER: "forged",
  }})?
  assert output.success, output.stderr
  assert output.stdout_bytes == b"same\n"
  assert output.stderr_bytes == b""
}}
"#
    );
    fs::write(tests.join("witness.xsh"), fixture).expect("write native test fixture");
    let test_id = "tests/witness.xsh::test_expr_empty_map";
    for (forced, route, mode) in [
        (false, "explicit_frame_apply_path", "normal"),
        (true, "generic_operand_apply_path", "forced"),
    ] {
        let output_root = cli_tempdir();
        let mut command = Command::new(test_bin!("xsht"));
        command.args(["test", "--jobs", "2"]);
        if forced {
            command.arg("--force-frames");
        }
        let output = command
            .current_dir(root.path())
            .env(&test_id_env, test_id)
            .env(&output_dir_env, output_root.path())
            .output()
            .expect("run parallel tests over one prepared program");

        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(output.stderr.is_empty());
        assert!(String::from_utf8_lossy(&output.stdout).contains("2 passed; 0 failed; 0 skipped"));
        assert_route_witness(
            output_root.path(),
            test_id,
            child_source.as_bytes(),
            route,
            mode,
        );
    }
}

#[test]
fn native_test_route_witness_environment_fake_transport_does_not_activate_capture() {
    let root = cli_tempdir();
    let tests = root.path().join("tests");
    fs::create_dir(&tests).expect("create native test root");
    let output_root = cli_tempdir();
    let test_id = "tests/spoof.xsh::fake";
    let child_source = "let empty: Map[Str, Int] = {}\nassert empty.len() == 0\n";
    let fixture = format!(
        "test fake {{ |ctx|\n  let output = test.run_xsh(ctx, r\"\"\"{child_source}\"\"\")?\n  assert output.success, output.stderr\n}}\n"
    );
    fs::write(tests.join("spoof.xsh"), fixture).expect("write fake transport test fixture");

    let output = Command::new(test_bin!("xsht"))
        .args(["test", "--exact", test_id])
        .current_dir(root.path())
        .env(
            "XSH_INTERNAL_TEST_FORCE_FRAMES_ROUTE_WITNESS_TRANSPORT_TEST_ID",
            test_id,
        )
        .env(
            "XSH_INTERNAL_TEST_FORCE_FRAMES_ROUTE_WITNESS_TRANSPORT_OUTPUT_DIR",
            output_root.path(),
        )
        .env(
            "XSH_INTERNAL_TEST_FORCE_FRAMES_ROUTE_WITNESS_TRANSPORT_SOURCE_HASH",
            sha256_hex(child_source.as_bytes()),
        )
        .output()
        .expect("run environment fake transport test");

    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(!output_root.path().join("route-witness.json").exists());
}

fn compare_fixture(original: &[(&str, &str)], candidate: &[(&str, &str)]) -> std::process::Output {
    let root = cli_tempdir();
    let old = root.path().join("original");
    let new = root.path().join("candidate");
    fs::create_dir_all(&old).unwrap();
    fs::create_dir_all(&new).unwrap();
    for (directory, sources) in [(&old, original), (&new, candidate)] {
        for (name, source) in sources {
            let path = directory.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, source).unwrap();
        }
    }
    let output = Command::new(test_bin!("xsht"))
        .args(["check", "--compare-with"])
        .arg(&old)
        .arg("--candidate-root")
        .arg(&new)
        .arg(new.join("main.xsh"))
        .output().expect("compare interfaces");
    for (directory, sources) in [(&old, original), (&new, candidate)] {
        for (name, source) in sources {
            assert_eq!(fs::read_to_string(directory.join(name)).unwrap(), *source);
        }
    }
    output
}

#[test]
fn xsht_check_compare_preserves_imported_nominal_identity_and_candidate_bytes() {
    let original = [
        ("main.xsh", "use model as original\npure keep(value: original.Item) -> original.Item { value }\n"),
        ("model.xsh", "##! Model values.\n## A model record.\nexport type Item = {value: Int}\n## Construct a record.\nexport pure make() -> Item { Item(value: 1) }\n"),
    ];
    let candidate = [
        ("main.xsh", "use model as renamed\npure keep(value: renamed.Item) -> renamed.Item { value }\n"),
        ("model.xsh", "##! Model values.\n## A model record.\nexport type Item = {value: Int}\n## Construct a record.\nexport pure make() -> Item { Item(value: 2) }\n"),
    ];
    let output = compare_fixture(&original, &candidate);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"xsht check interface qualification: 2 callable, 0 CLI\n");
    let invalid_import = [candidate[0], ("model.xsh", "##! Model values.\n## A model record.\nexport type Item = {value: Int}\n## Construct a record.\nexport pure make() -> Item { Item(value: \"invalid candidate bytes\") }\n")];
    let output = compare_fixture(&original, &invalid_import);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("model.xsh"));
}

#[test]
fn xsht_check_compare_qualifies_generic_equivalence_and_concrete_instances() {
    for (original, candidate) in [
        ("pure identity(value) { value }\n", "pure identity(value) { value }\n"),
        ("pure identity(value: Int) -> Int { value }\n", "pure identity(value) { value }\n"),
    ] {
        let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert_eq!(output.stdout, b"xsht check interface qualification: 1 callable, 0 CLI\n");
    }
}

#[test]
fn xsht_check_compare_rejects_declaration_and_contract_mutations() {
    for (original, candidate, diagnostic) in [
        ("pure keep(value: Int) -> Int { value }\npure removed() -> Int { 1 }\n", "pure keep(value: Int) -> Int { value }\n", "missing candidate declaration"),
        ("pure keep(value: Int) -> Int { value }\n", "pure keep(value: Int) -> Int { value }\npure extra() -> Int { 1 }\n", "extra candidate declaration"),
        ("pure keep(value: Int) -> Int { value }\n", "let value = 1\n", "missing candidate declaration"),
        ("pure choose(left, right) { left }\n", "pure choose(left, right) { right }\n", "contract mismatch"),
        ("pure keep(value: Int) -> Int { value }\n", "proc keep(value: Int) -> Int { return value }\n", "contract mismatch"),
        ("proc perform() [] {}\n", "proc perform() [io] { print \"changed effect\" }\n", "contract mismatch"),
        ("pure keep(value: Int) -> Int { value }\n", "pure keep(value: Int) -> Int { \"wrong\" }\n", "qualification failed"),
        ("pure choose(value: Str) -> Int { 1 }\n", "pure choose(value) { value }\n", "cannot establish interface compatibility"),
        ("let value = 1\n", "let value = 1\n", "must contain callable declarations"),
    ] {
        let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
        assert_eq!(output.status.code(), Some(2), "{original} => {candidate}");
        assert!(String::from_utf8_lossy(&output.stderr).contains(diagnostic), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

#[test]
fn xsht_check_compare_rejects_unpaired_sources() {
    for (original, candidate, diagnostic) in [
        (vec![("main.xsh", "use helper\npure keep() -> Int { helper.value() }\n"), ("helper.xsh", "##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n")], vec![("main.xsh", "use helper\npure keep() -> Int { helper.value() }\n")], "missing candidate source"),
        (vec![("main.xsh", "pure keep() -> Int { 1 }\n")], vec![("main.xsh", "pure keep() -> Int { 1 }\n"), ("extra.xsh", "pure extra() -> Int { 2 }\n")], "extra.xsh"),
    ] {
        let output = compare_fixture(&original, &candidate);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains(diagnostic), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

#[test]
fn xsht_check_compare_rejects_incomplete_or_mutating_options() {
    for args in [
        vec!["check", "--compare-with", "."],
        vec!["check", "--candidate-root", "."],
        vec!["check", "--compare-with", ".", "--candidate-root", "."],
        vec!["check", "--compare-with", ".", "--candidate-root", ".", "--annotate", "main.xsh"],
        vec!["check", "--compare-with", ".", "--candidate-root", ".", "--summary", "main.xsh"],
    ] {
        let output = Command::new(test_bin!("xsht")).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
    }
}

#[test]
fn xsht_check_compare_skips_irrelevant_symlinks_and_rejects_external_imports() {
    use std::os::unix::fs::symlink;
    let root = cli_tempdir();
    let original = root.path().join("original");
    let candidate = root.path().join("candidate");
    fs::create_dir_all(&original).unwrap();
    fs::create_dir_all(&candidate).unwrap();
    for directory in [&original, &candidate] {
        fs::write(directory.join("main.xsh"), "pure keep() -> Int { 1 }\n").unwrap();
    }
    symlink("absent", candidate.join("broken")).unwrap();
    symlink(".", candidate.join("loop")).unwrap();
    let compare = || Command::new(test_bin!("xsht"))
        .args(["check", "--compare-with"])
        .arg(&original).arg("--candidate-root").arg(&candidate)
        .arg(candidate.join("main.xsh"))
        .output().expect("compare source trees with symlinks");
    let output = compare();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let external = root.path().join("external.xsh");
    fs::write(&external, "##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n").unwrap();
    for directory in [&original, &candidate] {
        symlink(&external, directory.join("external.xsh")).unwrap();
        fs::write(directory.join("main.xsh"), "use external\npure keep() -> Int { external.value() }\n").unwrap();
    }
    let output = compare();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("must be a file inside"), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn xsht_check_compare_qualifies_cli_parsing_contracts() {
    let original = "cli main build(jobs: Int = 4, ...files: List[Str]) [] {}\ncli main status() [] {}\n";
    let candidate = "type Unrelated = Int\ncli main status() [] {}\ncli main build(jobs = 4, ...files: List[Str]) [] {}\n";
    let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"xsht check interface qualification: 0 callable, 2 CLI\n");
}

#[test]
fn xsht_check_compare_rejects_cli_parsing_mutations() {
    let original = "cli main build(jobs: Int = 4, ...files: List[Str]) [] {}\n";
    for candidate in [
        "cli main build(jobs: Int = 5, ...files: List[Str]) [] {}\n",
        "cli main build(jobs: UInt = 4, ...files: List[Str]) [] {}\n",
        "cli main build(workers: Int = 4, ...files: List[Str]) [] {}\n",
        "cli main build(jobs: Int = 4, files: List[Str] = []) [] {}\n",
        "cli main check(jobs: Int = 4, ...files: List[Str]) [] {}\n",
        "cli main build(jobs: Int = 4, ...files: List[Str]) [io] {}\n",
    ] {
        let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("CLI parsing contract") || stderr.contains("missing candidate declaration"), "{stderr}");
    }
    let original = "pure jobs() -> Int { 4 }\ncli main(count: Int = jobs()) [] {}\n";
    let candidate = "pure jobs() -> Int { 4 }\ncli main(count: Int = jobs() + 0) [] {}\n";
    let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("CLI parsing contract"));
}

#[test]
fn xsht_check_compare_accepts_equivalent_stream_and_nested_schema_contracts() {
    for source in [
        "stream numbers() [] -> Stream[Int] { yield 1 }\n",
        "type Item = {value: Int}\ntype Make = pure(value: Int) -> Item\npure keep(make: Make) -> Make { make }\n",
    ] {
        let shifted = format!("type Unrelated = Int\n{source}");
        let output = compare_fixture(&[("main.xsh", source)], &[("main.xsh", &shifted)]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

#[test]
fn xsht_check_compare_rejects_export_visibility_changes() {
    for (original, candidate) in [
        ("export pure keep() -> Int { 1 }\n", "pure keep() -> Int { 1 }\n"),
        ("pure keep() -> Int { 1 }\n", "export pure keep() -> Int { 1 }\n"),
    ] {
        let control = compare_fixture(&[("main.xsh", original)], &[("main.xsh", original)]);
        assert!(control.status.success(), "{}", String::from_utf8_lossy(&control.stderr));
        let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("export visibility mismatch"));
    }
}

#[test]
fn xsht_check_compare_rejects_retargeted_reachable_symlinks() {
    use std::os::unix::fs::symlink;
    for directory_link in [false, true] {
        let root = cli_tempdir();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        for directory in [&original, &candidate] {
            fs::create_dir_all(directory).unwrap();
            if directory_link {
                fs::create_dir_all(directory.join("a")).unwrap();
                fs::create_dir_all(directory.join("b")).unwrap();
                fs::write(directory.join("a/item.xsh"), "##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n").unwrap();
                fs::write(directory.join("b/item.xsh"), "##! String values.\n## Return a string.\nexport pure value() -> Str { \"wrong target\" }\n").unwrap();
                fs::write(directory.join("main.xsh"), "use helper.item as h\nuse a.item as a\nuse b.item as b\npure keep() -> Int { h.value() }\n").unwrap();
            } else {
                fs::write(directory.join("a.xsh"), "##! Integer values.\n## Return an integer.\nexport pure value() -> Int { 1 }\n").unwrap();
                fs::write(directory.join("b.xsh"), "##! String values.\n## Return a string.\nexport pure value() -> Str { \"wrong target\" }\n").unwrap();
                fs::write(directory.join("main.xsh"), "use helper as h\nuse a\nuse b\npure keep() -> Int { h.value() }\n").unwrap();
            }
        }
        if directory_link {
            symlink("a", original.join("helper")).unwrap();
            symlink("a", candidate.join("helper")).unwrap();
        } else {
            symlink("a.xsh", original.join("helper.xsh")).unwrap();
            symlink("a.xsh", candidate.join("helper.xsh")).unwrap();
        }
        let compare = || Command::new(test_bin!("xsht"))
            .args(["check", "--compare-with"]).arg(&original)
            .arg("--candidate-root").arg(&candidate).arg(candidate.join("main.xsh"))
            .output().expect("compare retargeted import symlinks");
        let control = compare();
        assert!(control.status.success(), "{}", String::from_utf8_lossy(&control.stderr));
        if directory_link {
            fs::remove_file(candidate.join("helper")).unwrap();
            symlink("b", candidate.join("helper")).unwrap();
        } else {
            fs::remove_file(candidate.join("helper.xsh")).unwrap();
            symlink("b.xsh", candidate.join("helper.xsh")).unwrap();
        }
        let output = compare();
        assert_eq!(output.status.code(), Some(2), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stderr).contains("candidate import resolution differs"), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

#[test]
fn xsht_check_compare_rejects_retargeted_entry_symlinks() {
    use std::os::unix::fs::symlink;
    for directory_link in [false, true] {
        let root = cli_tempdir();
        let original = root.path().join("original");
        let candidate = root.path().join("candidate");
        for directory in [&original, &candidate] {
            fs::create_dir_all(directory).unwrap();
            if directory_link {
                fs::create_dir_all(directory.join("a")).unwrap();
                fs::create_dir_all(directory.join("b")).unwrap();
                fs::write(directory.join("a/main.xsh"), "pure value() -> Int { 1 }\n").unwrap();
                fs::write(directory.join("b/main.xsh"), "pure value() -> Str { \"other entry\" }\n").unwrap();
                symlink("a", directory.join("entry")).unwrap();
            } else {
                fs::write(directory.join("a.xsh"), "pure value() -> Int { 1 }\n").unwrap();
                fs::write(directory.join("b.xsh"), "pure value() -> Str { \"other entry\" }\n").unwrap();
                symlink("a.xsh", directory.join("main.xsh")).unwrap();
            }
        }
        let selected = candidate.join(if directory_link { "entry/main.xsh" } else { "main.xsh" });
        let compare = || Command::new(test_bin!("xsht"))
            .args(["check", "--compare-with"]).arg(&original)
            .arg("--candidate-root").arg(&candidate).arg(&selected)
            .output().expect("compare entry symlinks");
        let control = compare();
        assert!(control.status.success(), "{}", String::from_utf8_lossy(&control.stderr));
        if directory_link {
            fs::remove_file(candidate.join("entry")).unwrap();
            symlink("b", candidate.join("entry")).unwrap();
        } else {
            fs::remove_file(candidate.join("main.xsh")).unwrap();
            symlink("b.xsh", candidate.join("main.xsh")).unwrap();
        }
        let output = compare();
        assert_eq!(output.status.code(), Some(2), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stderr).contains("candidate entry resolution differs"));
    }
}

#[test]
fn xsht_check_compare_rejects_changed_pipeline_selection_with_same_interface() {
    let original = "pure aggregate(items: List[Int]) -> Int { items |> count() }\n";
    let candidate = "pure aggregate(items: List[Int]) -> Int { items |> sum() }\n";
    for source in [original, candidate] {
        let control = compare_fixture(&[("main.xsh", source)], &[("main.xsh", source)]);
        assert!(control.status.success(), "{}", String::from_utf8_lossy(&control.stderr));
    }
    let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("checked body contract mismatch"), "{stderr}");
    assert!(stderr.contains("main.xsh::aggregate"), "{stderr}");
}

#[test]
fn xsht_check_compare_rejects_removed_unsigned_local_validation() {
    let original = "proc bounded(value: Int) [] -> Int { let checked: UInt = value; checked }\n";
    let candidate = "proc bounded(value: Int) [] -> Int { let checked = value; checked }\n";
    for source in [original, candidate] {
        let control = compare_fixture(&[("main.xsh", source)], &[("main.xsh", source)]);
        assert!(control.status.success(), "{}", String::from_utf8_lossy(&control.stderr));
    }
    let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("checked body contract mismatch"), "{stderr}");
    assert!(stderr.contains("main.xsh::bounded"), "{stderr}");
}

#[test]
fn xsht_check_compare_accepts_removed_plain_integer_local_annotation() {
    let original = "pure copy(value: Int) -> Int { let checked: Int = value; checked }\n";
    let candidate = "pure copy(value: Int) -> Int { let checked = value; checked }\n";
    for source in [original, candidate] {
        let control = compare_fixture(&[("main.xsh", source)], &[("main.xsh", source)]);
        assert!(control.status.success(), "{}", String::from_utf8_lossy(&control.stderr));
    }
    let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("checked body contract mismatch"));
}

#[test]
fn xsht_check_compare_rejects_changed_required_effects_with_same_interface() {
    use xsh::frontend::check::{CheckOptions, Checker};
    use xsh::frontend::source::SourceId;
    use xsh::frontend::syntax::node::Effect;
    use xsh::frontend::syntax::parser::Parser;

    let original = "proc observe() [time] -> Int { let _ = time.now(); 1 }\n";
    let candidate = "proc observe() [time] -> Int { 1 }\n";
    let effects = |source: &str| {
        let parsed = Parser::parse_source_arena_only(SourceId::new(0), source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = Checker::check_arena_with_options(&parsed.arena, source, CheckOptions::for_check_cli());
        assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
        assert_eq!(checked.function_effect_facts.len(), 1);
        checked.function_effect_facts.into_values().next().unwrap()
    };
    let old_effects = effects(original);
    let new_effects = effects(candidate);
    assert_eq!(old_effects.effective, new_effects.effective);
    assert_eq!(old_effects.required.concrete(), Ok(Some(vec![Effect::Time])));
    assert_eq!(new_effects.required.concrete(), Ok(Some(Vec::new())));
    for source in [original, candidate] {
        let control = compare_fixture(&[("main.xsh", source)], &[("main.xsh", source)]);
        assert!(control.status.success(), "{}", String::from_utf8_lossy(&control.stderr));
    }
    let output = compare_fixture(&[("main.xsh", original)], &[("main.xsh", candidate)]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("checked body contract mismatch"), "{stderr}");
    assert!(stderr.contains("main.xsh::observe"), "{stderr}");
}

#[test]
fn coverage_reports_executed_lines_short_circuit_and_killed_child_gap() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/coverage");
    for name in ["calibration.xsh", "dynamic.xsh", "plugin.xsh", "suffixless", "killed.xsh", "child_test.xsh"] {
        let target = if name == "calibration.xsh" || name == "dynamic.xsh" || name == "child_test.xsh" { root.path().join("tests").join(name) } else { root.path().join(name) };
        fs::copy(fixtures.join(name), target).unwrap();
    }
    let report = root.path().join("report.json");
    let output = Command::new(coverage_xsht_binary()).args(["test", "--cov-json"]).arg(&report).current_dir(root.path()).output().unwrap();
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let text = fs::read_to_string(report).unwrap();
    let parsed = xsh::host::json::parse(&text).unwrap();
    let files = native_event_field(&parsed, "source_coverage").as_seq().unwrap();
    let file = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "tests/calibration.xsh").unwrap();
    let executable = native_event_field(file, "executable_line_numbers").as_seq().unwrap().iter().map(native_event_number).collect::<std::collections::BTreeSet<_>>();
    let hits = native_event_field(file, "line_tests");
    let covered = executable.iter().copied().filter(|line| hits.get(&line.to_string()).is_some()).collect::<Vec<_>>();
    let uncovered = executable.iter().copied().filter(|line| hits.get(&line.to_string()).is_none()).collect::<Vec<_>>();
    assert_eq!(covered, [2, 5, 6, 9, 13, 17, 22, 23, 24, 25, 26, 27, 28, 29]);
    assert_eq!(uncovered, [7, 10, 11, 14, 15, 18, 19, 20]);
    for (start, end, expected_covered, expected_uncovered) in [
        (1, 3, &[2][..], &[][..]),
        (4, 7, &[5, 6][..], &[7][..]),
        (8, 11, &[9][..], &[10, 11][..]),
        (12, 15, &[13][..], &[14, 15][..]),
        (16, 20, &[17][..], &[18, 19, 20][..]),
    ] {
        assert_eq!(covered.iter().copied().filter(|line| (start..=end).contains(line)).collect::<Vec<_>>(), expected_covered);
        assert_eq!(uncovered.iter().copied().filter(|line| (start..=end).contains(line)).collect::<Vec<_>>(), expected_uncovered);
    }
    let source = fs::read_to_string(fixtures.join("calibration.xsh")).unwrap();
    let branches = native_event_field(file, "branches").as_seq().unwrap();
    let branch = |kind: &str, start: usize| branches.iter().find(|entry| {
        native_event_text(native_event_field(entry, "kind")) == kind
            && native_event_number(native_event_field(entry, "start_offset")) == start as u64
    }).unwrap();
    let if_start = source.find("if a and").unwrap();
    let condition = native_event_field(branch("bool", if_start + 3), "arms");
    assert_eq!(native_event_number(native_event_field(condition, "false")), 1);
    assert_eq!(native_event_number(native_event_field(condition, "true")), 0);
    let skipped = native_event_field(branch("bool", source.find("b or c").unwrap()), "arms");
    assert_eq!(native_event_number(native_event_field(skipped, "false")), 0);
    assert_eq!(native_event_number(native_event_field(skipped, "true")), 0);
    let chosen = native_event_field(branch("if", if_start), "arms");
    assert_eq!(native_event_number(native_event_field(chosen, "arm:0")), 0);
    assert_eq!(native_event_number(native_event_field(chosen, "else")), 1);
    let plain = Command::new(coverage_xsht_binary()).arg("test").current_dir(root.path()).output().unwrap();
    assert!(plain.status.success(), "{}", String::from_utf8_lossy(&plain.stderr));
    assert_eq!(native_event_field(&parsed, "unobserved_children_possible").as_bool(), Some(true));
    let status = native_event_field(&parsed, "test_collection");
    assert_eq!(native_event_text(native_event_field(status, "tests/child_test.xsh::killed_child")), "complete");
    let killed = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "killed.xsh").unwrap();
    assert_eq!(native_event_number(native_event_field(killed, "covered_lines")), 0);
    let dynamic = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "tests/dynamic.xsh").unwrap();
    assert_eq!(coverage_line_sets(dynamic), (vec![3, 4], vec![]));
    let plugin = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "plugin.xsh").unwrap();
    assert_eq!(coverage_line_sets(plugin), (vec![4], vec![5]));
    let suffixless = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "suffixless").unwrap();
    assert_eq!(coverage_line_sets(suffixless), (vec![2, 3], vec![4, 5]));
}

fn coverage_xsht_binary() -> PathBuf {
    let cargo_binary = Path::new(env!("CARGO_BIN_EXE_xsht"));
    let profile = cargo_binary.parent().unwrap();
    if profile.file_name().is_some_and(|name| name == "verification" || name == "release") {
        cargo_binary.to_path_buf()
    } else {
        profile.parent().unwrap().join("verification").join("xsht")
    }
}

#[test]
fn coverage_reports_match_loop_and_assertion_decisions() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/coverage/branches.xsh");
    let source = fs::read_to_string(&fixture).unwrap();
    fs::copy(fixture, root.path().join("tests/branches.xsh")).unwrap();
    let report = root.path().join("report.json");
    let output = Command::new(coverage_xsht_binary()).args(["test", "--cov-json"]).arg(&report).current_dir(root.path()).output().unwrap();
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let parsed = xsh::host::json::parse(&fs::read_to_string(report).unwrap()).unwrap();
    let files = native_event_field(&parsed, "source_coverage").as_seq().unwrap();
    let file = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "tests/branches.xsh").unwrap();
    let branches = native_event_field(file, "branches").as_seq().unwrap();
    let branch = |kind: &str, offset: usize| branches.iter().find(|entry| {
        native_event_text(native_event_field(entry, "kind")) == kind
            && native_event_number(native_event_field(entry, "start_offset")) == offset as u64
    }).unwrap();
    let matched = native_event_field(branch("match", source.find("match s").unwrap()), "arms");
    assert_eq!(native_event_number(native_event_field(matched, "arm:0")), 0);
    assert_eq!(native_event_number(native_event_field(matched, "arm:1")), 1);
    assert_eq!(native_event_number(native_event_field(matched, "arm:2")), 0);
    let condition = native_event_field(branch("loop", source.find("n < 2").unwrap()), "arms");
    assert_eq!(native_event_number(native_event_field(condition, "true")), 2);
    assert_eq!(native_event_number(native_event_field(condition, "false")), 1);
    let left = native_event_field(branch("bool", source.find("false or").unwrap()), "arms");
    assert_eq!(native_event_number(native_event_field(left, "false")), 1);
    let right = native_event_field(branch("bool", source.find("or true").unwrap() + 3), "arms");
    assert_eq!(native_event_number(native_event_field(right, "true")), 1);
}

#[test]
fn coverage_keeps_the_fast_routes_and_reports_the_forced_frame_coverage() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/coverage/routes.xsh");
    let source = fs::read_to_string(&fixture).unwrap();
    let report = |forced: bool| {
        let root = cli_tempdir();
        fs::create_dir(root.path().join("tests")).unwrap();
        fs::copy(&fixture, root.path().join("tests/routes.xsh")).unwrap();
        let report = root.path().join("report.json");
        let mut command = Command::new(coverage_xsht_binary());
        if forced { command.env("XSH_INTERNAL_TEST_FORCE_FRAMES", "1"); }
        let output = command.args(["test", "--cov-json"]).arg(&report).current_dir(root.path()).output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        assert!(stdout.contains("tests/routes.xsh::fast_routes ... ok"), "{stdout}");
        assert!(stdout.contains("tests/routes.xsh::failing_plan ... FAILED"), "{stdout}");
        let parsed = xsh::host::json::parse(&fs::read_to_string(report).unwrap()).unwrap();
        let file = native_event_field(&parsed, "source_coverage").as_seq().unwrap().iter()
            .find(|entry| native_event_text(native_event_field(entry, "file")) == "tests/routes.xsh").unwrap().clone();
        (format!("{:?}", native_event_field(&file, "line_tests")), format!("{:?}", native_event_field(&file, "branches")), coverage_line_sets(&file))
    };
    let frames = report(true);
    assert_eq!(report(false), frames);
    let line = |text: &str| source[..source.find(text).unwrap()].matches('\n').count() as u64 + 1;
    let (covered, uncovered) = &frames.2;
    assert!(covered.contains(&line("let b = a / (value - value)")), "{covered:?}");
    assert!(uncovered.contains(&line("let c = b + 1")), "{uncovered:?}");
}

#[test]
fn coverage_reports_fused_line_scan_decisions() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/coverage/scan-lines.xsh");
    fs::copy(fixture, root.path().join("tests/scan-lines.xsh")).unwrap();
    let report = root.path().join("report.json");
    let output = Command::new(coverage_xsht_binary()).args(["test", "--cov-json"]).arg(&report).current_dir(root.path()).output().unwrap();
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let parsed = xsh::host::json::parse(&fs::read_to_string(report).unwrap()).unwrap();
    let files = native_event_field(&parsed, "source_coverage").as_seq().unwrap();
    let file = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "tests/scan-lines.xsh").unwrap();
    let branches = native_event_field(file, "branches").as_seq().unwrap();
    let branch = |kind: &str| branches.iter().find(|entry| native_event_text(native_event_field(entry, "kind")) == kind).unwrap();
    for kind in ["if", "loop"] {
        let arms = native_event_field(branch(kind), "arms");
        assert_eq!(native_event_number(native_event_field(arms, "fused")), 1);
        for arm in if kind == "if" { &["arm:0", "arm:1", "else"][..] } else { &["true", "false"][..] } {
            assert_eq!(native_event_number(native_event_field(arms, arm)), 0);
        }
    }
    assert_eq!(native_event_number(native_event_field(file, "fused_branch_points")), 2);
    let totals = native_event_field(native_event_field(&parsed, "source_totals_by_basis"), "ast");
    assert_eq!(native_event_number(native_event_field(totals, "fused_branch_points")), 2);
    let (covered, uncovered) = coverage_line_sets(file);
    for line in 4..=9 { assert!(covered.contains(&line), "line {line}: {covered:?} {uncovered:?}"); }
}

#[test]
fn coverage_reports_fused_byte_scanner_without_selecting_branch_arms() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/coverage/scan-bytes.xsh");
    let source = fs::read_to_string(&fixture).unwrap();
    fs::copy(fixture, root.path().join("tests/scan-bytes.xsh")).unwrap();
    let report = root.path().join("report.json");
    let output = Command::new(coverage_xsht_binary()).args(["test", "--cov-json"]).arg(&report).current_dir(root.path()).output().unwrap();
    assert!(output.status.success(), "{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let parsed = xsh::host::json::parse(&fs::read_to_string(report).unwrap()).unwrap();
    let files = native_event_field(&parsed, "source_coverage").as_seq().unwrap();
    let file = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "tests/scan-bytes.xsh").unwrap();
    let start = source.find("while index < line_len").unwrap() as u64;
    let end = source.find("\n    any_code =").unwrap() as u64;
    let branches = native_event_field(file, "branches").as_seq().unwrap();
    let fused = branches.iter().filter(|entry| {
        let offset = native_event_number(native_event_field(entry, "start_offset"));
        offset >= start && offset < end
    }).collect::<Vec<_>>();
    assert!(!fused.is_empty());
    for entry in &fused {
        let arms = native_event_field(entry, "arms");
        assert_eq!(native_event_number(native_event_field(arms, "fused")), 1);
    }
    assert!(native_event_number(native_event_field(file, "fused_branch_points")) >= fused.len() as u64);
    let (covered, uncovered) = coverage_line_sets(file);
    let first_line = source[..start as usize].matches('\n').count() as u64 + 1;
    let last_line = source[..end as usize].matches('\n').count() as u64 + 1;
    assert!(covered.contains(&first_line));
    assert!(uncovered.iter().all(|line| !(first_line..=last_line).contains(line)), "{uncovered:?}");
}

fn coverage_line_sets(file: &xsh::host::json::Value) -> (Vec<u64>, Vec<u64>) {
    let lines = native_event_field(file, "executable_line_numbers").as_seq().unwrap();
    let hits = native_event_field(file, "line_tests");
    let mut covered = Vec::new();
    let mut uncovered = Vec::new();
    for line in lines.iter().map(native_event_number) {
        if hits.get(&line.to_string()).is_some() { covered.push(line); } else { uncovered.push(line); }
    }
    (covered, uncovered)
}

#[derive(deser::Deserialize)]
struct ProfileTestReport {
    format: String,
    complete: bool,
    execution_status: u8,
    completeness: ProfileTestCompleteness,
    sites: Vec<ProfileTestSite>,
    edges: Vec<ProfileTestEdge>,
    stages: Vec<ProfileTestStage>,
    critical_path: Vec<ProfileTestCritical>,
    critical_path_kind: String,
    unobserved: Vec<String>,
}

#[derive(deser::Deserialize)]
struct ProfileTestStage { span: Option<ProfileTestLocation>, executions: u64, parent_setup_ns: u64, parent_spawn_ns: u64, parent_wait_ns: u64, items: u64, workers: u64, worker: Vec<ProfileTestWorker>, critical_ns: u64, imbalance: f64, buffered_results: u64, buffered_bytes: u64, buffered_item_max_bytes: u64, input_bytes: u64 }
#[derive(deser::Deserialize, PartialEq, Eq)]
struct ProfileTestLocation { file: String, start: usize, end: usize }
#[derive(deser::Deserialize)]
struct ProfileTestWorker { items: u64, busy_ns: u64 }
#[derive(deser::Deserialize)]
struct ProfileTestCritical { kind: String }

#[derive(deser::Deserialize)]
struct ProfileTestCompleteness {
    overhead_ns_per_hook: u64,
    dropped: u64,
    omitted_path_calls: u64,
    blocked_time_rule: String,
    opaque_regions: Vec<ProfileTestOpaque>,
}

#[derive(deser::Deserialize)]
struct ProfileTestOpaque { kind: String, overlapping: bool, wall_ns: u64, count: u64 }

#[derive(deser::Deserialize)]
struct ProfileTestSite { call_site_span: Option<ProfileTestLocation>, kind: String, name: String, calls: u64, scalar_plan_calls: u64, inclusive_ns: u64, exclusive_ns: u64, blocked_ns: u64, alloc_count: u64, alloc_bytes: u64 }

#[derive(deser::Deserialize)]
struct ProfileTestEdge { caller: usize, callee: usize, calls: u64 }

fn run_profile_fixture(name: &str) -> ProfileTestReport {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile");
    let temp = cli_tempdir();
    let json = temp.path().join("profile.json");
    let folded = temp.path().join("profile.folded");
    let output = Command::new(test_bin!("xsht")).arg("profile").arg("--json").arg(&json).arg("--folded").arg(&folded).arg(fixtures.join(name)).output().expect("run profile");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(!fs::read_to_string(folded).expect("folded stacks").is_empty());
    let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(json).expect("read profile")).expect("parse profile");
    assert_eq!(report.format, "xsht-profile/1");
    assert_eq!(report.critical_path_kind, "dominant-aggregate-stack");
    assert!(String::from_utf8_lossy(&output.stdout).contains("profile: dominant aggregate stack"));
    assert!(report.complete);
    assert_eq!(report.completeness.dropped, 0);
    assert_eq!(report.completeness.omitted_path_calls, 0);
    assert!(report.completeness.overhead_ns_per_hook > 0);
    assert!(report.completeness.blocked_time_rule.contains("overlapping"));
    report
}

fn profile_site<'a>(report: &'a ProfileTestReport, name: &str) -> (usize, &'a ProfileTestSite) {
    report.sites.iter().enumerate().find(|(_, site)| site.name == name).unwrap_or_else(|| panic!("missing {name}: {:?}", report.sites.iter().map(|site| &site.name).collect::<Vec<_>>()))
}

#[test]
fn profile_dynamic_module_preparation_and_cache() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile");
    for (script, paths, calls) in [("modules.xsh", vec!["one.xsh", "two.xsh", "three.xsh"], 1), ("modules-repeated.xsh", vec!["one.xsh"], 3)] {
        let temp = cli_tempdir();
        let json = temp.path().join("profile.json");
        let output = Command::new(test_bin!("xsht")).args(["profile", "--json"]).arg(&json).arg(script).current_dir(&fixtures).env("XSH_PREPARED_CACHE", "off").output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(json).unwrap()).unwrap();
        assert!(report.complete);
        assert!(report.sites.iter().any(|site| site.name == "answer" && site.kind == "pure"));
        for path in &paths {
            let find = |kind: &str| report.sites.iter().enumerate().find(|(_, site)| site.kind == kind && site.name == *path).unwrap_or_else(|| panic!("missing {kind} {path}: {:?}", report.sites.iter().map(|s| (&s.kind, &s.name)).collect::<Vec<_>>()));
            let (load, load_site) = find("module");
            let (prepare, prepared) = find("module-prepare");
            let (init, initialized) = find("module-init");
            assert_eq!(load_site.calls, calls);
            assert_eq!(prepared.calls, 1);
            assert_eq!(initialized.calls, 1);
            assert!(prepared.inclusive_ns > 0 && prepared.alloc_bytes > 0);
            for child in [prepare, init] { assert!(report.edges.iter().any(|edge| edge.caller == load && edge.callee == child && edge.calls == 1)); }
            assert!(report.edges.iter().any(|edge| edge.caller == init && report.sites[edge.callee].name == "calculate" && edge.calls == 1));
            for phase in ["parse", "check", "lower"] {
                let (index, site) = report.sites.iter().enumerate().find(|(i, site)| site.kind == "prepare-phase" && site.name == phase && report.edges.iter().any(|edge| edge.caller == prepare && edge.callee == *i)).unwrap();
                assert_eq!(site.calls, 1, "{index} {phase}");
            }
        }
        assert_eq!(report.sites.iter().filter(|s| s.kind == "module-prepare").map(|s| s.calls).sum::<u64>(), paths.len() as u64);
        assert_eq!(report.sites.iter().filter(|s| s.kind == "module-init").map(|s| s.calls).sum::<u64>(), paths.len() as u64);
    }
}

#[test]
fn profile_reports_a_reused_dynamic_module_without_a_check_phase() {
    use std::os::unix::fs::PermissionsExt;
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile");
    let temp = cli_tempdir();
    let cache = temp.path().join("cache");
    fs::create_dir(&cache).unwrap();
    fs::set_permissions(&cache, fs::Permissions::from_mode(0o700)).unwrap();
    let profile = |name: &str| {
        let json = temp.path().join(name);
        let output = Command::new(test_bin!("xsht")).args(["profile", "--json"]).arg(&json).arg("modules.xsh").current_dir(&fixtures).env("XSH_PREPARED_CACHE", &cache).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(json).unwrap()).unwrap();
        assert!(report.complete);
        report
    };
    let phases = |report: &ProfileTestReport, path: &str| {
        let (prepare, prepared) = report.sites.iter().enumerate().find(|(_, site)| site.kind == "module-prepare" && site.name == path).unwrap_or_else(|| panic!("missing module-prepare {path}"));
        assert_eq!(prepared.calls, 1, "{path}");
        let mut phases = report.edges.iter().filter(|edge| edge.caller == prepare && report.sites[edge.callee].kind == "prepare-phase")
            .map(|edge| report.sites[edge.callee].name.clone()).collect::<Vec<_>>();
        phases.sort();
        phases
    };
    let cold = profile("cold.json");
    let warm = profile("warm.json");
    for path in ["one.xsh", "two.xsh", "three.xsh"] {
        assert_eq!(phases(&cold, path), ["check", "lower", "parse"], "{path}");
        assert_eq!(phases(&warm, path), ["lower", "parse"], "{path}");
        let init = |report: &ProfileTestReport| report.sites.iter().find(|site| site.kind == "module-init" && site.name == path).map(|site| site.calls);
        assert_eq!(init(&cold), Some(1), "{path}");
        assert_eq!(init(&warm), Some(1), "{path}");
    }
}

#[test]
fn profile_scalar_helper_allocations_do_not_scale_with_calls() {
    let small = run_profile_fixture("scalar-calls.xsh");
    let large = run_profile_fixture("scalar-calls-many.xsh");
    let (_, small_caller) = profile_site(&small, "caller");
    let (_, large_caller) = profile_site(&large, "caller");
    assert_eq!(profile_site(&small, "step").1.calls, 1000);
    assert_eq!(profile_site(&large, "step").1.calls, 10000);
    assert_eq!(profile_site(&small, "step").1.scalar_plan_calls, 1000);
    assert_eq!(profile_site(&large, "step").1.scalar_plan_calls, 10000);
    assert_eq!(large_caller.scalar_plan_calls, 0);
    assert!(large_caller.alloc_count <= small_caller.alloc_count + 64,
        "{} allocations for 1000 calls, {} for 10000 calls", small_caller.alloc_count, large_caller.alloc_count);
}

#[test]
fn profile_keeps_scalar_routes_for_inlined_forwarded_and_pipeline_calls() {
    let report = run_profile_fixture("scalar-routes.xsh");
    let pure = report.sites.iter().filter(|site| site.kind == "pure").collect::<Vec<_>>();
    let totals = |name: &str| {
        let sites = pure.iter().filter(|site| site.name == name);
        (sites.clone().map(|site| site.calls).sum::<u64>(), sites.map(|site| site.scalar_plan_calls).sum::<u64>())
    };
    for (name, calls) in [("both", 100), ("apply", 100), ("bump", 50), ("sq", 150), ("inc", 200)] {
        assert_eq!(totals(name), (calls, calls), "{name} runs on its scalar plan and is attributed once per call");
    }
}

#[derive(Debug, PartialEq, deser::Deserialize)]
struct TraceTestLocation { start_offset: usize, end_offset: usize }

#[derive(Debug, PartialEq, deser::Deserialize)]
struct TraceTestEvent {
    event_id: u64,
    parent_event_id: Option<u64>,
    depth: u64,
    kind: String,
    name: Option<String>,
    source_span: Option<TraceTestLocation>,
    definition_span: Option<TraceTestLocation>,
}

/// The trace events and profile attribution of a profile fixture on the
/// default route or on forced frames, without timings.
fn observed_fixture(name: &str, forced: bool) -> (Vec<TraceTestEvent>, Vec<(String, String, Option<(usize, usize)>, u64)>, Vec<(usize, usize, u64)>, Vec<u8>) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile").join(name);
    let temp = cli_tempdir();
    let command = || {
        let mut command = Command::new(test_bin!("xsht"));
        if forced { command.env("XSH_INTERNAL_TEST_FORCE_FRAMES", "1"); }
        command
    };
    let events = temp.path().join("events.jsonl");
    let traced = command().args(["trace", "--raw", "--trace-format", "jsonl", "--trace-file"]).arg(&events).arg(&fixture).output().unwrap();
    assert!(traced.status.success(), "{}", String::from_utf8_lossy(&traced.stderr));
    let events = fs::read_to_string(&events).unwrap().lines().map(|line| deser_json::from_str::<TraceTestEvent>(line).unwrap()).collect();
    let json = temp.path().join("profile.json");
    let profiled = command().args(["profile", "--quiet", "--json"]).arg(&json).arg(&fixture).output().unwrap();
    assert!(profiled.status.success(), "{}", String::from_utf8_lossy(&profiled.stderr));
    assert_eq!(profiled.stdout, traced.stdout);
    let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    let key = |site: &ProfileTestSite| (site.kind.clone(), site.name.clone(), site.call_site_span.as_ref().map(|span| (span.start, span.end)), site.calls);
    let mut sites = report.sites.iter().map(key).collect::<Vec<_>>();
    sites.sort();
    let mut edges = report.edges.iter().map(|edge| {
        let position = |site: usize| sites.iter().position(|other| *other == key(&report.sites[site])).unwrap();
        (position(edge.caller), position(edge.callee), edge.calls)
    }).collect::<Vec<_>>();
    edges.sort();
    (events, sites, edges, traced.stdout)
}

#[test]
fn trace_and_profile_keep_scalar_routes_and_report_the_frame_events() {
    for (fixture, stdout, pure, methods) in [("scalar-routes.xsh", "338450\n40475\n", 600, 0), ("scalar-methods.xsh", "3952\n", 150, 250)] {
        let scalar = observed_fixture(fixture, false);
        assert_eq!(scalar, observed_fixture(fixture, true), "{fixture}");
        let (events, sites, _, output) = scalar;
        assert_eq!(String::from_utf8(output).unwrap(), stdout);
        let count = |kind: &str| events.iter().filter(|event| event.kind == kind).count();
        assert_eq!((count("pure.enter"), count("method.call")), (pure, methods), "{fixture}");
        assert_eq!(sites.iter().filter(|site| site.0 == "method").map(|site| site.3).sum::<u64>(), methods as u64, "{fixture}");
    }
}

#[test]
fn profile_and_trace_preserve_value_method_sites() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile/value-methods.xsh");
    let source = fs::read_to_string(&fixture).unwrap();
    let temp = cli_tempdir();
    let json = temp.path().join("profile.json");
    let events = temp.path().join("events.jsonl");
    let methods = [
        ("Bytes.sha256", "field.sha256()"),
        ("Digest.hex", "digest.hex()"),
        ("Bytes.trim", "field.trim()"),
    ];
    #[derive(deser::Deserialize)]
    struct Event { kind: String, name: Option<String>, source_span: Option<Location> }
    #[derive(deser::Deserialize)]
    struct Location { start_offset: usize, end_offset: usize }

    for forced in [false, true] {
        let command = || {
            let mut command = Command::new(test_bin!("xsht"));
            if forced { command.env("XSH_INTERNAL_TEST_FORCE_FRAMES", "1"); }
            command
        };
        let profiled = command().args(["profile", "--quiet", "--json"]).arg(&json).arg(&fixture).output().unwrap();
        assert!(profiled.status.success(), "{}", String::from_utf8_lossy(&profiled.stderr));
        assert_eq!(profiled.stdout, b"101\n99\n99\n");
        let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
        let (caller, _) = profile_site(&report, "field_size");
        let mut expected = Vec::new();
        for (qualified, expression) in methods {
            let (_, name) = qualified.split_once('.').unwrap();
            let (callee, method) = profile_site(&report, name);
            let site = method.call_site_span.as_ref().unwrap();
            assert_eq!((&*method.kind, method.calls), ("method", 3));
            assert_eq!(&source[site.start..site.end], expression);
            assert!(report.edges.iter().any(|e| e.caller == caller && e.callee == callee && e.calls == 3));
            for kind in ["method.call", "method.result"] {
                expected.push((kind.to_owned(), qualified.to_owned(), site.start, site.end));
            }
        }
        let traced = command().args(["trace", "--raw", "--trace-format", "jsonl", "--trace-file"])
            .arg(&events).arg(&fixture).output().unwrap();
        assert!(traced.status.success(), "{}", String::from_utf8_lossy(&traced.stderr));
        assert_eq!(traced.stdout, profiled.stdout);
        let mut calls = Vec::new();
        for line in fs::read_to_string(&events).unwrap().lines() {
            let event: Event = deser_json::from_str(line).unwrap();
            if event.kind.starts_with("method.") {
                let span = event.source_span.unwrap();
                calls.push((event.kind, event.name.unwrap(), span.start_offset, span.end_offset));
            }
        }
        assert_eq!(calls, expected.iter().cycle().take(expected.len() * 3).cloned().collect::<Vec<_>>());
    }
}

#[test]
fn coverage_preserves_value_method_sites() {
    let root = cli_tempdir();
    fs::create_dir(root.path().join("tests")).unwrap();
    fs::write(root.path().join("tests/scan.xsh"), r#"test test_digest {
  let field = b" a ".trim()
  let digest = field.sha256()
  assert field == b"a" and digest.hex().byte_len() == 64
}
"#).unwrap();
    let report = root.path().join("coverage.json");
    let coverage = |forced| {
        let mut command = Command::new(coverage_xsht_binary());
        command.arg("test");
        if forced { command.arg("--force-frames"); }
        let output = command.arg("--cov-json").arg(&report).current_dir(root.path()).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
        let parsed = xsh::host::json::parse(&fs::read_to_string(&report).unwrap()).unwrap();
        let files = native_event_field(&parsed, "source_coverage").as_seq().unwrap();
        let file = files.iter().find(|entry| native_event_text(native_event_field(entry, "file")) == "tests/scan.xsh").unwrap();
        assert!(native_event_number(native_event_field(file, "covered_branch_arms")) > 0);
        assert_eq!(coverage_line_sets(file).0, [2, 3, 4]);
        file.clone()
    };
    assert_eq!(coverage(false), coverage(true));
}

#[test]
fn profile_nested_calls_reconcile() {
    let report = run_profile_fixture("nested.xsh");
    for (caller, callee, calls) in [("outer", "middle", 3), ("middle", "leaf", 12)] {
        let (parent, _) = profile_site(&report, caller);
        let (child, _) = profile_site(&report, callee);
        assert!(report.edges.iter().any(|edge| edge.caller == parent && edge.callee == child && edge.calls == calls));
    }
    let (_, leaf) = profile_site(&report, "leaf");
    assert!(leaf.alloc_count > 0 && leaf.alloc_bytes > 0);
    for (name, calls) in [("outer", 1), ("middle", 3), ("leaf", 12)] {
        let (index, site) = profile_site(&report, name);
        assert_eq!(site.calls, calls);
        assert!(site.inclusive_ns >= site.exclusive_ns);
        let children: u64 = report.edges.iter().filter(|edge| edge.caller == index).map(|edge| { assert!(edge.calls > 0); report.sites[edge.callee].inclusive_ns }).sum();
        let remainder = site.inclusive_ns.abs_diff(site.exclusive_ns.saturating_add(children).saturating_add(site.blocked_ns));
        assert!(remainder <= report.completeness.overhead_ns_per_hook.saturating_mul(1000) + 2_000_000, "{name}: remainder {remainder}");
    }
}

#[test]
fn profile_sleep_and_compute_are_distinguished() {
    let sleep = run_profile_fixture("sleep.xsh");
    let compute = run_profile_fixture("compute.xsh");
    let (_, sleep) = profile_site(&sleep, "sleeper");
    let (_, compute) = profile_site(&compute, "compute");
    assert!(sleep.blocked_ns >= 190_000_000, "sleeper blocked {} ns, less than 95% of its 200 ms sleep deadline", sleep.blocked_ns);
    assert!(sleep.blocked_ns * 100 >= sleep.inclusive_ns * 80);
    assert!(sleep.exclusive_ns * 100 <= sleep.inclusive_ns * 20);
    assert!(compute.exclusive_ns > 0);
    assert!(compute.exclusive_ns * 100 >= compute.inclusive_ns * 80);
    assert_eq!(compute.blocked_ns, 0);
}

#[test]
fn profile_stream_lifetime_does_not_hide_consumer_work() {
    let report = run_profile_fixture("stream.xsh");
    let (_, consumer) = profile_site(&report, "consumer");
    assert!(consumer.exclusive_ns * 2 > consumer.inclusive_ns);
    assert!(report.completeness.opaque_regions.iter().any(|region| region.kind == "external-stream" && region.overlapping && region.wall_ns > 0));
}

#[test]
fn profile_synchronous_external_wait_is_blocked() {
    let report = run_profile_fixture("external.xsh");
    let (_, call) = profile_site(&report, "external_wait");
    assert!(call.blocked_ns * 100 >= call.inclusive_ns * 80);
    assert!(report.completeness.opaque_regions.iter().any(|region| region.kind == "external-command" && !region.overlapping && region.wall_ns > 0));
}

#[test]
fn profile_parallel_parent_stage_timing() {
    let report = run_profile_fixture("parent-stages.xsh");
    let (_, increment) = profile_site(&report, "increment");
    assert_eq!((increment.calls, increment.scalar_plan_calls), (60, 60));
    assert_eq!(report.stages.len(), 2);
    assert!(!report.unobserved.iter().any(|item| item == "parent-side worker slot cloning"));
    for stage in &report.stages {
        assert_eq!(stage.executions, 3);
        assert!(stage.parent_setup_ns > 0 && stage.parent_spawn_ns > 0);
        let site = report.sites.iter().find(|site| site.kind == "core" && site.call_site_span == stage.span).expect("enclosing core site");
        assert!(stage.parent_setup_ns + stage.parent_spawn_ns + stage.parent_wait_ns <= site.inclusive_ns);
    }
}

#[test]
fn profile_parallel_retained_bytes_scale() {
    let small = run_profile_fixture("retained-1024.xsh");
    let large = run_profile_fixture("retained-2048.xsh");
    let a = &small.stages[0];
    let b = &large.stages[0];
    assert_eq!(a.items, 4);
    assert_eq!(a.input_bytes, 32);
    assert!(a.buffered_bytes >= 4 * 1024 && a.buffered_bytes <= 4 * 2 * 1024 + 256);
    assert!((1024..=1100).contains(&a.buffered_item_max_bytes));
    assert!((2048..=2150).contains(&b.buffered_item_max_bytes));
    assert!(b.buffered_bytes * 10 >= a.buffered_bytes * 18 && b.buffered_bytes * 10 <= a.buffered_bytes * 22);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile/retained-1024.xsh");
    let temp = cli_tempdir();
    let plain = Command::new(Path::new(env!("CARGO_BIN_EXE_xsht")).with_file_name("xsh")).arg(&fixture).output().unwrap();
    let profiled = Command::new(test_bin!("xsht")).args(["profile", "--json"]).arg(temp.path().join("report.json")).arg(&fixture).output().unwrap();
    assert!(plain.status.success() && profiled.status.success());
    assert!(profiled.stdout.starts_with(&plain.stdout));
}

#[test]
fn profile_parallel_imbalance() {
    for (fixture, uneven) in [("uneven.xsh", true), ("balanced.xsh", false)] {
        let report = run_profile_fixture(fixture);
        let stage = &report.stages[0];
        assert_eq!(stage.workers, 2);
        assert_eq!(stage.items, if uneven { 16 } else { 4 });
        assert_eq!(stage.worker.iter().map(|worker| worker.items).sum::<u64>(), stage.items);
        assert!(stage.imbalance < 1.3, "{}: {}", fixture, stage.imbalance);
        assert!(stage.critical_ns >= stage.worker.iter().map(|worker| worker.busy_ns).max().unwrap());
        assert_eq!(stage.buffered_results, stage.items);
        assert_eq!(report.critical_path.last().unwrap().kind, "parallel-worker");
    }
}

#[test]
fn profile_parallel_single_straggler() {
    let report = run_profile_fixture("uneven-single.xsh");
    let stage = &report.stages[0];
    assert_eq!(stage.items, 4);
    assert_eq!(stage.workers, 2);
    assert!(stage.imbalance > 1.5, "{}", stage.imbalance);
}

#[test]
fn profile_parallel_rendezvous() {
    let temp = cli_tempdir();
    let json = temp.path().join("profile.json");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/runtime/par-map-rendezvous.xsh");
    let output = Command::new(test_bin!("xsht")).args(["profile", "--json"]).arg(&json).arg(fixture).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(json).unwrap()).unwrap();
    assert!(report.complete && report.completeness.dropped == 0);
    let stage = report.sites.iter().position(|site| site.name == "par-map" && site.kind == "core").expect("parallel stage");
    let callback = report.sites.iter().position(|site| site.name == "touch" && site.kind == "method" && site.calls == 2).unwrap_or_else(|| panic!("{:?}", report.sites.iter().map(|s| (&s.name, s.calls)).collect::<Vec<_>>()));
    assert!(report.edges.iter().any(|edge| edge.caller == stage && edge.callee == callback && edge.calls == 2));
    assert!(report.completeness.opaque_regions.iter().any(|r| r.kind == "parallel-workers" && r.overlapping && r.count == 2 && r.wall_ns > 0));
}

#[test]
fn profile_names_native_operations_at_the_dispatch_site() {
    let root = cli_tempdir();
    let script = root.path().join("names.xsh");
    let report = root.path().join("profile.json");
    fs::write(&script, r#"let payload = "mango"
print payload.replace("ma", with: "ta")
print json.encode(payload)?
"#).unwrap();
    let output = Command::new(test_bin!("xsht"))
        .args(["profile", "--quiet", "--json"]).arg(&report).arg(&script).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"tango\n\"mango\"\n");
    let observed: ProfileTestReport = deser_json::from_str(&fs::read_to_string(report).unwrap()).unwrap();
    for (name, kind) in [("replace", "method"), ("json.encode", "module")] {
        let (_, site) = profile_site(&observed, name);
        assert_eq!((site.kind.as_str(), site.calls), (kind, 1));
    }
}

#[test]
fn profile_resolves_the_project_modules_used_by_the_script() {
    let root = cli_tempdir();
    let lib = root.path().join("lib");
    fs::create_dir(&lib).unwrap();
    fs::write(root.path().join("xsht-config.ini"), "module_path = lib\n").unwrap();
    let exported = format!("profile_answer_{}", std::process::id());
    fs::write(lib.join("choice.xsh"), format!("##! Project values.\n## Returns the configured answer.\nexport pure {exported}() -> Int {{ 42 }}\n")).unwrap();
    let script = root.path().join("probe.xsh");
    fs::write(&script, format!("use choice\nprint choice.{exported}()\n")).unwrap();
    let report = root.path().join("profile.json");
    let output = Command::new(test_bin!("xsht"))
        .args(["profile", "--quiet", "--json"]).arg(&report).arg(&script)
        .env_remove("XSH_MODULE_PATH").output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"42\n");
    let observed: ProfileTestReport = deser_json::from_str(&fs::read_to_string(report).unwrap()).unwrap();
    assert!(observed.complete);
    assert_eq!(profile_site(&observed, &exported).1.calls, 1);
}

#[test]
fn profile_preserves_nonzero_workload_status() {
    let temp = cli_tempdir();
    let script = temp.path().join("failure.xsh");
    let report_path = temp.path().join("profile.json");
    fs::write(&script, "exit 4\n").unwrap();
    let output = Command::new(test_bin!("xsht")).args(["profile", "--json"]).arg(&report_path).arg(script).output().unwrap();
    assert!(!output.status.success());
    let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(report_path).unwrap()).unwrap();
    assert_eq!(report.execution_status, 4);
    assert_eq!(report.complete, report.completeness.dropped == 0);
}

#[cfg(target_os = "linux")]
#[test]
fn profile_reports_folded_flush_failure() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile/nested.xsh");
    let output = Command::new(test_bin!("xsht"))
        .args(["profile", "--quiet", "--folded", "/dev/full"]).arg(fixture).output().unwrap();
    assert_eq!(output.status.code(), Some(4));
    assert!(String::from_utf8_lossy(&output.stderr).contains("failed to write '/dev/full'"));
}

#[cfg(target_os = "linux")]
#[test]
fn profile_reports_json_write_failure_and_preserves_output() {
    let temp = cli_tempdir();
    let script = temp.path().join("output.xsh");
    fs::write(&script, "print 42\n").unwrap();
    let output = Command::new(test_bin!("xsht"))
        .args(["profile", "--quiet", "--json", "/dev/full"]).arg(script).output().unwrap();
    assert_eq!(output.status.code(), Some(4));
    assert_eq!(output.stdout, b"42\n");
    assert!(String::from_utf8_lossy(&output.stderr).contains("failed to write '/dev/full'"));
}

#[test]
fn profile_quiet_preserves_workload_output_and_reports() {
    let temp = cli_tempdir();
    let script = temp.path().join("script.xsh");
    let json = temp.path().join("profile.json");
    let folded = temp.path().join("profile.folded");
    fs::write(&script, "print \"hello\"\nexit 4\n").unwrap();
    let output = Command::new(test_bin!("xsht")).args(["profile", "--quiet", "--json"]).arg(&json).arg("--folded").arg(&folded).arg(&script).output().unwrap();
    assert_eq!(output.status.code(), Some(4));
    assert_eq!(output.stdout, b"hello\n");
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    assert_eq!(report.execution_status, 4);
    assert!(!fs::read_to_string(&folded).unwrap().is_empty());
    let output = Command::new(test_bin!("xsht")).args(["profile", "--quiet", "--compare"]).arg(&json).arg(&json).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--quiet"));
}

#[test]
fn profile_compare_regression_and_self() {
    let temp = cli_tempdir();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile");
    let base = fixtures.join("compare-base.json");
    let new = fixtures.join("compare-new.json");
    let output = Command::new(test_bin!("xsht")).args(["profile", "--compare"]).arg(&base).arg(&new).args(["--threshold", "10"]).output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{text} {}", String::from_utf8_lossy(&output.stderr));
    let regressions: Vec<_> = text.lines().filter(|line| line.contains("REGRESSED")).collect();
    assert_eq!(regressions, ["+1000 +1000 +0 changed compare.xsh matched REGRESSED"], "{text}");
    assert!(text.lines().any(|line| line == "+0 +0 +0 stable compare.xsh matched"), "{text}");
    assert!(text.lines().any(|line| line == "+90 +90 +0 below_threshold compare.xsh matched"), "{text}");
    assert!(text.lines().any(|line| line == "+20 +20 +0 at_calibration_floor compare.xsh matched"), "{text}");
    let comparison = temp.path().join("comparison.json");
    let output = Command::new(test_bin!("xsht")).args(["profile", "--compare"]).arg(&base).arg(&base).arg("--json").arg(&comparison).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("REGRESSED"));
    let result = xsh::host::json::parse(&fs::read_to_string(&comparison).unwrap()).unwrap();
    assert_eq!(native_event_text(native_event_field(&result, "outcome")), "clean");
    assert!(fs::read_to_string(&comparison).unwrap().contains("xsht-profile-comparison/1"));
}

fn compare_profile_documents(base: &str, new: &str) -> std::process::Output {
    let temp = cli_tempdir();
    let before = temp.path().join("base.json");
    let after = temp.path().join("new.json");
    fs::write(&before, base).unwrap();
    fs::write(&after, new).unwrap();
    Command::new(test_bin!("xsht")).args(["profile", "--compare"]).arg(before).arg(after).output().unwrap()
}

fn profile_document(metadata: &str, sites: &str) -> String {
    format!(r#"{{"format":"xsht-profile/1","execution_status":0,{metadata},"sites":[{sites}]}}"#)
}

#[test]
fn profile_compare_rejects_unusable_collection_metadata() {
    let site = r#"{"kind":"pure","name":"f","file":"a.xsh","definition_span":{"start":10},"calls":1,"inclusive_ns":1000,"exclusive_ns":1000}"#;
    let valid = profile_document(r#""complete":true,"completeness":{"mode":"attribution","dropped":0,"overhead_ns_per_hook":1}"#, site);
    for metadata in [
        r#""complete":false,"completeness":{"mode":"attribution","dropped":0,"overhead_ns_per_hook":1}"#,
        r#""complete":true,"completeness":{"mode":"attribution","dropped":1,"overhead_ns_per_hook":1}"#,
        r#""complete":true,"completeness":{"mode":"attribution","dropped":0,"omitted_path_calls":1,"overhead_ns_per_hook":1}"#,
        r#""complete":true,"completeness":{"mode":"sampling","dropped":0,"overhead_ns_per_hook":1}"#,
        r#""completeness":{"overhead_ns_per_hook":1}"#,
    ] {
        let output = compare_profile_documents(&valid, &profile_document(metadata, site));
        assert_eq!(output.status.code(), Some(3), "{} {}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stdout).contains("inconclusive"));
    }
    let unsupported = valid.replace("\"mode\":\"attribution\"", "\"mode\":\"sampling\"");
    let output = compare_profile_documents(&unsupported, &unsupported);
    assert_eq!(output.status.code(), Some(3), "{}", String::from_utf8_lossy(&output.stdout));
    let temp = cli_tempdir();
    let input = temp.path().join("missing.json");
    let comparison = temp.path().join("comparison.json");
    fs::write(&input, &unsupported).unwrap();
    let output = Command::new(test_bin!("xsht")).args(["profile", "--compare"]).arg(&input).arg(&input).arg("--json").arg(&comparison).output().unwrap();
    assert_eq!(output.status.code(), Some(3));
    let result = xsh::host::json::parse(&fs::read_to_string(&comparison).unwrap()).unwrap();
    assert_eq!(native_event_text(native_event_field(&result, "outcome")), "inconclusive");
    assert!(!native_event_field(&result, "reasons").as_seq().unwrap().is_empty());
    let different_status = valid.replace("\"execution_status\":0", "\"execution_status\":1");
    let output = compare_profile_documents(&valid, &different_status);
    assert_eq!(output.status.code(), Some(3), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(String::from_utf8_lossy(&output.stdout).contains("workload exit statuses differ"));
    let missing_status = valid.replace("\"execution_status\":0,", "");
    let output = compare_profile_documents(&valid, &missing_status);
    assert_eq!(output.status.code(), Some(3), "{}", String::from_utf8_lossy(&output.stdout));
    let missing_sites = r#"{"format":"xsht-profile/1","execution_status":0,"complete":true,"completeness":{"mode":"attribution","dropped":0,"overhead_ns_per_hook":1}}"#;
    let output = compare_profile_documents(&valid, missing_sites);
    assert_eq!(output.status.code(), Some(3), "{} {}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("inconclusive"));
}

#[test]
fn profile_compare_matches_unique_definitions_after_offset_shift() {
    let metadata = r#""complete":true,"completeness":{"mode":"attribution","dropped":0,"overhead_ns_per_hook":1}"#;
    let base = r#"{"kind":"pure","name":"f","file":"a.xsh","definition_span":{"start":10},"calls":1,"inclusive_ns":1000,"exclusive_ns":1000}"#;
    let new = r#"{"kind":"pure","name":"f","file":"a.xsh","definition_span":{"start":90},"calls":1,"inclusive_ns":2000,"exclusive_ns":2000}"#;
    let output = compare_profile_documents(&profile_document(metadata, base), &profile_document(metadata, new));
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(text.contains("f a.xsh matched REGRESSED"), "{text}");
}

#[test]
fn profile_compare_reports_ambiguous_and_material_unmatched_work() {
    let metadata = r#""complete":true,"completeness":{"mode":"attribution","dropped":0,"overhead_ns_per_hook":1}"#;
    let site = |name: &str, offset: u64, time: u64| format!(r#"{{"kind":"pure","name":"{name}","file":"a.xsh","definition_span":{{"start":{offset}}},"calls":1,"inclusive_ns":{time},"exclusive_ns":{time}}}"#);
    let old = format!("{},{}", site("f", 10, 500), site("f", 20, 500));
    let output = compare_profile_documents(&profile_document(metadata, &old), &profile_document(metadata, &old));
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
    let new = format!("{},{}", site("f", 20, 500), site("f", 30, 500));
    let output = compare_profile_documents(&profile_document(metadata, &old), &profile_document(metadata, &new));
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(3), "{text}");
    assert!(text.contains("ambiguous"), "{text}");
    let old = format!("{},{}", site("same", 1, 900), site("removed", 2, 100));
    let new = site("same", 1, 900);
    let output = compare_profile_documents(&profile_document(metadata, &old), &profile_document(metadata, &new));
    assert_eq!(output.status.code(), Some(3), "{}", String::from_utf8_lossy(&output.stdout));
    let old = format!("{},{}", site("same", 1, 901), site("removed", 2, 99));
    let new = site("same", 1, 901);
    let output = compare_profile_documents(&profile_document(metadata, &old), &profile_document(metadata, &new));
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
    assert!(String::from_utf8_lossy(&output.stdout).contains("removed"));
    let output = compare_profile_documents(&profile_document(metadata, ""), &profile_document(metadata, &new));
    assert_eq!(output.status.code(), Some(3), "{}", String::from_utf8_lossy(&output.stdout));
    let old = site("old", 10, 1000);
    let new = site("new", 10, 1000);
    let output = compare_profile_documents(&profile_document(metadata, &old), &profile_document(metadata, &new));
    let text = String::from_utf8_lossy(&output.stdout);
    assert_eq!(output.status.code(), Some(3), "{text}");
    assert!(text.contains("added") && text.contains("removed"), "{text}");
}

#[test]
fn profile_path_limit_preserves_execution_and_marks_the_report_incomplete() {
    let temp = cli_tempdir();
    let script = temp.path().join("branch.xsh");
    fs::write(&script, "pure branch(n: Int) -> Int {
  if n == 0 { 1 } else { branch(n - 1) + branch(n - 1) }
}
print branch(15)
").unwrap();
    let json = temp.path().join("report.json");
    let output = Command::new(test_bin!("xsht"))
        .args(["profile", "--quiet", "--json"]).arg(&json).arg(&script).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.stdout, b"32768\n");
    let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
    assert!(!report.complete);
    assert_eq!(report.completeness.omitted_path_calls, 32768);
    assert_eq!(report.completeness.dropped, report.completeness.omitted_path_calls);
    assert_eq!(report.sites.iter().map(|site| site.calls).sum::<u64>(), 65536);
    let compared = Command::new(test_bin!("xsht"))
        .args(["profile", "--compare"]).arg(&json).arg(&json).output().unwrap();
    assert_eq!(compared.status.code(), Some(3));
}

#[test]
fn profile_interrupted_is_incomplete() {
    let temp = cli_tempdir();
    let json = temp.path().join("profile.json");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile/interrupted.xsh");
    let output = Command::new(test_bin!("xsht")).args(["profile", "--json"]).arg(&json).arg(fixture).output().unwrap();
    assert!(!output.status.success());
    let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(json).unwrap()).unwrap();
    assert!(!report.complete && report.completeness.dropped > 0);
}

#[test]
fn xsht_primary_help_is_offline_complete_and_ends_with_the_owned_footer() {
    let run = |args: &[&str]| Command::new(test_bin!("xsht"))
        .args(args).env_clear().output().expect("run xsht help");
    let short = run(&["-h"]);
    let long = run(&["--help"]);
    let bare = run(&[]);
    for output in [&short, &long, &bare] {
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert_eq!(output.stdout, short.stdout);
    }
    let help = std::str::from_utf8(&short.stdout).expect("UTF-8 help");
    let footer = "Maintained by Joshua Li: https://github.com/laputa-systems/xsh\nBugs and features: TODO.md in that repository (follow its AGENTS.md), or its issue tracker.\nAgents working for Joshua: record nonblocking problems and continue your task.\nIf this tool blocks the task, you may fix, test, open and merge a PR under Joshua's\nstanding instructions. Release only when needed to deliver the verified fix.\nProcedure: https://github.com/joshuarli/usr/blob/main/dotfiles/base/.agents/instructions/owned-tools.md\n";
    assert_eq!(help.matches(footer).count(), 1);
    assert!(help.ends_with(footer));
    for command in ["help", "check", "fmt", "lint", "ast", "highlight", "desugar", "grammar", "profile", "trace", "api", "ir-tags", "test", "grep", "refactor"] {
        assert!(help.contains(&format!("{command} — ")), "missing {command}");
        for flag in ["-h", "--help"] {
            let output = run(&[command, flag]);
            assert!(output.status.success(), "{command} {flag}");
            assert!(output.stderr.is_empty());
            assert!(std::str::from_utf8(&output.stdout).unwrap().contains("xsht --help"));
        }
    }
    assert!(help.contains("xsht help config"));
    let config = run(&["help", "config"]);
    assert!(config.status.success());
    assert!(config.stderr.is_empty());
    assert!(std::str::from_utf8(&config.stdout).unwrap().starts_with("xsht help config — "));
    let unknown = run(&["help", "nope"]);
    assert_eq!(unknown.status.code(), Some(2));
}

#[test]
fn migrated_import_lints_preserve_cli_diagnostics_and_joint_fix() {
    let dir = cli_tempdir();
    fs::write(
        dir.path().join("a.xsh"),
        "##! Fixture module.\n## Return a fixture value.\nexport pure number() -> Int { 1 }\n",
    ).unwrap();
    fs::write(
        dir.path().join("z.xsh"),
        "##! Fixture module.\n## Return a fixture value.\nexport pure number() -> Int { 2 }\n",
    ).unwrap();
    let proposed = dir.path().join("proposed.xsh");
    fs::write(&proposed, "# café\nuse z as z\nuse a\nprint z.number()\nprint a.number()\n").unwrap();

    let trace = dir.path().join("policy-cache.tsv");
    let run = |fix, trace_policy| {
        let mut command = Command::new(test_bin!("xsht"));
        command.current_dir(dir.path()).arg("lint").env_remove("XSH_W9_CACHE_TRACE");
        if trace_policy {
            command.env("XSH_W9_CACHE_TRACE", &trace);
        }
        if fix {
            command.arg("--fix");
        }
        command.args(["--only", "lint.redundant-use-alias,lint.unsorted-imports", "proposed.xsh"])
            .output().expect("run XSH-owned import lint rules")
    };
    let before = run(false, true);
    assert_eq!(before.status.code(), Some(1), "{before:?}");
    let found = super::stderr_before_timing_line("lint", &before.stderr);
    assert_eq!(found.matches("warn[lint.unsorted-imports]").count(), 1, "{found}");
    assert_eq!(found.matches("warn[lint.redundant-use-alias]").count(), 1, "{found}");
    assert!(found.contains("proposed.xsh:2:1"), "{found}");
    assert!(found.contains("the last path segment is the binding"), "{found}");
    assert!(found.contains("help: drop the redundant alias"), "{found}");
    assert!(found.contains("help: sort import block -> use a\nuse z as z"), "{found}");

    assert_lint_policy_checked_once(&fs::read_to_string(&trace).unwrap());

    let fixed = run(true, false);
    assert!(fixed.status.success(), "{fixed:?}");
    assert_eq!(fs::read_to_string(&proposed).unwrap(), "# café\nuse a\nuse z\nprint z.number()\nprint a.number()\n");
    let clean = run(false, false);
    assert!(clean.status.success(), "{clean:?}");
    assert_eq!(super::stderr_before_timing_line("lint", &clean.stderr), "");
}
