use performance.tokei_corpus as corpus

type Fixture = {root: Path, source: Path, revision: Str, projection: Path}

const identity = ["-c", "user.email=test@example.invalid", "-c", "user.name=Corpus Test"]

proc git(repo: Path, arguments: List[Str]) [process, error] {
  run git -C $repo @identity @arguments
}

proc git_text(repo: Path, arguments: List[Str]) [process, error] -> Result[Str, Error] {
  let output = run.text git -C $repo @identity @arguments
  Ok(output.trim())
}

# A committed source tree with one Rust file, one executable Rust file and
# entries that the projection must skip: other languages, a symlink to a Rust
# file, a hidden file and files without an extension.
proc fixture(ctx: TestContext, name: Str) [fs, process, error] -> Result[Fixture, Error] {
  let root = test.temp_dir(ctx, name:)?
  let source = fp"{root}/source"
  source.mkdir()
  run git init -q $source
  fp"{source}/src".mkdir()
  fp"{source}/src/main.rs".write("fn main() {}\n")
  fp"{source}/bin".mkdir()
  fp"{source}/bin/run.RS".write("fn run() {}\n", mode: 0o755)
  fp"{source}/notes.txt".write("plain text\n")
  fp"{source}/tool".write("#!/usr/bin/env python3\nprint(1)\n", mode: 0o755)
  fp"{source}/Makefile".write("all:\n\ttrue\n")
  fp"{source}/unknown".write("no shebang\n")
  fp"{source}/ignored.ftl".write("unsupported\n")
  fp"{source}/.hidden.rs".write("fn hidden() {}\n")
  fp"{source}/.config".mkdir()
  fp"{source}/.config/inner.rs".write("fn inner() {}\n")
  fp"{source}/alias.rs".symlink(to: p"src/main.rs")
  git(source, ["add", "."])
  git(source, ["commit", "-qm", "fixture"])
  let revision = git_text(source, ["rev-parse", "HEAD"])?
  Ok(Fixture(root:, source:, revision:, projection: fp"{root}/projection"))
}

proc project(f: Fixture) [fs, net, process, env, time, error] -> Result[corpus.Projection, Error] {
  corpus.project_commit(f.source, f.projection, f.revision, min_files: 1)
}

proc reconcile(
  f: Fixture,
  xsh: Path,
  tokei: Path,
  max_file_bytes = corpus.MAX_FILE_BYTES,
  max_nodes = corpus.MAX_PROJECTION_NODES,
) [fs, net, process, env, time, error] -> Result[corpus.Reconciliation, Error] {
  corpus.reconcile(f.source, f.projection, xsh, tokei, revision: f.revision, min_files: 1, max_file_bytes:, max_nodes:)
}

# Asserts that `attempt` failed with a message that contains `fragment`.
proc refused(attempt, fragment: Str) [error] {
  match attempt {
    Ok(_) => assert false, f"expected a failure naming {fragment}"
    Err(failure) => assert fragment in failure.message, f"{failure.message}"
  }
}

proc refused_report(attempt: Result[Record, Error], fragment: Str) [error] {
  match attempt {
    Ok(_) => assert false, f"expected a failure naming {fragment}"
    Err(failure) => assert fragment in failure.message, failure.message
  }
}

pure repeat(text: Str, count: Int) -> Str { [text for _ in range(count)].join("") }

proc exists(entry: Path) [fs, error] -> Result[Bool, Error] {
  match fs.stat(entry, follow_symlinks: false) {
    Ok(_) => Ok(true)
    Err(failure) => {
      return Ok(false) when failure.errno == 2
      Err(failure)
    }
  }
}

proc pid_alive(pid: Int) [process, error] -> Bool {
  match process.kill_group(pid, "0") {
    Ok(_) => true
    Err(_) => false
  }
}

