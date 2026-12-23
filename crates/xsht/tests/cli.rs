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
fn test_runner_gives_scripts_the_default_quit_disposition() {
    let root = TempDir::new().expect("temporary disposition fixture");
    fs::create_dir(root.path().join("tests")).expect("create test root");
    fs::write(
        root.path().join("tests/quit.xsh"),
        r#"test hooks_quit { |ctx|
  let output = test.run_script(ctx, """on QUIT [process] { exit 9 }
run sh -c r"kill -QUIT $PPID; exec sleep 2"
""")?
  assert output.status == 9
}
"#,
    )
    .expect("write disposition fixture");
    let output = Command::new("sh")
        .args(["-c", "trap '' QUIT; exec \"$0\" test", test_bin!("xsht")])
        .current_dir(root.path())
        .output()
        .expect("run xsht test with SIGQUIT ignored");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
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

#[test]
fn checker_required_effects_differ_with_same_effective_interface() {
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
struct ProfileTestStage { span: Option<ProfileTestLocation>, executions: u64, parent_setup_ns: u64, parent_spawn_ns: u64, parent_wait_ns: u64, items: u64, workers: u64, worker: Vec<ProfileTestWorker>, critical_ns: u64, imbalance: f64, buffered_results: u64 }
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
struct ProfileTestOpaque { kind: String, overlapping: bool, wall_ns: u64 }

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
    assert_eq!(report.execution_status, 0);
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
fn trace_unwinds_nested_scalar_calls_after_attributing_failure() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/profile/scalar-unwind.xsh");
    let source = fs::read_to_string(&fixture).unwrap();
    let temp = cli_tempdir();
    let expected_diagnostic = |route, divisor| match (route, divisor) {
        ("pipeline", "0") => "stream stage `map` item 1 failed: division by zero",
        ("deadline", "0") => "division by zero",
        ("expired", _) => "the block did not finish within 0s",
        _ => "",
    };

    for (route, divisor, calls) in [
        ("pipeline", "0", 2), ("pipeline", "1", 2),
        ("deadline", "0", 1), ("deadline", "1", 1), ("expired", "0", 0),
    ] {
        let status = if divisor == "0" { 3 } else { 0 };
        let stdout: &[u8] = if status == 0 { b"8\n" } else { b"" };
        let observe = |forced| {
            let command = || {
                let mut command = Command::new(test_bin!("xsht"));
                command.env_remove("XSH_INTERNAL_TEST_FORCE_FRAMES");
                if forced { command.env("XSH_INTERNAL_TEST_FORCE_FRAMES", "1"); }
                command
            };
            let events_path = temp.path().join("scalar-unwind.jsonl");
            let traced = command().args(["trace", "--raw", "--trace-format", "jsonl", "--trace-file"])
                .arg(&events_path).arg(&fixture).args([route, divisor]).output().unwrap();
            assert_eq!(traced.status.code(), Some(status), "{route}/{divisor}: {:?}", traced.stderr);
            assert_eq!(traced.stdout, stdout);
            let stderr = String::from_utf8(traced.stderr).unwrap();
            if status == 0 {
                assert!(stderr.is_empty(), "{route}/{divisor}: {stderr}");
            } else {
                assert!(stderr.contains(expected_diagnostic(route, divisor)), "{route}/{divisor}: {stderr}");
            }
            let events: Vec<TraceTestEvent> = fs::read_to_string(&events_path).unwrap().lines()
                .map(|line| deser_json::from_str(line).unwrap()).collect();

            let json = temp.path().join("scalar-unwind-profile.json");
            let profiled = command().args(["profile", "--quiet", "--json"])
                .arg(&json).arg(&fixture).args([route, divisor]).output().unwrap();
            assert_eq!(profiled.status.code(), Some(status));
            assert_eq!(profiled.stdout, stdout);
            assert_eq!(profiled.stderr, stderr.as_bytes());
            let report: ProfileTestReport = deser_json::from_str(&fs::read_to_string(&json).unwrap()).unwrap();
            for name in ["outer", "middle", "leaf"] {
                let sites = report.sites.iter().filter(|site| site.kind == "pure" && site.name == name);
                assert_eq!(sites.clone().map(|site| site.calls).sum::<u64>(), calls);
                assert_eq!(sites.map(|site| site.scalar_plan_calls).sum::<u64>(), if forced { 0 } else { calls });
            }
            (events, stderr)
        };
        let normal = observe(false);
        assert_eq!(normal, observe(true), "{route}/{divisor}");
        let (events, _) = normal;
        let count = |kind: &str| events.iter().filter(|event| event.kind == kind).count();
        assert_eq!(count("pure.enter"), 3 * calls as usize);
        assert_eq!(count("pure.exit"), 3 * calls as usize);
        let item_errors = events.iter().filter(|event| event.kind == "stream.item.error").collect::<Vec<_>>();
        assert_eq!(item_errors.len(), usize::from(route == "pipeline" && divisor == "0"));
        if calls > 0 && divisor == "0" {
            let leaf = events.iter().rfind(|event| event.kind == "pure.enter" && event.name.as_deref() == Some("leaf")).unwrap();
            let exit = events.iter().find(|event| event.kind == "pure.exit" && event.parent_event_id == Some(leaf.event_id)).unwrap();
            assert_eq!(exit.definition_span, leaf.definition_span);
            let definition = exit.definition_span.as_ref().unwrap();
            assert_eq!(&source[definition.start_offset..definition.end_offset], "pure leaf(n: Int) -> Int { 5 / n }");
            if let Some(error) = item_errors.first() {
                assert_eq!(error.parent_event_id, Some(leaf.event_id));
                assert_eq!(error.depth, leaf.depth + 1);
                assert!(error.event_id < exit.event_id);
                let span = error.source_span.as_ref().unwrap();
                assert_eq!(&source[span.start_offset..span.end_offset], "5 / n");
            }
        }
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
    let sleep_report = run_profile_fixture("sleep.xsh");
    let compute = run_profile_fixture("compute.xsh");
    let (_, sleep) = profile_site(&sleep_report, "sleeper");
    let (_, compute) = profile_site(&compute, "compute");
    // The fixture checks the deadline. Between host waits, polling and
    // scheduling can consume part of it without being observed blocking.
    let observed_wait_ns: u64 = sleep_report.completeness.opaque_regions.iter()
        .filter(|region| region.kind == "sleep" && !region.overlapping)
        .map(|region| region.wall_ns)
        .sum();
    assert!(observed_wait_ns > 0, "no nonoverlapping sleep was observed");
    assert_eq!(sleep.blocked_ns, observed_wait_ns, "attribute exactly the observed sleep waits");
    assert!(sleep.blocked_ns * 100 >= sleep.inclusive_ns * 80);
    assert!(sleep.exclusive_ns * 100 <= sleep.inclusive_ns * 20);
    assert!(compute.exclusive_ns > 0);
    assert!(compute.exclusive_ns * 100 >= compute.inclusive_ns * 80);
    assert_eq!(compute.blocked_ns, 0);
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
fn profile_parallel_imbalance() {
    for (fixture, uneven) in [("uneven.xsh", true), ("balanced.xsh", false)] {
        let report = run_profile_fixture(fixture);
        let stage = &report.stages[0];
        assert_eq!(stage.workers, 2);
        assert_eq!(stage.items, if uneven { 16 } else { 40 });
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

#[cfg(target_os = "linux")]
mod isolated_file_acceptance {
    use super::{
        native_event_field, native_event_number, native_event_text, reconciled_native_events,
    };
    use rustix::process::{self, Pid, PidfdFlags, Signal};
    use std::fs;
    use std::os::fd::{AsRawFd, OwnedFd};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, ExitStatus, Output, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;
    use xsh::host::json::{self, Value};

    const FIRST: &str = "tests/abort.xsh::a_previous_pass";
    const ABORT: &str = "tests/abort.xsh::b_owned_evaluator";
    const PENDING: &str = "tests/abort.xsh::z_pending";
    const PEER: &str = "tests/peer::second\nline.xsh::unrelated_peer";

    fn fixture() -> TempDir {
        let root = tempfile::Builder::new().prefix("xsht-i-").tempdir().unwrap();
        fs::create_dir(root.path().join("tests")).unwrap();
        fs::create_dir(root.path().join("workers")).unwrap();
        root
    }

    fn command(root: &Path, events: &Path, ids: &[&str], isolate: bool) -> Command {
        let mut cmd = Command::new(test_bin!("xsht"));
        cmd.current_dir(root).env("TMPDIR", root.join("workers"))
            .args(["test", "--jobs", "2", "--timeout", "25s", "--events-jsonl"]).arg(events);
        if isolate { cmd.arg("--isolate-files"); }
        for id in ids { cmd.args(["--exact-id", id]); }
        cmd
    }

    fn linux_capability() -> Result<(), &'static str> {
        fs::read_to_string("/proc/thread-self/children").map(drop).map_err(|_| "procfs child metadata")
    }

    fn report_unavailable_positive_case(fixture: &str, missing: &str) {
        // Rust CI must exercise the positive owned-process path; its test
        // harness can hide stderr from an otherwise successful refusal.
        let message = format!("{fixture} NOT EXECUTED: this Linux host lacks {missing}");
        assert_ne!(
            std::env::var_os("XSH_CI_TEST_PART").as_deref(),
            Some(std::ffi::OsStr::new("rust")),
            "{message}; Rust CI requires the positive isolation receipt",
        );
        eprintln!("{message}");
    }

    fn rows(path: &Path) -> Vec<Value> {
        let contents = match fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => panic!("cannot read fixture's public events: {error}"),
        };
        contents.split_inclusive('\n').filter(|line| line.ends_with('\n'))
            .map(|line| json::parse(line).unwrap()).collect()
    }

    fn assert_exit(output: &Output, status: i32) {
        assert_eq!(output.status.code(), Some(status), "stdout: {}\nstderr: {}",
            String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    }

    fn no_admission(root: &Path, events: &Path, ids: &[&str], missing: &str) {
        let output = command(root, events, ids, true).output().unwrap();
        assert_exit(&output, 2);
        assert!(String::from_utf8_lossy(&output.stderr).contains(missing));
        let (results, summary) = reconciled_native_events(events, 2);
        assert!(ids.iter().all(|id| results[*id] == "not_executed"));
        assert!(!rows(events).iter().any(|row| row.get("event").and_then(|v| v.as_str()) == Some("case_started")));
        assert_eq!(native_event_text(native_event_field(native_event_field(&summary, "reason"), "kind")), "runner_failure");
        assert!(fs::read_dir(root.join("workers")).unwrap().next().is_none());
    }

    #[test]
    fn isolated_files_match_default_exact_outcomes_or_refuse_before_admission() {
        let root = fixture();
        fs::write(root.path().join("tests/ordinary.xsh"), r#"test pass { assert true }
test ordinary_skip { test.skip("known fixture skip") }
test ordinary_failure { assert false, "known fixture failure" }
test ordinary_timeout { |ctx| test.timeout(ctx, 40ms); time.sleep(2s) }
"#).unwrap();
        fs::write(root.path().join("tests/extra.xsh"), "test peer { assert true }\n").unwrap();
        let pass = "tests/ordinary.xsh::pass";
        let peer = "tests/extra.xsh::peer";
        let cases = [
            ([pass, peer], 0, "passed"),
            (["tests/ordinary.xsh::ordinary_skip", peer], 2, "skipped"),
            (["tests/ordinary.xsh::ordinary_failure", peer], 1, "failed"),
            (["tests/ordinary.xsh::ordinary_timeout", peer], 1, "timed_out"),
        ];
        let capability = linux_capability();
        for (index, (ids, status, result)) in cases.into_iter().enumerate() {
            let default_events = root.path().join(format!("default-{index}.jsonl"));
            let output = command(root.path(), &default_events, &ids, false).output().unwrap();
            assert_exit(&output, status);
            let (ordinary, _) = reconciled_native_events(&default_events, status as u64);
            assert_eq!(ordinary[ids[0]], result);
            assert_eq!(ordinary[ids[1]], "passed");
            let isolated_events = root.path().join(format!("isolated-{index}.jsonl"));
            match capability {
                Err(missing) => no_admission(root.path(), &isolated_events, &ids, missing),
                Ok(()) => {
                    let output = command(root.path(), &isolated_events, &ids, true).output().unwrap();
                    assert_exit(&output, status);
                    let (isolated, _) = reconciled_native_events(&isolated_events, status as u64);
                    assert_eq!(isolated, ordinary);
                    if result == "timed_out" {
                        let receipt = rows(&isolated_events).into_iter()
                            .find(|row| row.get("outcome").and_then(|v| v.as_str()) == Some("timed_out")).unwrap();
                        assert_eq!(native_event_text(native_event_field(native_event_field(&receipt, "reason"), "limit")), "40ms");
                    }
                }
            }
        }
    }

    fn children_of(pid: Pid) -> Vec<Pid> {
        let mut children = Vec::new();
        let path = format!("/proc/{}/task", pid.as_raw_nonzero());
        let Ok(threads) = fs::read_dir(path) else { return children; };
        for thread in threads.flatten() {
            let Ok(text) = fs::read_to_string(thread.path().join("children")) else { continue; };
            children.extend(text.split_ascii_whitespace().filter_map(|pid| {
                pid.parse::<i32>().ok().and_then(Pid::from_raw)
            }));
        }
        children
    }

    fn pinned_pid(fd: &OwnedFd) -> i32 {
        let info = fs::read_to_string(format!("/proc/self/fdinfo/{}", fd.as_raw_fd())).unwrap();
        info.lines().find_map(|line| line.strip_prefix("Pid:")).unwrap().trim().parse().unwrap()
    }

    fn pin_owned_child(parent: Pid, child: Pid) -> Option<OwnedFd> {
        if !children_of(parent).contains(&child) { return None; }
        let fd = process::pidfd_open(child, PidfdFlags::empty()).ok()?;
        if pinned_pid(&fd) != child.as_raw_nonzero().get() || !children_of(parent).contains(&child) {
            return None;
        }
        Some(fd)
    }

    fn pinned_family(root: &Path, runner: Pid) -> Option<[OwnedFd; 3]> {
        for entry in fs::read_dir(root.join("workers")).ok()?.flatten() {
            let directory = entry.path();
            let Ok(selection) = fs::read_to_string(directory.join("ids.json")) else { continue; };
            let parsed = json::parse(&selection).ok()?;
            if !parsed.as_seq()?.iter().map(|v| v.as_str()).eq([Some(FIRST), Some(ABORT), Some(PENDING)]) {
                continue;
            }
            let (supervisor, worker) = children_of(runner).into_iter().find_map(|supervisor| {
                let worker = children_of(supervisor).into_iter().find(|pid| {
                    let command = fs::read_to_string(format!("/proc/{}/cmdline", pid.as_raw_nonzero())).unwrap_or_default();
                    command.contains("__test-file-worker") && command.contains(directory.to_str().unwrap())
                })?;
                Some((supervisor, worker))
            })?;
            // Bracket opening the evaluator's pidfd with the parent check,
            // and pin its ordinary nested test.run_script child and sleep.
            let supervisor_fd = pin_owned_child(runner, supervisor)?;
            let evaluator = pin_owned_child(supervisor, worker)?;
            let script = children_of(worker).into_iter().next()?;
            let script_fd = pin_owned_child(worker, script)?;
            let sleep = children_of(script).into_iter().next()?;
            let sleep_fd = pin_owned_child(script, sleep)?;
            if pinned_pid(&supervisor_fd) != supervisor.as_raw_nonzero().get()
                || !children_of(runner).contains(&supervisor) || !children_of(supervisor).contains(&worker)
            {
                return None;
            }
            return Some([evaluator, script_fd, sleep_fd]);
        }
        None
    }

    fn diagnostic_excerpt(path: &Path) -> String {
        use std::io::Read;

        const MAX: usize = 8192;
        let mut bytes = Vec::new();
        let result = fs::File::open(path)
            .and_then(|file| file.take((MAX + 1) as u64).read_to_end(&mut bytes));
        match result {
            Ok(_) if bytes.len() <= MAX => String::from_utf8_lossy(&bytes).into_owned(),
            Ok(_) => format!("{}\n[diagnostic truncated at {MAX} bytes]", String::from_utf8_lossy(&bytes[..MAX])),
            Err(error) => format!("[unavailable: {error}]"),
        }
    }

    struct FixtureRunner {
        child: Child,
        fd: OwnedFd,
        stdout: PathBuf,
        stderr: PathBuf,
    }

    impl FixtureRunner {
        fn start(mut command: Command, root: &Path) -> Self {
            let stdout = root.join("aborted.stdout");
            let stderr = root.join("aborted.stderr");
            let mut child = command.stdout(Stdio::from(fs::File::create(&stdout).unwrap()))
                .stderr(Stdio::from(fs::File::create(&stderr).unwrap())).spawn().unwrap();
            let fd = match process::pidfd_open(Pid::from_child(&child), PidfdFlags::empty()) {
                Ok(fd) => fd,
                Err(error) => {
                    let _ = child.kill();
                    let deadline = Instant::now() + Duration::from_secs(2);
                    while Instant::now() < deadline && child.try_wait().is_ok_and(|status| status.is_none()) {
                        thread::sleep(Duration::from_millis(10));
                    }
                    panic!("cannot pin owned fixture runner: {error}");
                }
            };
            Self { child, fd, stdout, stderr }
        }

        fn wait(&mut self, cap: Duration) -> Option<ExitStatus> {
            let deadline = Instant::now() + cap;
            while Instant::now() < deadline {
                if let Some(status) = self.child.try_wait().unwrap() { return Some(status); }
                thread::sleep(Duration::from_millis(10));
            }
            None
        }

        fn output(&self, status: ExitStatus) -> Output {
            Output { status, stdout: fs::read(&self.stdout).unwrap(), stderr: fs::read(&self.stderr).unwrap() }
        }

        fn diagnostics(&self, events: &Path) -> String {
            format!(
                "\nstdout:\n{}\nstderr:\n{}\npublic ledger:\n{}",
                diagnostic_excerpt(&self.stdout),
                diagnostic_excerpt(&self.stderr),
                diagnostic_excerpt(events),
            )
        }
    }

    impl Drop for FixtureRunner {
        fn drop(&mut self) {
            if self.child.try_wait().is_ok_and(|status| status.is_some()) { return; }
            let _ = process::pidfd_send_signal(&self.fd, Signal::TERM);
            if self.wait(Duration::from_secs(8)).is_none() {
                let _ = process::pidfd_send_signal(&self.fd, Signal::KILL);
                let _ = self.wait(Duration::from_secs(2));
            }
        }
    }

    #[test]
    fn isolated_files_reap_fixture_owned_abort_and_finish_peer_on_capable_linux() {
        let root = fixture();
        let events = root.path().join("abort.jsonl");
        fs::write(root.path().join("tests/abort.xsh"), r#"test a_previous_pass { assert true }
test b_owned_evaluator { |ctx|
  let output = test.run_script(ctx, "run sleep 30\nprint \"nested sleeper finished\"", [])?
  assert output.success
}
test z_pending { assert false, "pending fixture ran" }
"#).unwrap();
        let released = root.path().join("release-peer");
        fs::write(root.path().join("tests/peer::second\nline.xsh"), format!(r#"test unrelated_peer {{
  let released = p{:?}
  while !released.exists()? {{ time.sleep(10ms) }}
  assert released.exists()?
}}
"#, released)).unwrap();
        let ids = [FIRST, ABORT, PENDING, PEER];
        if let Err(missing) = linux_capability() {
            report_unavailable_positive_case("fixture-owned evaluator abort", missing);
            no_admission(root.path(), &events, &ids, missing);
            return;
        }

        let mut runner = FixtureRunner::start(command(root.path(), &events, &ids, true), root.path());
        let ownership = {
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                let event_rows = rows(&events);
                let has = |event, id| event_rows.iter().any(|row| {
                    row.get("event").and_then(|v| v.as_str()) == Some(event)
                        && row.get("case_id").and_then(|v| v.as_str()) == Some(id)
                });
                if has("case_finished", FIRST) && has("case_started", ABORT) && has("case_started", PEER)
                    && let Some(family) = pinned_family(root.path(), Pid::from_child(&runner.child))
                {
                    assert!(!has("case_started", PENDING));
                    assert!(!has("case_finished", PEER));
                    break family;
                }
                if let Some(status) = runner.child.try_wait().unwrap() {
                    panic!("isolated fixture exited before fault admission ({status}){}", runner.diagnostics(&events));
                }
                assert!(
                    Instant::now() < deadline,
                    "owned worker family was not admitted before the fixture deadline{}",
                    runner.diagnostics(&events),
                );
                thread::sleep(Duration::from_millis(10));
            }
        };
        process::pidfd_send_signal(&ownership[0], Signal::KILL).expect("stop exactly the pinned fixture evaluator");
        fs::write(&released, "").unwrap();
        let status = runner.wait(Duration::from_secs(8)).unwrap_or_else(|| {
            panic!("owned abort did not drain before the fixture deadline{}", runner.diagnostics(&events))
        });
        let output = runner.output(status);
        assert_exit(&output, 1);
        let (outcomes, summary) = reconciled_native_events(&events, 1);
        assert_eq!(outcomes[FIRST], "passed");
        assert_eq!(outcomes[ABORT], "failed");
        assert_eq!(outcomes[PENDING], "failed");
        assert_eq!(outcomes[PEER], "passed");
        let abort = rows(&events).into_iter().find(|row| {
            row.get("event").and_then(|v| v.as_str()) == Some("case_finished")
                && row.get("case_id").and_then(|v| v.as_str()) == Some(ABORT)
        }).unwrap();
        let reason = native_event_field(&abort, "reason");
        assert_eq!(native_event_text(native_event_field(reason, "kind")), "test_failure");
        assert_eq!(native_event_text(native_event_field(reason, "detail")), "the test process was ended by SIGKILL (signal 9) before the test finished");
        assert!(native_event_field(&summary, "reason").is_null());
        assert!(String::from_utf8_lossy(&output.stdout).contains("pending fixture ran"), "the test after the abort did not run");
        assert_eq!(native_event_number(native_event_field(&summary, "completed")), 4);
        assert!(ownership.iter().all(|fd| pinned_pid(fd) == -1), "the evaluator or an owned descendant was not reaped");
        assert!(fs::read_dir(root.path().join("workers")).unwrap().next().is_none(), "private worker state was not cleaned");
    }

    #[test]
    fn isolated_files_forward_one_owned_foreground_interrupt_and_run_defer() {
        use std::os::unix::process::CommandExt;

        let root = fixture();
        let events = root.path().join("foreground.jsonl");
        let deferred = root.path().join("foreground-defer");
        fs::write(root.path().join("tests/abort.xsh"), format!(r#"test a_previous_pass {{ assert true }}
test b_owned_evaluator {{ |ctx|
  defer p{:?}.write("finalized")?
  let output = test.run_script(ctx, "run sleep 30\nprint \"nested sleeper finished\"", [])?
  assert output.success
}}
test z_pending {{ assert false, "pending fixture ran" }}
"#, deferred)).unwrap();
        fs::write(root.path().join("tests/peer::second\nline.xsh"), "test unrelated_peer { assert true }\n").unwrap();
        let ids = [FIRST, ABORT, PENDING, PEER];
        if let Err(missing) = linux_capability() {
            report_unavailable_positive_case("owned foreground-group interrupt", missing);
            no_admission(root.path(), &events, &ids, missing);
            return;
        }

        // This is our private fixture group, never the invoking shell's
        // foreground/session group. Only the product's outer CLI goes here.
        let mut cmd = command(root.path(), &events, &ids, true);
        cmd.process_group(0);
        let mut runner = FixtureRunner::start(cmd, root.path());
        let group = Pid::from_child(&runner.child);
        let owned = {
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                let current = rows(&events);
                let has = |event, id| current.iter().any(|row| {
                    row.get("event").and_then(|v| v.as_str()) == Some(event)
                        && row.get("case_id").and_then(|v| v.as_str()) == Some(id)
                });
                if has("case_finished", FIRST) && has("case_started", ABORT) && has("case_finished", PEER)
                    && let Some(family) = pinned_family(root.path(), group)
                {
                    assert!(!has("case_started", PENDING));
                    break family;
                }
                if let Some(status) = runner.child.try_wait().unwrap() {
                    panic!("foreground fixture exited before interrupt ({status}){}", runner.diagnostics(&events));
                }
                assert!(
                    Instant::now() < deadline,
                    "foreground fixture did not reach owned evaluator admission{}",
                    runner.diagnostics(&events),
                );
                thread::sleep(Duration::from_millis(10));
            }
        };
        assert!(!deferred.exists(), "the evaluator completed its defer before the interrupt");
        assert_eq!(pinned_pid(&runner.fd), group.as_raw_nonzero().get());
        assert_eq!(process::getpgid(Some(group)).unwrap(), group);
        assert_ne!(group, process::getpgrp(), "never signal the invoking test process group");
        let evaluator = Pid::from_raw(pinned_pid(&owned[0])).expect("pinned evaluator is still live");
        assert_ne!(process::getpgid(Some(evaluator)).unwrap(), group, "the evaluator must not receive terminal INT directly");

        process::kill_process_group(group, Signal::INT).expect("interrupt only the fixture CLI group");
        let status = runner.wait(Duration::from_secs(8)).unwrap_or_else(|| {
            panic!("owned foreground cancellation did not drain{}", runner.diagnostics(&events))
        });
        let output = runner.output(status);
        assert_exit(&output, 130);
        let (outcomes, summary) = reconciled_native_events(&events, 130);
        assert_eq!(outcomes[FIRST], "passed");
        assert_eq!(outcomes[ABORT], "cancelled");
        assert_eq!(outcomes[PENDING], "not_executed");
        assert_eq!(outcomes[PEER], "passed");
        assert_eq!(native_event_text(native_event_field(native_event_field(&summary, "reason"), "kind")), "cancellation");
        assert_eq!(fs::read_to_string(&deferred).unwrap(), "finalized");
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("test result: CANCELLED. 2 passed; 0 failed; 0 skipped"), "{stdout}");
        assert!(owned.iter().all(|fd| pinned_pid(fd) == -1), "an owned foreground process was not reaped");
        assert!(fs::read_dir(root.path().join("workers")).unwrap().next().is_none(), "private worker state was not cleaned");
    }
}

mod isolated_files {
    use super::{native_event_field, native_event_text, reconciled_native_events};
    use std::fs;
    use std::path::Path;
    use std::process::{Command, Output, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};
    use tempfile::TempDir;
    use xsh::host::json;

    const ORDINARY: &str = r#"test a_pass { print "printed by a_pass" }
test b_skip { test.skip("known fixture skip") }
test c_failure { print "printed by c_failure"; assert false, "known fixture failure" }
test d_timeout { |ctx| test.timeout(ctx, 40ms); time.sleep(20s) }
test e_pass { |ctx| assert ctx.file.exists()?; run echo "written by a child" }
"#;

    const LIBRARY: &str = r#"##! Fixture module.
## Classify a number.
export pure classify(n: Int) -> Str {
  if n < 0 { return "negative" }
  if n == 0 { return "zero" }
  "positive"
}
"#;

    fn fixture(files: &[(&str, &str)]) -> TempDir {
        let root = tempfile::Builder::new().prefix("xsht-i-").tempdir().unwrap();
        fs::create_dir(root.path().join("tests")).unwrap();
        fs::create_dir(root.path().join("tmp")).unwrap();
        for (name, text) in files { fs::write(root.path().join(name), text).unwrap(); }
        root
    }

    fn run(root: &Path, isolate: bool, args: &[&str]) -> Output {
        let mut command = Command::new(test_bin!("xsht"));
        command.current_dir(root).env("TMPDIR", root.join("tmp")).arg("test").args(args);
        if isolate { command.arg("--isolate-files"); }
        command.output().unwrap()
    }

    fn text(bytes: &[u8]) -> String { String::from_utf8(bytes.to_vec()).unwrap() }

    /// The output without the duration that ends each result line.
    fn untimed(output: &Output) -> (Option<i32>, String, String) {
        let stdout = text(&output.stdout).lines().map(|line| match line.rsplit_once(' ') {
            Some((result, _)) if line.contains(" ... ") => result.to_owned(),
            _ => line.to_owned(),
        }).collect::<Vec<_>>().join("\n");
        (output.status.code(), stdout, text(&output.stderr))
    }

    fn assert_no_leftovers(root: &Path) {
        let left = fs::read_dir(root.join("tmp")).unwrap().map(|entry| entry.unwrap().file_name()).collect::<Vec<_>>();
        assert!(left.is_empty(), "left in TMPDIR: {left:?}");
    }

    #[test]
    fn each_ended_test_fails_by_name_and_the_rest_still_report() {
        let root = fixture(&[
            ("tests/mixed.xsh", r#"test a_pass { assert true }
test b_abort { |ctx|
  (ctx.temp_root / "left").write("behind")?
  run sh -c r"sleep 60 >/dev/null 2>&1 & echo $! > orphan.pid; kill -ABRT $PPID"
  time.sleep(20s)
}
test c_killed { run sh -c r"kill -KILL $PPID"; time.sleep(20s) }
test d_told_to_stop { run sh -c r"kill -TERM $PPID"; time.sleep(20s) }
test e_timeout { |ctx| test.timeout(ctx, 40ms); time.sleep(20s) }
test f_skip { test.skip("known fixture skip") }
test g_failure { assert false, "known fixture failure" }
test h_pass { assert true }
"#),
            ("tests/peer.xsh", "test peer { assert true }\n"),
        ]);
        let events = root.path().join("events.jsonl");
        let output = run(root.path(), true, &["tests/", "--events-jsonl", events.to_str().unwrap()]);
        let stdout = text(&output.stdout);
        assert_eq!(output.status.code(), Some(1), "{stdout}{}", text(&output.stderr));
        let (outcomes, summary) = reconciled_native_events(&events, 1);
        let outcomes = outcomes.iter().map(|(id, outcome)| (id.as_str(), outcome.as_str())).collect::<Vec<_>>();
        assert_eq!(outcomes, [
            ("tests/mixed.xsh::a_pass", "passed"),
            ("tests/mixed.xsh::b_abort", "failed"),
            ("tests/mixed.xsh::c_killed", "failed"),
            ("tests/mixed.xsh::d_told_to_stop", "failed"),
            ("tests/mixed.xsh::e_timeout", "timed_out"),
            ("tests/mixed.xsh::f_skip", "skipped"),
            ("tests/mixed.xsh::g_failure", "failed"),
            ("tests/mixed.xsh::h_pass", "passed"),
            ("tests/peer.xsh::peer", "passed"),
        ]);
        assert!(native_event_field(&summary, "reason").is_null());
        let detail = |name: &str| {
            let rows = fs::read_to_string(&events).unwrap();
            let row = rows.lines().map(|line| json::parse(line).unwrap()).find(|row| {
                row.get("event").and_then(|v| v.as_str()) == Some("case_finished")
                    && row.get("case_id").and_then(|v| v.as_str()) == Some(&format!("tests/mixed.xsh::{name}"))
            }).unwrap();
            native_event_text(native_event_field(native_event_field(&row, "reason"), "detail")).to_owned()
        };
        assert_eq!(detail("b_abort"), "the test process was ended by SIGABRT (signal 6) before the test finished");
        assert_eq!(detail("c_killed"), "the test process was ended by SIGKILL (signal 9) before the test finished");
        assert!(detail("d_told_to_stop").starts_with("the test process got a signal to stop that the runner did not send"));
        assert!(detail("g_failure").contains("known fixture failure"));
        assert!(stdout.contains("---- tests/mixed.xsh::b_abort ----\nthe test process was ended by SIGABRT (signal 6)"), "{stdout}");
        assert!(stdout.ends_with("test result: FAILED. 3 passed; 5 failed; 1 skipped\n"), "{stdout}");
        assert_no_leftovers(root.path());

        let orphan = fs::read_to_string(root.path().join("orphan.pid")).unwrap().trim().parse::<i32>().unwrap();
        let orphan = rustix::process::Pid::from_raw(orphan).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while rustix::process::test_kill_process(orphan).is_ok() {
            assert!(Instant::now() < deadline, "a process that the aborted test left behind is alive");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn ordinary_selections_report_the_same_with_and_without_isolation() {
        let root = fixture(&[
            ("tests/broken.xsh", "test never { let n: Int = \"text\" }\n"),
            ("tests/ordinary.xsh", ORDINARY),
            ("tests/peer.xsh", "test peer { assert true }\n"),
        ]);
        let selections: [(&[&str], i32); 9] = [
            (&[], 1),
            (&["tests/ordinary.xsh::"], 1),
            (&["_pass", "peer"], 0),
            (&["--exact", "tests/ordinary.xsh::b_skip"], 0),
            (&["--exact-id", "tests/ordinary.xsh::b_skip"], 2),
            (&["--nocapture", "ordinary"], 1),
            (&["--fail-fast"], 1),
            (&["--fail-fast", "ordinary", "peer"], 1),
            (&["--timeout", "none", "peer", "--force-frames"], 0),
        ];
        for (args, status) in selections {
            let args = [args, &["--jobs", "1"]].concat();
            let ordinary = untimed(&run(root.path(), false, &args));
            assert_eq!(ordinary.0, Some(status), "{args:?}: {ordinary:?}");
            assert_eq!(untimed(&run(root.path(), true, &args)), ordinary, "{args:?}");
            assert_no_leftovers(root.path());
        }
        assert!(run(root.path(), true, &["--keep-temp", "e_pass"]).status.success());
        assert_eq!(fs::read_dir(root.path().join("tmp")).unwrap().count(), 1, "--keep-temp kept no test directory");
    }

    #[test]
    fn isolation_without_workers_preserves_discovery_results() {
        for (source, status) in [
            ("", 0),
            ("test never { let n: Int = \"text\" }\n", 1),
        ] {
            let root = fixture(&[("tests/one.xsh", source)]);
            let ordinary = untimed(&run(root.path(), false, &["--jobs", "1"]));
            assert_eq!(ordinary.0, Some(status), "{ordinary:?}");
            assert_eq!(untimed(&run(root.path(), true, &["--jobs", "1"])), ordinary);
            // Neither an empty selection nor a discovery failure starts a worker.
            assert_no_leftovers(root.path());
        }
        let root = fixture(&[
            ("tests/broken.xsh", "test never { let n: Int = \"text\" }\n"),
            ("tests/peer.xsh", "test peer { assert true }\n"),
        ]);
        let events = root.path().join("events.jsonl");
        let args = [
            "--exact-id", "tests/broken.xsh::never",
            "--exact-id", "tests/peer.xsh::peer",
            "--events-jsonl", events.to_str().unwrap(),
        ];
        let ordinary = untimed(&run(root.path(), false, &args));
        assert_eq!(ordinary.0, Some(2), "{ordinary:?}");
        assert!(ordinary.2.contains("invalid selected native test module tests/broken.xsh"));
        assert_eq!(untimed(&run(root.path(), true, &args)), ordinary);
        assert!(!events.exists(), "invalid exact selection opened the event ledger");
        assert_no_leftovers(root.path());
    }

    #[test]
    fn isolated_output_and_failure_details_are_whole() {
        let root = fixture(&[("tests/large.xsh", r#"test a_large {
  for _ in range(30000) { print "0123456789012345678901234567890123456789" }
  assert false, "large"
}
test b_quiet { assert false, "quiet" }
"#)]);
        let ordinary = untimed(&run(root.path(), false, &["--jobs", "1"]));
        let isolated = untimed(&run(root.path(), true, &["--jobs", "1"]));
        assert!(ordinary.1.len() > 1_200_000, "{}", ordinary.1.len());
        assert!(isolated == ordinary, "isolated output differs: {} and {} bytes", isolated.1.len(), ordinary.1.len());
    }

    #[test]
    fn isolated_coverage_is_the_shared_runners() {
        let root = fixture(&[
            ("xsht-config.ini", "module_path = .\n"),
            ("classify.xsh", LIBRARY),
            ("unused.xsh", "##! Fixture module.\n## Never called.\nexport pure unused() -> Int { 1 }\n"),
            ("child.xsh", "if args.is_empty() { print \"none\" } else { print \"some\" }\n"),
            ("tests/one.xsh", r#"use classify
test negative { assert classify.classify(-1) == "negative" }
test zero { assert classify.classify(0) == "zero" }
test child { |ctx| let xsh = ctx.xsh_bin; run $xsh child.xsh one }
"#),
            ("tests/two.xsh", r#"use classify
test zero_again { assert classify.classify(0) == "zero" }
test fails { assert classify.classify(0) == "positive" }
"#),
        ]);
        let report = |name: &str, isolate| {
            let json = root.path().join(name);
            let output = run(root.path(), isolate, &["--jobs", "2", "--cov", "--api", "--cov-json", json.to_str().unwrap()]);
            assert_eq!(output.status.code(), Some(1), "{}{}", text(&output.stdout), text(&output.stderr));
            let stdout = text(&output.stdout);
            let table = stdout[..stdout.find("\nfailures:").unwrap()].lines().filter(|line| !line.contains(" ... "))
                .map(str::to_owned).collect::<Vec<_>>();
            (table, json::parse(&fs::read_to_string(json).unwrap()).unwrap())
        };
        let shared = report("shared.json", false);
        let isolated = report("isolated.json", true);
        let covered = json::encode(&shared.1).unwrap();
        for id in ["tests/one.xsh::negative", "tests/one.xsh::child", "tests/two.xsh::zero_again"] {
            assert!(covered.matches(id).count() > 1, "{id} covered nothing: {covered}");
        }
        assert_eq!(isolated.0, shared.0);
        assert_eq!(json::encode(&isolated.1).unwrap(), json::encode(&shared.1).unwrap());
    }

    #[test]
    fn an_interrupt_runs_the_active_tests_defer_and_stops_its_children() {
        use std::os::unix::process::CommandExt;

        let root = fixture(&[("tests/long.xsh", r#"test a_active {
  defer p"deferred".write("ran")?
  run sh -c r"echo $$ > child.pid; exec sleep 60"
}
test b_pending { assert true }
"#)]);
        let events = root.path().join("events.jsonl");
        let mut child = Command::new(test_bin!("xsht")).current_dir(root.path()).env("TMPDIR", root.path().join("tmp"))
            .args(["test", "--isolate-files", "--events-jsonl"]).arg(&events)
            .process_group(0).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let sleeper = loop {
            let pid = fs::read_to_string(root.path().join("child.pid")).unwrap_or_default();
            if pid.ends_with('\n') { break rustix::process::Pid::from_raw(pid.trim().parse().unwrap()).unwrap(); }
            if Instant::now() >= deadline {
                child.kill().unwrap();
                panic!("the test did not start: {:?}", child.wait());
            }
            thread::sleep(Duration::from_millis(10));
        };
        rustix::process::kill_process_group(rustix::process::Pid::from_child(&child), rustix::process::Signal::INT).unwrap();
        assert_eq!(child.wait().unwrap().code(), Some(130));
        let (outcomes, _) = reconciled_native_events(&events, 130);
        assert_eq!(outcomes["tests/long.xsh::a_active"], "cancelled");
        assert_eq!(outcomes["tests/long.xsh::b_pending"], "not_executed");
        assert_eq!(fs::read_to_string(root.path().join("deferred")).unwrap(), "ran");
        assert_no_leftovers(root.path());
        while rustix::process::test_kill_process(sleeper).is_ok() {
            assert!(Instant::now() < deadline, "the interrupted test's child is alive");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn isolation_refuses_only_listing() {
        let root = fixture(&[("tests/peer.xsh", "test peer { assert true }\n")]);
        for listing in ["--list", "--list-json"] {
            let output = run(root.path(), true, &[listing]);
            assert_eq!(output.status.code(), Some(2));
            assert_eq!(text(&output.stderr), format!("xsht: `--isolate-files` cannot combine with `{listing}`, which runs no test\n"));
        }
    }
}
