use leases
use performance.tokei_case as scenario
use performance.tokei_corpus as corpus

# A scenario fixture: a committed source checkout that is both the XSH source
# and the corpus, the products, fake `docker` and `perf-gate-ready` commands
# on PATH that log their calls, and the runtime that binds them.
type Fixture = {
  root: Path,
  source: Path,
  revision: Str,
  tree: Str,
  scratch: Path,
  tools: Path,
  xsh: Path,
  tokei: Path,
  rt: scenario.Runtime,
}

type Binding = {source_digest: Str, xsh_digest: Str, xsh_mode: Int, tokei_digest: Str, tokei_mode: Int}

type ConfigRecord = {
  schema: Int,
  image_id: Str,
  platform: Str,
  source_root: Str,
  corpus_root: Str,
  commit: Str,
  tree: Str,
  xsh: Str,
  tokei: Str,
  scratch: Str,
  output: Str,
  gate_binding: Binding,
}

const identity = ["-c", "user.email=test@example.invalid", "-c", "user.name=Scenario Test"]
const source_digest = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
const image = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

# The XSH showcase that the fixture checkout carries: it lists the Rust files
# below `--root` as the XSH product's report does.
const showcase = r"""
proc main(...argv: List[Str]) [fs, error, io] {
  assert argv.len() == 3 and argv[0] == "--root" and argv[2] == "--json"
  let rows = [{name: f"{file}"} for file in fp"{argv[1]}".glob("**/*.rs")?]
  print (json.encode({Total: {children: {Rust: rows}}, Rust: {code: 8, comments: 3, blanks: 2}})?)
}
"""

const gate_source = r"""
proc main() [io] {
  print "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
}
"""

# `docker`: answers image inspection for any image (or the ID that
# `image-id` beside it names) without volumes, and runs `docker run` by
# running the command after the image in the `-w` directory. The container
# it writes to the cidfile carries the owner labels and counts as present
# until that command ends or `docker stop` kills the process whose ID is in
# `hang.pid`.
const fake_docker = r"""
#!/bin/sh
dir=$(dirname "$0")
printf '%s\n' "$*" >> "$dir/docker.log"
case "$1" in
  image)
    case "$3" in
      --format={{.Id}}) cat "$dir/image-id" 2>/dev/null || printf '%s\n' "$4" ;;
      *) printf 'null\n' ;;
    esac
    exit 0 ;;
  ps) exit 0 ;;
  inspect)
    if [ -e "$dir/running" ]; then
      if [ "$2" = '--format={{json .Config.Labels}}' ]; then cat "$dir/labels"; else echo '[]'; fi
      exit 0
    fi
    echo "Error: No such object: $2" >&2; exit 1 ;;
  stop)
    if [ -e "$dir/hang.pid" ]; then kill -KILL "$(cat "$dir/hang.pid")"; fi
    rm -f "$dir/running"; exit 0 ;;
  rm) exit 0 ;;
  run) ;;
  *) exit 64 ;;
esac
shift
cwd=
while [ $# -gt 0 ]; do
  case "$1" in
    --cidfile) printf 'feedfacefeedface' > "$2"; shift 2 ;;
    --label)
      case "$2" in
        org.xsh.final-performance.owner=*)
          printf '{"org.xsh.final-performance.owner":"%s","org.xsh.final-performance.stage":"adapter"}\n' "${2#*=}" > "$dir/labels" ;;
      esac
      shift 2 ;;
    -w) cwd=$2; shift 2 ;;
    sha256:*) shift; break ;;
    *) shift ;;
  esac
done
cd "$cwd" || exit 125
touch "$dir/running"
"$@"
status=$?
rm -f "$dir/running"
exit $status
"""

const fake_ready = r"""
#!/bin/sh
printf '%s\n' "$*" >> "$(dirname "$0")/ready.log"
if [ -e "$(dirname "$0")/deny" ]; then echo 'no capacity' >&2; exit 1; fi
echo ready
"""

const tokei_template = r"""
#!/bin/sh
if [ "$1" = --version ]; then echo 'VERSION'; exit 0; fi
[ "$RAYON_NUM_THREADS" = 2 ] || exit 3
[ "$1 $2 $3 $4 $5" = '--output json --types Rust --no-ignore' ] || exit 4
names=$(cd "$6" && find . -name '*.rs' | sed 's|^[.]/||' | sort | sed 's/.*/{"name":"&"}/' | paste -sd, -)
printf '{"Rust":{"code":10,"comments":2,"blanks":2,"reports":[%s]},"Total":{"reports":[]}}\n' "$names"
"""