# Reports that select exactly `names`, written as an XSH report with absolute
# names under the projection and a Tokei report with relative names.
proc write_reports(f: Fixture, xsh_names: List[Str], tokei_names: List[Str]) [fs, error] -> Result[List[Path], Error] {
  let xsh = fp"{f.root}/xsh.json"
  let tokei = fp"{f.root}/tokei.json"
  let xsh_rows = [{name: f"{f.projection}/{name}"} for name in xsh_names]
  let tokei_rows = [{name: name} for name in tokei_names]
  xsh.write(json.encode({Total: {children: {Rust: xsh_rows}}})?)
  tokei.write(json.encode({Total: {blanks: 0, code: 1, comments: 0, reports: []}, Rust: {reports: tokei_rows}})?)
  Ok([xsh, tokei])
}

test test_projection_reads_only_pinned_nonhidden_rust_blobs { |ctx|
  let f = fixture(ctx, "pinned")?
  fp"{f.source}/src/main.rs".write("fn changed() {}\n")
  fp"{f.source}/new.rs".write("fn new() {}\n")
  let result = project(f)?
  assert result.files == 2
  assert result.bytes == "fn main() {}\n".byte_len() + "fn run() {}\n".byte_len()
  assert result.revision == f.revision
  assert fp"{f.projection}/src/main.rs".read_text()? == "fn main() {}\n"
  assert fs.stat(fp"{f.projection}/src/main.rs")?.mode % 0o1000 == 0o644
  assert fs.stat(fp"{f.projection}/bin/run.RS")?.mode % 0o1000 == 0o755
  # The staging directory that becomes the projection was private.
  assert fs.stat(f.projection)?.mode % 0o1000 == 0o700
  for skipped in ["new.rs", "alias.rs", ".hidden.rs", ".config", "unknown", "ignored.ftl", "tool", "notes.txt"] {
    assert ! exists(fp"{f.projection}/{skipped}")?, skipped
  }

  assert f.root.glob(".tokei-projection-*")?.is_empty()
}

test test_projection_limits_leave_no_partial_destination { |ctx|
  let f = fixture(ctx, "limits")?
  refused(corpus.project_commit(f.source, f.projection, f.revision), "requires at least 500")
  refused(
    corpus.project_commit(f.source, f.projection, f.revision, max_files: 0, min_files: 1),
    "source candidates exceed 0 files",
  )
  assert ! exists(f.projection)?
  refused(
    corpus.project_commit(f.source, f.projection, f.revision, min_files: 3),
    "Rust source projection has 2 files; requires at least 3",
  )
  assert ! exists(f.projection)?
  refused(
    corpus.project_commit(f.source, f.projection, f.revision, max_file_bytes: 5, min_files: 1),
    "source file exceeds 5 bytes",
  )
  refused(
    corpus.project_commit(f.source, f.projection, f.revision, max_total_bytes: 20, min_files: 1),
    "source candidates exceed 20 bytes",
  )
  refused(
    corpus.project_commit(f.source, f.projection, "HEAD", min_files: 1),
    "revision must be a full lowercase Git commit ID",
  )
  refused(corpus.project_commit(f.source, f.projection, repeat("0", 40), min_files: 1), "git command failed: rev-parse")
  assert ! exists(f.projection)?
  assert f.root.glob(".tokei-projection-*")?.is_empty()
}

# Python patched the blob reader to prove that the candidate bounds come
# first; here a `git` wrapper on PATH logs each command instead.
test test_candidate_limit_rejects_before_git_blob_reads { |ctx|
  let f = fixture(ctx, "candidate-limit")?
  let tools = fp"{f.root}/tools"
  tools.mkdir()
  let real = run.text sh -c "command -v git"
  fp"{tools}/git".write(
    f"#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"{tools}/calls\"\nexec {real.trim()} \"$@\"\n",
    mode: 0o755,
  )
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  env ({PATH: f"{tools}:{search}"}) {
    refused(corpus.git_source_files(f.source, f.revision, max_files: 0, min_files: 0), "candidates exceed 0 files")
  }
  let calls = fp"{tools}/calls".read_text()?
  assert "ls-tree" in calls, calls
  assert ! ("cat-file" in calls), calls
}

test test_projection_refuses_existing_and_linked_destinations { |ctx|
  let f = fixture(ctx, "destinations")?
  f.projection.mkdir()
  refused(project(f), "projection destination already exists")
  let linked = fp"{f.root}/linked"
  linked.symlink(to: f.root)
  refused(
    corpus.project_commit(f.source, fp"{linked}/projection", f.revision, min_files: 1),
    "projection path must not contain symlinks",
  )
  refused(
    corpus.project_commit(f.source, fp"{f.root}/missing/projection", f.revision, min_files: 1),
    "projection parent must exist and contain no symlinks",
  )
}

# Python patched `Path.write_bytes` and `shutil.rmtree` to fail. A name longer
# than the filesystem allows makes the real write fail; the staging directory
# must go with it. A failing cleanup cannot be provoked without a mock.
test test_failed_projection_write_removes_staging { |ctx|
  let f = fixture(ctx, "write-failure")?
  let blob = git_text(f.source, ["rev-parse", f"{f.revision}:src/main.rs"])?
  let long = repeat("x", 300) + ".rs"
  git(f.source, ["update-index", "--add", "--cacheinfo", f"100644,{blob},src/{long}"])
  git(f.source, ["commit", "-qm", "long name"])
  let revision = git_text(f.source, ["rev-parse", "HEAD"])?
  refused(corpus.project_commit(f.source, f.projection, revision, min_files: 1), "")
  assert ! exists(f.projection)?
  assert f.root.glob(".tokei-projection-*")?.is_empty()
}

test test_report_read_is_bounded { |ctx|
  let f = fixture(ctx, "report-bound")?
  let report = fp"{f.root}/report.json"
  report.write("{}")
  assert corpus.read_report(report, limit: 2)?.keys().is_empty()
  report.write("{}" + repeat(" ", 100000))
  refused_report(corpus.read_report(report, limit: 2), "report exceeds its 2-byte limit")
  report.write("[]")
  refused_report(corpus.read_report(report), "report root must be an object")
  report.write("{\"a\": 1, \"a\": 2}")
  refused_report(corpus.read_report(report), "duplicate JSON field: a")
  report.write("{")
  refused_report(corpus.read_report(report), "invalid JSON report")
  report.write(b"{\"\xff\": 1}")
  refused_report(corpus.read_report(report), "invalid JSON report")
  let linked = fp"{f.root}/linked.json"
  linked.symlink(to: report)
  refused_report(corpus.read_report(linked), "cannot read report")
  refused_report(corpus.read_report(f.root), "report must be a regular file")
  refused_report(corpus.read_report(fp"{f.root}/missing.json"), "cannot read report")
}

# Python grew the file between open and read. The port checks the same bound
# on a file that grew after projection.
test test_projection_read_is_bounded_when_a_file_grows { |ctx|
  let f = fixture(ctx, "projection-bound")?
  let _ = project(f)?
  let reports = write_reports(f, ["src/main.rs", "bin/run.RS"], ["src/main.rs", "bin/run.RS"])?
  let source_file = fp"{f.projection}/src/main.rs"
  let original = source_file.read_bytes()?
  source_file.write(bytes.concat([original, bytes.from_text(repeat("x", 100000))]))
  refused(
    reconcile(f, reports[0], reports[1], max_file_bytes: original.len()),
    f"projection file src/main.rs exceeds its {original.len()}-byte limit",
  )
}

test test_reconciliation_limits_directories_even_when_they_are_empty { |ctx|
  let f = fixture(ctx, "nodes")?
  let _ = project(f)?
  for name in ["empty-a", "empty-b", "empty-c"] {
    fp"{f.projection}/{name}".mkdir()
  }

  let reports = write_reports(f, [], [])?
  refused(reconcile(f, reports[0], reports[1], max_nodes: 3), "projection exceeds 3 files and directories")
}