pure fake_tokei(version: Str) -> Str { tokei_template.replace("VERSION", with: version) + "\n" }

proc git(repo: Path, arguments: List[Str]) [process, error] {
  run git -C $repo @identity @arguments
}

proc git_text(repo: Path, arguments: List[Str]) [process, error] -> Result[Str, Error] {
  let output = run.text git -C $repo @identity @arguments
  Ok(output.trim())
}

proc fixture(ctx: TestContext, name: Str, lease = true) [fs, process, error] -> Result[Fixture, Error] {
  let root = test.temp_dir(ctx, name:)?.resolve()?
  let source = fp"{root}/source"
  source.mkdir()
  run git init -q $source
  fp"{source}/.gitignore".write(".work/\n")
  fp"{source}/src".mkdir()
  fp"{source}/src/lib.rs".write("pub fn answer() -> u8 { 42 }\n")
  fp"{source}/showcase".mkdir()
  fp"{source}/showcase/tokei.xsh".write(showcase)
  fp"{source}/dev".mkdir()
  fp"{source}/dev/gate_source.xsh".write(gate_source)
  git(source, ["add", "."])
  git(source, ["commit", "-qm", "fixture"])
  let revision = git_text(source, ["rev-parse", "HEAD"])?
  let tree = git_text(source, ["rev-parse", r"HEAD^{tree}"])?
  let scratch = fp"{root}/.work/tmp/scenario"
  scratch.mkdir()
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/docker".write(fake_docker + "\n", mode: 0o755)
  fp"{tools}/perf-gate-ready".write(fake_ready + "\n", mode: 0o755)
  fp"{root}/products".mkdir()
  let xsh = fp"{root}/products/xsh"
  ctx.xsh_bin.copy(to: xsh)
  xsh.chmod(0o755)
  let tokei = fp"{root}/products/tokei"
  tokei.write(fake_tokei(scenario.TOKEI_VERSION), mode: 0o755)
  let driver = fp"{ctx.file.resolve()?.parent().parent()}/performance/tokei_driver.xsh"
  let held = if lease { leases.native_lease(source)? } else { null }
  let rt = scenario.Runtime(adapter_root: root, driver:, corpus_revision: revision, corpus_min_files: 1, lease: held)
  Ok(Fixture(root:, source:, revision:, tree:, scratch:, tools:, xsh:, tokei:, rt:))
}

proc config_record(
  f: Fixture,
  tokei_digest: Str? = null,
  xsh_digest: Str? = null,
) [fs, error] -> Result[ConfigRecord, Error] {
  Ok(
    ConfigRecord(
      schema: 1,
      image_id: image,
      platform: "linux/arm64",
      source_root: f.source.display(),
      corpus_root: f.source.display(),
      commit: f.revision,
      tree: f.tree,
      xsh: f.xsh.display(),
      tokei: f.tokei.display(),
      scratch: f.scratch.display(),
      output: fp"{f.scratch}/report.json".display(),
      gate_binding: Binding(
        source_digest:,
        xsh_digest: xsh_digest ?? scenario.owned_digest(f.xsh)?,
        xsh_mode: 0o755,
        tokei_digest: tokei_digest ?? scenario.owned_digest(f.tokei)?,
        tokei_mode: 0o755,
      ),
    ),
  )
}

proc config(f: Fixture) [fs, error] -> Result[scenario.Config, Error] {
  scenario.parse_config(config_record(f)?, f.root)
}

# Asserts that `attempt` failed with a message that contains `fragment`.
proc refused(attempt, fragment: Str) [error] {
  match attempt {
    Ok(_) => assert false, f"expected a failure naming {fragment}"
    Err(failure) => assert fragment in failure.message, f"{failure.message}"
  }
}

proc exists(entry: Path) [fs, error] -> Result[Bool, Error] {
  Ok(leases.entry_kind(entry)? != null)
}

proc log_lines(file: Path) [fs, error] -> Result[List[Str], Error] {
  return Ok([]) when ! exists(file)
  Ok(file.read_lines()?)
}