test test_bounded_process_rejects_excess_output_and_reaps_child { |ctx|
  let scratch = test.temp_dir(ctx, name: "excess")?
  let pid_file = fp"{scratch}/pid"
  let script = f"echo $$ >{pid_file}; exec yes"
  let deadline = time.monotonic()? + 5000000000
  refused(corpus.run_bounded(["sh", "-c", script], deadline, 32), "Git stdout exceeded its 32-byte limit")
  let pid = pid_file.read_text()?.trim() as Int
  assert ! pid_alive(pid)
  refused(
    corpus.run_bounded(["sh", "-c", "yes >&2"], deadline, 32, stderr_limit: 16),
    "Git stderr exceeded its 16-byte limit",
  )
  let done = corpus.run_bounded(["sh", "-c", "cat; echo note >&2; exit 3"], deadline, 32, input: b"request\n")?
  assert done.stdout == b"request\n"
  assert done.stderr == b"note\n"
  assert done.status.shell_code()? == 3
}

test test_git_listing_applies_output_limit_during_capture { |ctx|
  let f = fixture(ctx, "listing")?
  refused(
    corpus.git(f.source, ["ls-tree", "-r", "--name-only", f.revision], stdout_limit: 8),
    "Git stdout exceeded its 8-byte limit",
  )
}

test test_bounded_process_deadline_and_cancellation_reap_children { |ctx|
  let scratch = test.temp_dir(ctx, name: "deadline")?
  let pid_file = fp"{scratch}/pid"
  let script = f"echo $$ >{pid_file}; printf ready; exec sleep 30"
  refused(corpus.run_bounded(["sh", "-c", script], time.monotonic()? + 500000000, 32), "exceeded its deadline")
  assert ! pid_alive(pid_file.read_text()?.trim() as Int)

  # A TERM that stops the script stops the child's process group too.
  let cancelled = fp"{scratch}/cancelled-pid"
  let runner = fp"{scratch}/runner.xsh"
  runner.write(
    f"use performance.tokei_corpus\nlet _ = tokei_corpus.run_bounded([\"sh\", \"-c\", \"echo $$ >{cancelled}; exec sleep 30\"], time.monotonic()? + 30000000000, 32)\n",
  )
  let module_path = ctx.file.parent().parent().display()
  let assignment = f"XSH_MODULE_PATH={module_path}"
  let command = process.command_argv(
    "env",
    ["env", assignment, ctx.xsh_bin, runner],
    stderr: fp"{scratch}/runner.stderr",
  )
  let child = spawn command?
  wait until cancelled.exists() ?? false within 10s every 50ms

  let pid = cancelled.read_text()?.trim() as Int
  assert pid_alive(pid)
  process.kill(child.pid, "TERM")
  wait until ! pid_alive(pid) within 5s every 50ms
}

test test_projection_ignores_git_replace_refs_for_pinned_commit { |ctx|
  let f = fixture(ctx, "replace")?
  fp"{f.source}/src/main.rs".write("fn replacement() {}\n")
  fp"{f.source}/replacement.rs".write("fn replacement_file() {}\n")
  git(f.source, ["add", "."])
  git(f.source, ["commit", "-qm", "replacement"])
  let replacement = git_text(f.source, ["rev-parse", "HEAD"])?
  git(f.source, ["replace", f.revision, replacement])
  let replaced = git_text(f.source, ["ls-tree", "-r", "--name-only", f.revision])?
  assert "replacement.rs" in replaced
  let _ = project(f)?
  assert fp"{f.projection}/src/main.rs".read_text()? == "fn main() {}\n"
  assert ! exists(fp"{f.projection}/replacement.rs")?
}

# Python wrote the forged loose object with zlib; here `git hash-object`
# writes it into the alternate store and it is renamed to the pinned blob ID.
test test_projection_ignores_inherited_object_directory_overrides { |ctx|
  let f = fixture(ctx, "object-directory")?
  let blob = git_text(f.source, ["rev-parse", f"{f.revision}:src/main.rs"])?
  let alternate = fp"{f.root}/alternate-objects"
  alternate.mkdir()
  let forged_file = fp"{f.root}/forged"
  forged_file.write("fn forged() {}\n")
  let forged = env ({GIT_OBJECT_DIRECTORY: alternate.display()}) {
    run.text git -C $f.source hash-object -w $forged_file
  }?
  fp"{alternate}/{blob[0..2]}".mkdir()
  fp"{alternate}/{forged.trim()[0..2]}/{forged.trim()[2..]}".rename(to: fp"{alternate}/{blob[0..2]}/{blob[2..]}")
  let overrides = {
    GIT_OBJECT_DIRECTORY: alternate.display(),
    GIT_ALTERNATE_OBJECT_DIRECTORIES: f"{f.source}/.git/objects",
  }
  env (overrides) {
    let substituted = run.text git -C $f.source cat-file blob $blob
    assert substituted == "fn forged() {}\n"
    let _ = project(f)?
  }
  assert fp"{f.projection}/src/main.rs".read_text()? == "fn main() {}\n"
}

test test_reconciliation_checks_expected_xsh_and_tokei_file_sets { |ctx|
  let f = fixture(ctx, "reconcile")?
  let _ = project(f)?
  let names = ["src/main.rs", "bin/run.RS"]
  var reports = write_reports(f, names, names)?
  let result = reconcile(f, reports[0], reports[1])?
  assert result.exact
  assert result.expected_files == 2
  assert result.revision == f.revision
  assert result.xsh.selected_files == 2
  reports = write_reports(f, names, ["bin/run.RS", "./other.rs"])?
  let partial = reconcile(f, reports[0], reports[1])?
  assert ! partial.exact
  assert partial.tokei.missing == ["src/main.rs"]
  assert partial.tokei.unexpected == ["other.rs"]
  assert partial.xsh.missing.is_empty()
  reports = write_reports(f, names, ["bin/run.RS", "bin/../bin/run.RS"])?
  refused(reconcile(f, reports[0], reports[1]), "Tokei contains duplicate file reports")
}

test test_reconciliation_rejects_projection_drift_and_path_escape { |ctx|
  let f = fixture(ctx, "drift")?
  let _ = project(f)?
  let empty = write_reports(f, [], [])?
  fp"{f.projection}/src/main.rs".write("changed size\n")
  refused(reconcile(f, empty[0], empty[1]), "projection contents differ from pinned Git source: src/main.rs")
  fp"{f.projection}/src/main.rs".write("fn main() {}\n", mode: 0o755)
  refused(reconcile(f, empty[0], empty[1]), "projection mode differs from pinned Git source: src/main.rs")
  fp"{f.projection}/src/main.rs".chmod(0o644)
  fp"{f.projection}/extra.rs".write("fn extra() {}\n")
  refused(reconcile(f, empty[0], empty[1]), "projection contents differ from pinned Git source: extra.rs")
  fp"{f.projection}/extra.rs".remove()
  fp"{f.projection}/link.rs".symlink(to: p"src/main.rs")
  refused(reconcile(f, empty[0], empty[1]), "projection contains a symlink")
  fp"{f.projection}/link.rs".remove()
  fp"{f.projection}/bin/run.RS".remove()
  refused(reconcile(f, empty[0], empty[1]), "projection file set differs from pinned Git source projection")
  fp"{f.projection}/bin/run.RS".write("fn run() {}\n", mode: 0o755)
  let outside = fp"{f.root}/xsh-outside.json"
  outside.write(json.encode({Total: {children: {Rust: [{name: f"{f.root}/outside.rs"}]}}})?)
  refused(reconcile(f, outside, empty[1]), "file report escapes projection")
  outside.write(json.encode({Total: {}})?)
  refused(reconcile(f, outside, empty[1]), "XSH report has no Total.children file inventory")
  outside.write(json.encode({Total: {children: {Rust: [{name: 3}]}}})?)
  refused(reconcile(f, outside, empty[1]), "XSH file report name must be a string")
  outside.write(json.encode({Rust: {code: 1}})?)
  refused(reconcile(f, empty[0], outside), "Tokei JSON has no per-file reports for Rust")
}