# Runs the observation with the fake tools on PATH, writing both reports to
# the fixture's work directory.
proc observe(f: Fixture, c: scenario.Config) [fs, net, process, env, time, error] -> Result[scenario.Admission, Error] {
  let projection = fp"{f.root}/projection"
  if ! exists(projection) {
    let _ = corpus.project_commit(f.source, projection, f.revision, min_files: 1)?
  }

  let work = fp"{f.root}/work"
  if ! exists(work) { work.mkdir() }
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  env ({PATH: f"{f.tools}:{search}"}) {
    scenario.observe(c, projection, fp"{work}/xsh.json", fp"{work}/tokei.json", work, f.rt)?
  }
}

proc pid_alive(pid: Int) [process, error] -> Bool {
  match process.kill(pid, "0") {
    Ok(_) => true
    Err(_) => false
  }
}

proc lease_clear(f: Fixture) [fs, error] -> Result[Bool, Error] {
  guard let lease = f.rt.lease else { return Ok(true) }
  Ok(lease.native.read_bytes()?.is_empty() and ! exists(leases.marker_path(lease.native))?)
}

test test_config_records_the_observed_tokei_digest { |ctx|
  let f = fixture(ctx, "digest", lease: false)?
  let tokei_digest = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
  let parsed = scenario.parse_config(config_record(f, tokei_digest:)?, f.root)?
  assert parsed.tokei_digest == tokei_digest
  assert parsed.xsh_mode == 0o755 and parsed.platform == "linux/arm64"
  refused(
    scenario.parse_config(config_record(f, tokei_digest: tokei_digest[1..])?, f.root),
    "tokei_digest must be a full SHA-256 digest",
  )
  var record = config_record(f)?
  record.schema = 2
  refused(scenario.parse_config(record, f.root), "unsupported Tokei scenario config schema")
  record = config_record(f)?
  record.platform = "linux/riscv64"
  refused(scenario.parse_config(record, f.root), "platform must be linux/amd64 or linux/arm64")
  record = config_record(f)?
  record.commit = f.revision.upper()
  refused(scenario.parse_config(record, f.root), "commit must be a full lowercase Git ID")
  record = config_record(f)?
  record.output = f"{f.root}/report.json"
  refused(scenario.parse_config(record, f.root), "output must be under owned scratch")
  record = config_record(f)?
  record.scratch = f.root.display()
  refused(scenario.parse_config(record, f.root), "scratch must be under adapter .work/tmp")
  record = config_record(f)?
  record.xsh = "relative/xsh"
  refused(scenario.parse_config(record, f.root), "path must be absolute and contain no symlinks: relative/xsh")
  refused(scenario.parse_config({schema: 1}, f.root), "Tokei scenario config: expected fields ['commit', ")
}

test test_config_rejects_symlinked_scratch_and_report_parent { |ctx|
  let f = fixture(ctx, "linked", lease: false)?
  let linked = fp"{f.root}/.work/tmp/linked"
  linked.symlink(to: f.source)
  var record = config_record(f)?
  record.scratch = linked.display()
  record.output = f"{linked}/report.json"
  refused(scenario.parse_config(record, f.root), "Tokei scenario scratch is unavailable or linked")
  record = config_record(f)?
  fp"{f.scratch}/reports".symlink(to: f.source)
  record.output = f"{f.scratch}/reports/report.json"
  refused(scenario.parse_config(record, f.root), "Tokei scenario report parent is unavailable or linked")
}

test test_line_counts_report_rust_differences_and_reject_invalid_counts { |ctx|
  let root = test.temp_dir(ctx, name: "counts")?
  let xsh = fp"{root}/xsh-counts.json"
  let tokei = fp"{root}/tokei-counts.json"
  xsh.write(json.encode({Rust: {code: 8, comments: 3, blanks: 2}})?)
  tokei.write(json.encode({Rust: {code: 10, comments: 2, blanks: 2}})?)
  let counts = scenario.line_counts(xsh, tokei)?
  assert counts.xsh == scenario.Counts(code: 8, comments: 3, blanks: 2)
  assert counts.tokei == scenario.Counts(code: 10, comments: 2, blanks: 2)
  assert counts.xsh_minus_tokei == scenario.Counts(code: -2, comments: 1, blanks: 0)
  tokei.write(json.encode({Rust: {code: true, comments: 2, blanks: 2}})?)
  refused(scenario.line_counts(xsh, tokei), "tokei Rust line counts are unavailable or invalid")
  tokei.write(json.encode({Rust: {code: -1, comments: 2, blanks: 2}})?)
  refused(scenario.line_counts(xsh, tokei), "tokei Rust line counts are unavailable or invalid")
  xsh.write(json.encode({Total: {}})?)
  refused(scenario.line_counts(xsh, tokei), "xsh Rust line counts are unavailable or invalid")
}