test test_git_hardening_rejects_an_unsafe_source { |ctx|
  let f = fixture(ctx, "unsafe")?
  refused(
    corpus.project_commit(fp"{f.source}/src", f.projection, f.revision, min_files: 1),
    "source root must be a Git repository root",
  )
  let sub = fp"{f.root}/sub"
  sub.mkdir()
  run git init -q $sub
  fp"{sub}/lib.rs".write("fn lib() {}\n")
  git(sub, ["add", "."])
  git(sub, ["commit", "-qm", "sub"])
  let sub_commit = git_text(sub, ["rev-parse", "HEAD"])?
  git(f.source, ["update-index", "--add", "--cacheinfo", f"160000,{sub_commit},vendor"])
  git(f.source, ["commit", "-qm", "submodule"])
  let revision = git_text(f.source, ["rev-parse", "HEAD"])?
  refused(
    corpus.project_commit(f.source, f.projection, revision, min_files: 1),
    "Git submodule is not a source file: vendor",
  )
}

test test_output_escapes_non_ascii_as_python_did { |_|
  assert corpus.ascii_json("{\"a\":\"café 😀 x\"}")? == "{\"a\":\"caf\\u00e9 \\ud83d\\ude00 x\"}"
  assert corpus.ascii_json("[]")? == "[]"
}

test test_cli_reports_usage_and_corpus_failures { |ctx|
  let f = fixture(ctx, "cli")?
  let launch = f"use performance.tokei_corpus\nexit tokei_corpus.run_main(args, fp\"{f.root}/work\")?\n"
  let missing = test.expect(
    ctx,
    launch,
    2,
    stderr: [
      "usage: tokei_corpus.xsh [-h]",
      "tokei_corpus.xsh: error: the following arguments are required: command",
    ],
  )?
  assert missing.stdout == ""
  test.expect(
    ctx,
    launch,
    2,
    args: ["bogus"],
    stderr: [
      "tokei_corpus.xsh: error: argument command: invalid choice: 'bogus' (choose from 'project-uutils-rust', 'reconcile-uutils-rust')",
    ],
  )?
  test.expect(
    ctx,
    launch,
    2,
    args: ["project-uutils-rust"],
    stderr: [
      "usage: tokei_corpus.xsh project-uutils-rust [-h] --source-root SOURCE_ROOT\n                                            --output OUTPUT\n",
      "tokei_corpus.xsh project-uutils-rust: error: the following arguments are required: --source-root, --output",
    ],
  )?
  test.expect(
    ctx,
    launch,
    2,
    args: ["project-uutils-rust", "--source-root", "a", "--output", "b", "--x"],
    stderr: ["usage: tokei_corpus.xsh [-h]", "tokei_corpus.xsh: error: unrecognized arguments: --x"],
  )?
  test.expect(
    ctx,
    launch,
    2,
    args: ["reconcile-uutils-rust", "--source-root"],
    stderr: ["tokei_corpus.xsh reconcile-uutils-rust: error: argument --source-root: expected one argument"],
  )?
  test.expect(ctx, launch, 0, args: ["-h"], stdout: ["positional arguments:"])?
  test.expect(
    ctx,
    launch,
    2,
    args: [
      "project-uutils-rust",
      "--source-root",
      f.source,
      "--output",
      f"{f.root}/elsewhere",
    ],
    stderr: ["tokei-corpus: projection output must be under repository .work/tmp\n"],
  )?
  test.expect(
    ctx,
    launch,
    2,
    args: [
      "project-uutils-rust",
      "--source-root",
      f.source,
      "--output",
      f"{f.root}/work/projection",
    ],
    stderr: ["tokei-corpus: git command failed: rev-parse\n"],
  )?
  test.expect(
    ctx,
    launch,
    2,
    args: [
      "reconcile-uutils-rust",
      "--source",
      f.source,
      "--proj",
      "p",
      "--xsh-json",
      "x",
      "--tokei-json",
      "t",
    ],
    stderr: ["tokei-corpus: git command failed: rev-parse\n"],
  )?
}