test test_fake_products_run_offline_and_reconcile_exact_rust_file_set { |ctx|
  let f = fixture(ctx, "observe")?
  let c = config(f)?
  let admitted = observe(f, c)?
  assert admitted.command == ["perf-gate-ready", "-s", f.scratch.display()]
  assert admitted.exit_code == 0 and admitted.stdout == "ready\n" and admitted.stderr == ""
  assert log_lines(fp"{f.tools}/ready.log")?.len() == 1
  let calls = log_lines(fp"{f.tools}/docker.log")?
  let launches = [line for line in calls if line.starts_with("run ")]
  assert launches.len() == 1, calls.join("\n")
  let launch = launches[0]
  for fragment in [
    "--platform linux/arm64",
    "--network none",
    "--read-only",
    "--init",
    "--cpus=2",
    "--memory=4g",
    "--memory-swap=4g",
    "--label org.xsh.final-performance.stage=adapter",
    "--env XSH_PREPARED_CACHE=off",
  ] {
    assert fragment in launch, fragment
  }

  let projection = fp"{f.root}/projection"
  let work = fp"{f.root}/work"
  for {entry, readonly} in [
    {entry: f.xsh, readonly: true},
    {entry: f.tokei, readonly: true},
    {entry: projection, readonly: true},
    {entry: f.source, readonly: true},
    {entry: f.rt.driver, readonly: true},
    {entry: work, readonly: false},
  ] {
    assert scenario.mount(entry, readonly)? in launch, f"{entry}"
  }

  # Each owned container was inspected after the run; the fence was lifted and
  # the owned directory removed only then.
  assert [line for line in calls if line.starts_with("ps ")].len() == 1
  assert lease_clear(f)?
  assert f.scratch.glob("adapter-*")?.is_empty()
  let result = corpus.reconcile(
    f.source,
    projection,
    fp"{work}/xsh.json",
    fp"{work}/tokei.json",
    revision: f.revision,
    min_files: 1,
  )?
  assert result.exact and result.expected_files == 1
}

test test_unavailable_admission_rejects_before_container_launch { |ctx|
  let f = fixture(ctx, "admission")?
  fp"{f.tools}/deny".write("")
  refused(observe(f, config(f)?), "focused resource admission unavailable: no capacity")
  assert log_lines(fp"{f.tools}/docker.log")?.is_empty()
  assert lease_clear(f)?
}

test test_observation_requires_the_native_lease { |ctx|
  let f = fixture(ctx, "unleased", lease: false)?
  refused(observe(f, config(f)?), "container execution requires the original native lease")
  assert log_lines(fp"{f.tools}/ready.log")?.is_empty()
}

test test_image_with_another_id_is_refused_before_launch { |ctx|
  let f = fixture(ctx, "image")?
  fp"{f.tools}/image-id".write("sha256:other\n")
  refused(observe(f, config(f)?), "Docker resolved a different focused image ID")
  assert ! ("run " in fp"{f.tools}/docker.log".read_text()?)
  assert lease_clear(f)?
}

test test_qualify_publishes_bound_products_source_and_exact_admission { |ctx|
  let f = fixture(ctx, "qualify")?
  let c = config(f)?
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  let report = env ({PATH: f"{f.tools}:{search}"}) { scenario.qualify(c, f.rt)? }?
  assert report.source_commit == f.revision and report.source_tree == f.tree
  assert report.source_digest == source_digest
  assert report.products.xsh.sha256 == scenario.owned_digest(f.xsh)?
  assert report.products.xsh.bytes == fs.stat(f.xsh)?.size and report.products.xsh.mode == 0o755
  assert report.products.tokei.sha256 == scenario.owned_digest(f.tokei)?
  assert report.tokei_reference.binary_sha256 == report.products.tokei.sha256
  assert report.resource_admission.command == ["perf-gate-ready", "-s", f.scratch.display()]
  assert report.p0_qualification == "unqualified" and report.performance_status == "not-measured"
  assert report.corpus.files == 1 and report.corpus.revision == f.revision
  assert report.rust_line_counts.xsh_minus_tokei == scenario.Counts(code: -2, comments: 1, blanks: 0)
  let published = json.decode(fp"{f.scratch}/report.json".read_text()?)?.require(Record)?
  assert published.require(scenario.Report)? == report
  assert fp"{f.scratch}/report.json".read_text()?.ends_with("}\n")
  assert fs.stat(fp"{f.scratch}/report.json")?.mode % 0o1000 == 0o600
  # Only the report remains in scratch.
  assert f.scratch.glob("*")? == [fp"{f.scratch}/report.json"]
  let again: Result[scenario.Report, Error] = env ({PATH: f"{f.tools}:{search}"}) { scenario.qualify(c, f.rt) }?
  refused(again, "Tokei scenario report path must be fresh under owned scratch")
}

test test_qualify_refuses_a_source_that_differs_from_the_gate_selection { |ctx|
  let f = fixture(ctx, "selection")?
  var record = config_record(f)?
  record.gate_binding.source_digest = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
  let c = scenario.parse_config(record, f.root)?
  refused(scenario.qualify(c, f.rt), "source differs from gate selection")
  record = config_record(f, xsh_digest: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")?
  refused(scenario.qualify(scenario.parse_config(record, f.root)?, f.rt), "XSH product differs from gate binding")
  record = config_record(f)?
  record.tree = f.revision
  refused(
    scenario.qualify(scenario.parse_config(record, f.root)?, f.rt),
    "source commit or tree differs from focused configuration",
  )
  assert ! exists(fp"{f.scratch}/report.json")?
}

test test_incomplete_reconciliation_does_not_publish_a_success_report { |ctx|
  let f = fixture(ctx, "partial")?
  # The reference skips every file of the corpus.
  f.tokei.write(
    fake_tokei(scenario.TOKEI_VERSION).replace("find . -name '*.rs'", with: "find . -name '*.none'"),
    mode: 0o755,
  )
  let c = config(f)?
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  let attempt: Result[scenario.Report, Error] = env ({PATH: f"{f.tools}:{search}"}) { scenario.qualify(c, f.rt) }?
  refused(attempt, "XSH and Tokei selected file sets differ from pinned Rust corpus")
  assert ! exists(fp"{f.scratch}/report.json")?
}

test test_wrong_reference_version_fails_observation { |ctx|
  let f = fixture(ctx, "version")?
  f.tokei.write(fake_tokei("tokei 15.0.0"), mode: 0o755)
  refused(
    observe(f, config(f)?),
    "Tokei scenario observation failed: status=1, stderr=b\"unexpected Tokei version: 'tokei 15.0.0'\\n\"",
  )
  assert lease_clear(f)?
}

test test_oversized_child_output_is_capped_and_child_is_stopped { |ctx|
  let f = fixture(ctx, "oversized")?
  let marker = fp"{f.root}/finished"
  f.tokei.write(
    f"#!/bin/sh\nif [ \"$1\" = --version ]; then\n  yes xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx\n  echo finished > {marker}\n  exit 0\nfi\nexit 1\n",
    mode: 0o755,
  )
  refused(observe(f, config(f)?), "exceeded its 16777216-byte limit")
  time.sleep(200ms)
  assert ! exists(marker)?
  assert lease_clear(f)?
}

# Runs `source` with `args` and asserts its exact status, stdout and stderr.
proc expect_exact(
  ctx: TestContext,
  source: Str,
  status: Int,
  args: List[Str],
  stdout = "",
  stderr = "",
) [fs, process, error] {
  let result = test.expect(ctx, source, status, args:)?
  assert result.stdout == stdout, result.stdout
  assert result.stderr == stderr, result.stderr
}

test test_cli_rejects_missing_config_as_incomplete { |ctx|
  let root = test.temp_dir(ctx, name: "cli")?
  let missing = fp"{root}/missing-config"
  let source = f"use performance.tokei_case\nexit tokei_case.run_main(args, tokei_case.default_runtime(p\"{root}\"))?\n"
  let usage = "usage: tokei_scenario.xsh [-h] --config CONFIG\n"
  expect_exact(
    ctx,
    source,
    2,
    ["--config", missing.display()],
    stderr: f"tokei-rust-correctness: incomplete\nReason: [Errno 2] No such file or directory: '{missing}'\nPerformance: not measured\nFull cohort: not run\n",
  )
  expect_exact(
    ctx,
    source,
    2,
    [],
    stderr: usage + "tokei_scenario.xsh: error: the following arguments are required: --config\n",
  )
  expect_exact(
    ctx,
    source,
    2,
    ["--config"],
    stderr: usage + "tokei_scenario.xsh: error: argument --config: expected one argument\n",
  )
  expect_exact(
    ctx,
    source,
    2,
    ["--conf=x", "extra"],
    stderr: usage + "tokei_scenario.xsh: error: unrecognized arguments: extra\n",
  )
  expect_exact(
    ctx,
    source,
    0,
    ["-h"],
    stdout: usage + "\noptions:\n  -h, --help       show this help message and exit\n  --config CONFIG\n",
  )
  let duplicated = fp"{root}/config.json"
  duplicated.write("{\"schema\": 1, \"schema\": 1}")
  expect_exact(
    ctx,
    source,
    2,
    ["--config", duplicated.display()],
    stderr: "tokei-rust-correctness: incomplete\nReason: duplicate JSON field: schema\nPerformance: not measured\nFull cohort: not run\n",
  )
}

# A TERM during the container run prints the cancellation, and the defers
# stop the owned container, lift the lease fence and remove the owned
# directory before the script exits 143.
test test_term_during_observation_cleans_up_owned_container { |ctx|
  let f = fixture(ctx, "cancel", lease: false)?
  let hang = fp"{f.tools}/hang.pid"
  f.tokei.write(f"#!/bin/sh\necho $$ > {hang}\nexec sleep 30\n", mode: 0o755)
  let config_file = fp"{f.root}/config.json"
  config_file.write(json.encode(config_record(f)?)?)
  let runner = fp"{f.root}/runner.xsh"
  runner.write(
    f"use performance.tokei_case\n\non TERM [io] {{\n  let _ = io.write_stderr(tokei_case.cancelled_text(15))\n  exit 143\n}}\n\nproc main(...argv: List[Str]) [fs, net, process, io, time, env, error] {{\n  let rt = tokei_case.Runtime(adapter_root: p\"{f.root}\", driver: p\"{f.rt.driver}\", corpus_revision: \"{f.revision}\", corpus_min_files: 1, lease: null)\n  exit tokei_case.run_main(argv, rt)?\n}}\n",
  )
  let module_path = ctx.file.resolve()?.parent().parent().display()
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  let stderr = fp"{f.root}/runner.stderr"
  let command = process.command_argv(
    "env",
    [
      "env",
      f"XSH_MODULE_PATH={module_path}",
      f"PATH={f.tools}:{search}",
      ctx.xsh_bin,
      runner,
      "--",
      "--config",
      config_file,
    ],
    stderr:,
  )
  let child = spawn command?
  wait until exists(hang) within 20s every 50ms

  let pid = hang.read_text()?.trim() as Int
  process.kill(child.pid, "TERM")
  guard let done = process.wait_timeout([child], 20s)? else {
    let _ = process.kill(pid, "KILL")
    fail "the cancelled scenario did not exit"
  }
  assert done.status.exit_code()? == 143
  assert stderr.read_text()? == "tokei-rust-correctness: cancelled\nReason: SIGTERM\n"
  wait until ! pid_alive(pid) within 5s every 50ms
  let calls = log_lines(fp"{f.tools}/docker.log")?
  assert "stop --time 3 feedfacefeedface" in calls, calls.join("\n")
  assert "rm --force feedfacefeedface" in calls, calls.join("\n")
  let native = fp"{f.source}/.work/consolidation/infra/native-suite.lock"
  assert native.read_bytes()?.is_empty() and ! exists(leases.marker_path(native))?
  assert f.scratch.glob("adapter-*")?.is_empty()
  assert ! exists(fp"{f.scratch}/report.json")?
}

test test_bytes_repr_matches_python { |_|
  assert scenario.bytes_repr(b"a'b\\\n\t\0\xff") == "b\"a'b\\\\\\n\\t\\x00\\xff\""
  assert scenario.bytes_repr(b"a'\"b") == "b'a\\'\"b'"
  assert scenario.bytes_repr(b"plain") == "b'plain'"
  assert scenario.cancelled_text(15) == "tokei-rust-correctness: cancelled\nReason: SIGTERM\n"
  assert scenario.cancelled_text(2) == "tokei-rust-correctness: cancelled\nReason: SIGINT\n"
}
