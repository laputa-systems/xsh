use leases
use performance.check
use performance.consolidation_fixtures as consolidation
use performance.focused_case as focused
use performance.focused_diagnostics as diagnostics
use performance.resources
use performance.tokei_case as tokei

# A focused fixture: a committed source checkout whose working tree is dirty,
# the generated 2048-row fixtures, a product that runs the product under test,
# fake `docker` and `perf-gate-ready` commands on a directory that the tests put on
# PATH, and the runtime that binds them. The tools keep their state in files
# of `tools`: see `fake_docker`.
type Fixture = {
  root: Path,
  repo: Path,
  source: Path,
  revision: Str,
  tree: Str,
  scratch: Path,
  fixtures: Path,
  tools: Path,
  xsh: Path,
  rt: focused.Runtime,
}

const identity = ["-c", "user.email=test@example.invalid", "-c", "user.name=Focused Test"]
const source_digest = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
const image = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
const script = "bench/consolidation/xsh/json.xsh"
const PRESSURE = "some avg10=0.00 avg60=0.00 avg300=0.00 total=11\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=4\n"
const container_id = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

# The gate's source observer: the digest in the file `digest` beside the checkout.
const gate_source = r"""
proc main() [fs, io, error] {
  print fp"../digest".read_text()?.trim()
}
"""

# `docker`. Its calls are logged in `log`; the files of the state directory
# shape it: `image-id` and `volumes` answer the image inspection, `canned`
# is what a container run prints instead of running its command, `mutate` is a
# shell script that runs when the container ends, `run-sleep` makes the run
# wait that many seconds for a TERM (`swap-marker` then replaces the lease marker
# on the TERM), `sticky` keeps the container after `rm`. A run keeps its
# arguments one per line in `args`, the lease text it saw in `during` and, when
# the lease marker existed, `marker-present`; `lease` and `marker` name them.
const fake_docker = r"""
id=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
echo "$*" >> "$state/log"
command="$1"
shift
case "$command" in
image)
  case "$2" in
  --format={{.Id}}) cat "$state/image-id" 2>/dev/null || printf '%s\n' "$3" ;;
  *) cat "$state/volumes" 2>/dev/null || printf 'null\n' ;;
  esac
  exit 0
  ;;
run)
  : > "$state/args"
  : > "$state/labels"
  for word in "$@"; do printf '%s\n' "$word" >> "$state/args"; done
  cwd=.
  while [ "$#" -gt 0 ]; do
    case "$1" in
    --cidfile) cidfile="$2"; shift 2 ;;
    --label) printf '%s\n' "$2" >> "$state/labels"; shift 2 ;;
    --env) export "$2"; shift 2 ;;
    -w) cwd="$2"; shift 2 ;;
    sha256:*) shift; break ;;
    *) shift ;;
    esac
  done
  : > "$state/present"
  printf '%s' "$id" > "$cidfile"
  if [ -e "$state/lease" ]; then
    cat "$(cat "$state/lease")" > "$state/during"
    if [ -e "$(cat "$state/marker")" ]; then : > "$state/marker-present"; fi
  fi
  if [ -e "$state/run-sleep" ]; then
    sleep "$(cat "$state/run-sleep")" &
    pid=$!
    trap 'echo terminated >> "$state/log"; kill "$pid"; if [ -e "$state/swap-marker" ]; then rm -f "$(cat "$state/marker")"; : > "$(cat "$state/marker")"; fi; exit 143' TERM
    : > "$state/run-ready"
    wait "$pid"
  fi
  if [ -e "$state/canned" ]; then
    cat "$state/canned"
    status=0
  else
    cd "$cwd" || exit 125
    "$@"
    status=$?
  fi
  if [ -e "$state/mutate" ]; then sh "$state/mutate"; fi
  exit "$status"
  ;;
ps)
  if [ -e "$state/present" ]; then echo "$id"; fi
  exit 0
  ;;
inspect)
  if [ -e "$state/present" ]; then
    owner=$(sed -n 's/^org.xsh.final-performance.owner=//p' "$state/labels" | head -n 1)
    stage=$(sed -n 's/^org.xsh.final-performance.stage=//p' "$state/labels" | head -n 1)
    printf '[{"Id": "%s", "Config": {"Labels": {"org.xsh.final-performance.owner": "%s", "org.xsh.final-performance.stage": "%s"}}}]\n' "$1" "$owner" "$stage"
    exit 0
  fi
  echo "Error: No such object: $1" >&2
  exit 1
  ;;
stop) echo "$3"; exit 0 ;;
rm)
  if [ ! -e "$state/sticky" ]; then rm -f "$state/present"; fi
  echo "$2"
  exit 0
  ;;
esac
echo "unexpected docker command: $command" >&2
exit 2
"""

# `perf-gate-ready`: logs its arguments in `ready.log`, and with a `deny` file
# reports that memory is below the reserve.
const fake_ready = r"""
echo "$*" >> "$state/ready.log"
if [ -e "$state/deny" ]; then
  echo 'memory below reserve' >&2
  exit 75
fi
echo 'load=31.9 mem_free_pct=63'
"""

proc git(repo: Path, arguments: List[Str]) [process, error] {
  run git -C $repo @identity @arguments
}

proc git_text(repo: Path, arguments: List[Str]) [process, error] -> Result[Str, Error] {
  let output = run.text git -C $repo @identity @arguments
  Ok(output.trim())
}

# The checkout that holds the tests: dev/tests/FILE is two levels below it.
proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

# A fixture. Its adapter checkout is its own root, unless `adapter` names a
# checkout whose `.work/tmp` then holds the scratch directory.
proc fixture(
  ctx: TestContext,
  name: Str,
  lease = true,
  adapter: Path? = null,
) [fs, process, error] -> Result[Fixture, Error] {
  let root = test.temp_dir(ctx, name:)?.resolve()?
  let repo = repository(ctx)?
  let source = fp"{root}/source"
  source.mkdir()
  run git init -q $source
  fp"{source}/.gitignore".write(".work/\n")
  fp"{source}/bench/consolidation/xsh".mkdir()
  fp"{repo}/{script}".copy(to: fp"{source}/{script}")
  fp"{source}/dev".mkdir()
  fp"{source}/dev/gate_source.xsh".write(gate_source)
  git(source, ["add", "."])
  git(source, ["commit", "-qm", "initial"])
  let revision = git_text(source, ["rev-parse", "HEAD"])?
  let head_tree = git_text(source, ["rev-parse", r"HEAD^{tree}"])?
  # The working tree differs from the commit; a comment keeps it a program.
  let committed = fp"{source}/{script}"
  committed.write(committed.read_text()? + "# working tree edit\n")
  fp"{root}/digest".write(source_digest + "\n")
  let base = adapter ?? root
  let scratch = fp"{base}/.work/tmp/focused-{root.name()}"
  scratch.mkdir()
  let fixtures = fp"{root}/fixtures"
  consolidation.generate(fp"{fixtures}/2048")
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/docker".write(f"#!/bin/sh\nstate='{tools}'\n" + fake_docker, mode: 0o755)
  fp"{tools}/perf-gate-ready".write(f"#!/bin/sh\nstate='{tools}'\n" + fake_ready, mode: 0o755)
  let xsh = fp"{root}/xsh"
  xsh.write(f"#!/bin/sh\nexec {ctx.xsh_bin} \"$@\"\n", mode: 0o755)
  let held = if lease { leases.native_lease(source)? } else { null }
  let rt = focused.Runtime(
    adapter_root: base,
    driver: fp"{repo}/dev/performance/focused_driver.xsh",
    module_root: fp"{repo}/dev",
    timeout_seconds: 120,
    lease: held,
  )
  Ok(Fixture(root:, repo:, source:, revision:, tree: head_tree, scratch:, fixtures:, tools:, xsh:, rt:))
}

proc config_value(
  f: Fixture,
  top: Map[Any] = {},
  binding: Map[Any] = {},
  measurement: Map[Any] = {},
) [fs, error] -> Result[Map[Any], Error] {
  var gate: Map[Any] = {source_digest: source_digest, product_digest: check.owned_digest(f.xsh)?, product_mode: 0o755}
  for {key, value} in binding { gate[key] = value }
  var measured: Map[Any] = {fixtures: f.fixtures.display(), output: fp"{f.scratch}/report.json".display()}
  for {key, value} in measurement { measured[key] = value }
  var value: Map[Any] = {
    schema: 1,
    image_id: image,
    platform: "linux/arm64",
    source_root: f.source.display(),
    commit: f.revision,
    tree: f.tree,
    xsh: f.xsh.display(),
    scratch: f.scratch.display(),
    measurement: measured,
    gate_binding: gate,
  }
  for {key, value: replacement} in top { value[key] = replacement }
  Ok(value)
}

proc config(f: Fixture) [fs, error] -> Result[focused.Config, Error] {
  focused.parse_config(config_value(f)?, f.rt.adapter_root)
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

# How many containers the fake started.
proc launches(f: Fixture) [fs, error] -> Result[Int, Error] {
  Ok([line for line in log_lines(fp"{f.tools}/log")? if line.starts_with("run ")].len())
}

proc lease_clear(f: Fixture) [fs, error] -> Result[Bool, Error] {
  guard let lease = f.rt.lease else { return Ok(true) }
  Ok(lease.native.read_bytes()?.is_empty() and ! exists(leases.marker_path(lease.native))?)
}

# Tells the fake `docker` where the lease and its marker are.
proc watch_lease(f: Fixture) [fs, error] {
  let native = fp"{f.source}/.work/consolidation/infra/native-suite.lock"
  fp"{f.tools}/lease".write(native.display())
  fp"{f.tools}/marker".write(leases.marker_path(native).display())
  Ok()
}

# Whether the arguments hold the option `flag`, followed by `value`.
pure follows(args: List[Str], flag: Str, value: Str) -> Bool {
  [position for position in range(args.len() - 1) if args[position] == flag and args[position + 1] == value].len() == 1
}

# The container driver's answer: a passing run of the case's expected output
# and the diagnostics.
proc driver_answer(f: Fixture, row: Map[Any] = {}, diagnostics: Map[Any]? = null) [fs, error] -> Result[Str, Error] {
  var workload: Map[Any] = {
    status: 0,
    timed_out: false,
    stderr_base64: "",
    effects: {},
    stdout_base64: fp"{f.fixtures}/2048/expected/json".read_bytes()?.base64(),
  }
  for {key, value} in row { workload[key] = value }
  json.encode({workload: workload, resource_diagnostics: diagnostics ?? diagnostic(true)})
}

proc canned(f: Fixture, row: Map[Any] = {}, diagnostics: Map[Any]? = null) [fs, error] {
  fp"{f.tools}/canned".write(driver_answer(f, row, diagnostics)?)
}

# The qualification with the fakes on PATH, as the failure or report it gives.
proc qualify(
  f: Fixture,
  c: focused.Config,
  case_name = "json-n",
) [fs, process, env, time, error, io] -> Result[Result[focused.Report, Error], Error] {
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  env ({PATH: f"{f.tools}:{search}"}) { focused.qualify(c, case_name, f.rt) }
}

pure missing() -> Map[Any] {
  let value: Map[Any] = {availability: "unsupported", reason: "counter unavailable"}
  value
}

# A window of the diagnostics as the driver reports it: `complete` or not,
# with `oom_kill` kills in the memory events.
pure observation(complete: Bool, oom_kill = 0) -> Map[Any] {
  let init: List[Union[Str, Int]] = ["container_init", 1]
  let driver: List[Union[Str, Int]] = ["xsh_driver", 1]
  let workload: List[Union[Str, Int]] = ["xsh_workload", 1]
  let workers = [init, driver, workload]
  let events: Map[Any] = {oom: 0, oom_kill: oom_kill, oom_group_kill: 0}
  let violations = if oom_kill > 0 { [f"memory.events oom_kill increased by {oom_kill}"] } else { [] }
  let pressure: Map[Any] = {some: 0, full: 0}
  {
    scope: diagnostics.SCOPE,
    identity: {device: 1, inode: 2, namespace_inode: 3, membership: "/case"},
    memory_events_hierarchical: complete,
    pressure_accounting_enabled: if complete { true } else { missing() },
    memory_peak_sample_bytes: 65536,
    cpu_usage_ns: if complete { 12000 } else { missing() },
    cpu_throttled_ns: 0,
    cpu_throttled_periods: 0,
    cpu_max: "200000 100000",
    memory_max: "4194304",
    cpuset_cpus_effective: "0-3",
    memory_events_delta: events,
    pressure_stall_us: {cpu: pressure, memory: if complete { pressure } else { missing() }, io: pressure},
    declared_workers: workers,
    observed_cgroup_tasks_peak: 3,
    observed_cgroup_tasks_current: 2,
    observer_peak_rss_bytes: 8192,
    memory_stat_boundary: {anon: 4096, file: 2048},
    violations: violations,
    telemetry_complete: complete,
  }
}

pure envelope(status: Str, observed: Any) -> Map[Any] {
  {schema: 1, authority: "diagnostic_only", scope: diagnostics.SCOPE, status: status, observation: observed}
}

# A diagnostic payload as the driver reports it.
pure diagnostic(complete: Bool, oom_kill = 0) -> Map[Any] {
  envelope(if complete { "complete" } else { "incomplete" }, observation(complete, oom_kill))
}

test test_dirty_workload_qualifies_only_its_behavior_and_labels_limits { |ctx|
  let f = fixture(ctx, "dirty")?
  watch_lease(f)
  canned(f)
  let c = config(f)?
  let report = (qualify(f, c)?)?
  assert report.correctness_complete and report.cleanup_complete
  assert ! report.full_cohort_run and ! report.performance_complete and ! report.timing_complete
  assert report.product_source_binding == "gate-prepared-product-bound-to-source-snapshot"
  assert report.gate_binding == focused.GateBinding(
    source_digest:,
    product_digest: c.product_digest,
    product_mode: 0o755,
  )
  assert report.performance_status == "not-measured"
  assert script in report.tested_source.keys()
  assert report.product.sha256 == check.owned_digest(f.xsh)?
  assert report.source_commit == f.revision and report.source_tree == f.tree and report.image_id == image
  let published = check.read_json(c.output)?
  assert json.encode(published.require(focused.Report)?)? == json.encode(report)?
  assert c.output.read_text()?.ends_with("}\n")
  assert fs.stat(c.output)?.mode % 0o1000 == 0o600
  # Only the report remains in scratch, and the lease is not fenced any more.
  assert f.scratch.glob("*")? == [c.output]
  assert lease_clear(f)?
  # The launch ran under the fence, offline, with one writable mount.
  assert fp"{f.tools}/during".read_text()?.starts_with(leases.UNRESOLVED_PREFIX)
  assert exists(fp"{f.tools}/marker-present")?
  let args = fp"{f.tools}/args".read_lines()?
  assert follows(args, "--platform", "linux/arm64") and follows(args, "--network", "none")
  assert "--read-only" in args and "--init" in args and image in args
  let mounts = [args[position + 1] for position in range(args.len() - 1) if args[position] == "--mount"]
  let writable = [mount for mount in mounts if ! mount.ends_with(",readonly")]
  assert writable.len() == 1
  assert writable[0].starts_with("type=bind,src=") and "/work,dst=" in writable[0]
  assert f"type=bind,src={f.scratch},dst={f.scratch}" not in mounts
  assert f"type=bind,src={f.xsh},dst={f.xsh},readonly" in mounts
  assert "-v" not in args
}

test test_workload_runs_in_the_driver_and_the_report_binds_the_real_observation { |ctx|
  # Nothing is canned: the fake container runs the real driver with the
  # product wrapper, the committed workload's own program, and the fixtures.
  let f = fixture(ctx, "driver")?
  watch_lease(f)
  let c = config(f)?
  let report = (qualify(f, c)?)?
  let expected = fp"{f.fixtures}/2048/expected/json".read_bytes()?
  assert report.oracle == focused.Oracle(
    status: 0,
    stdout_sha256: hash.sha256(expected).hex(),
    stderr_bytes: 0,
    effects: {},
  )
  let observed = report.resource_diagnostics.require(Map[Any])?
  assert diagnostics.checked(observed) == observed
  assert observed["authority"] == "diagnostic_only" and observed["scope"] == diagnostics.SCOPE
  assert observed["status"] in ["complete", "incomplete"]
  let args = fp"{f.tools}/args".read_lines()?
  assert f.rt.driver.display() in args and "--" in args
  assert follows(args, "--env", f"XSH_MODULE_PATH={f.rt.module_root}")
  assert follows(args, "--env", "XSH_PREPARED_CACHE=off")
  assert follows(args, "-w", f.source.display())
  assert lease_clear(f)?
}

# The JSON object that `text` holds.
proc object(text: Str) [error] -> Result[Map[Any], Error] {
  json.decode(text)?.require()
}

# The record without its field `name`.
proc without(table: Map[Any], name: Str) -> Map[Any] {
  var result: Map[Any] = {}
  for {key, value} in table {
    result[key] = value unless key == name
  }

  result
}

test test_config_requires_explicit_full_immutable_image_digest { |ctx|
  let f = fixture(ctx, "image-digest", lease: false)?
  let root = f.rt.adapter_root
  let value = config_value(f)?
  assert focused.parse_config(value, root)?.image_id == image
  refused(focused.parse_config(without(value, "image_id"), root), "focused config: expected fields")
  for tagged in [
    "pyramid:latest",
    "sha256:abc",
    "sha256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
  ] {
    refused(focused.parse_config(config_value(f, top: {image_id: tagged})?, root), "explicit full sha256 digest")
  }

  let special = focused.parse_config(config_value(f, binding: {product_mode: 0o4755})?, root)?
  assert special.product_mode == 0o4755
  let zeros = "000000000000000000000000000000000000000000000000000000000000000"
  for malformed in [
    f"{{\"source_digest\": \"tag\"}}",
    f"{{\"product_digest\": \"{zeros}\"}}",
    "{\"product_mode\": true}",
    "{\"product_mode\": 4096}",
  ] {
    match focused.parse_config(config_value(f, binding: object(malformed)?)?, root) {
      Ok(_) => assert false, f"{malformed} must be refused"
      Err(_) => {}
    }
  }

  refused(focused.parse_config(config_value(f, top: {schema: 2})?, root), "unsupported focused config schema")
  refused(
    focused.parse_config(config_value(f, top: {platform: "linux/riscv64"})?, root),
    "platform must be linux/amd64 or linux/arm64",
  )
  refused(
    focused.parse_config(config_value(f, top: {commit: f.revision.upper()})?, root),
    "commit must be a full lowercase Git ID",
  )
  refused(
    focused.parse_config(config_value(f, top: {scratch: f.root.display()})?, root),
    "scratch must be under the adapter checkout .work/tmp",
  )
  refused(
    focused.parse_config(config_value(f, measurement: {output: f"{f.root}/report.json"})?, root),
    "output must be under owned scratch",
  )
  refused(focused.parse_config(config_value(f, top: {xsh: "relative/xsh"})?, root), "absolute")
}

test test_gate_selection_and_product_binding_must_match_before_container_launch { |ctx|
  let different = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
  for {binding, message} in [
    {binding: f"{{\"source_digest\": \"{different}\"}}", message: "source differs from gate selection"},
    {binding: f"{{\"product_digest\": \"{different}\"}}", message: "product differs from gate preparation"},
    {binding: "{\"product_mode\": 448}", message: "product differs from gate preparation"},
  ] {
    let f = fixture(ctx, "binding", lease: true)?
    let c = focused.parse_config(config_value(f, binding: object(binding)?)?, f.rt.adapter_root)?
    refused(qualify(f, c)?, message)
    assert log_lines(fp"{f.tools}/log")?.is_empty()
    assert log_lines(fp"{f.tools}/ready.log")?.is_empty()
    assert lease_clear(f)?
    assert ! exists(c.output)?
  }
}

test test_docker_resolved_local_image_id_must_match_before_container_launch { |ctx|
  let f = fixture(ctx, "image-id", lease: false)?
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  for volumes in ["null\n", "{}\n"] {
    fp"{f.tools}/volumes".write(volumes)
    fp"{f.tools}/log".write("")
    env ({PATH: f"{f.tools}:{search}"}) { tokei.verify_image_id(image) }
    assert fp"{f.tools}/log".read_lines()? == [
      f"image inspect --format={{{{.Id}}}} {image}",
      f"image inspect --format={{{{json .Config.Volumes}}}} {image}",
    ]
  }

  fp"{f.tools}/image-id".write("sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n")
  let attempt: Result[Unit, Error] = env ({PATH: f"{f.tools}:{search}"}) { tokei.verify_image_id(image) }?
  refused(attempt, "different focused image ID")
}

test test_declared_image_volumes_reject_before_container_launch { |ctx|
  let f = fixture(ctx, "volumes")?
  let c = config(f)?
  let ready = focused.qualified_case(c, "json-n")?
  let work = fp"{f.scratch}/work"
  work.mkdir()
  fp"{f.tools}/volumes".write("{\"persisted\":{}}\n")
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  let attempt: Result[focused.Observed, Error] = env ({PATH: f"{f.tools}:{search}"}) {
    focused.observe(c, ready.case, work, f.rt)
  }?
  refused(attempt, "declares writable volumes")
  assert launches(f)? == 0
  assert lease_clear(f)?
}

# A fake `/proc` and cgroup2 tree, as the resource tests build it: the process
# belongs to `/case` of a cgroup2 mount at `cgroup`.
type Tree = {root: Path, cgroup: Path, group: Path, proc_root: Path}

proc tree(ctx: TestContext) [fs, error] -> Result[Tree, Error] {
  let root = fp"{ctx.temp_root}/cgroups"
  let cgroup = fp"{root}/cgroup"
  let group = fp"{cgroup}/case"
  let proc_root = fp"{root}/proc"
  group.mkdir()
  fp"{proc_root}/self/ns".mkdir()
  fp"{proc_root}/self/ns/cgroup".write("")
  fp"{proc_root}/self/cgroup".write("0::/case\n")
  fp"{proc_root}/self/mountinfo".write(f"42 1 0:42 / {cgroup} rw - cgroup2 cgroup2 rw\n")
  fp"{proc_root}/self/status".write("VmRSS:\t8 kB\nVmHWM:\t12 kB\n")
  let values: Map[Str] = {
    "memory.peak": "65536",
    "memory.current": "32768",
    "memory.max": "4194304",
    "cgroup.pressure": "1",
    "memory.stat": "anon 16384\nfile 8192\nkernel 8192\n",
    "memory.events": "oom 0\noom_kill 0\noom_group_kill 0\n",
    "cpu.stat": "usage_usec 100\nuser_usec 60\nsystem_usec 40\nnr_periods 3\nnr_throttled 1\nthrottled_usec 7\n",
    "cpu.max": "200000 100000",
    "cpuset.cpus.effective": "0-3",
    "pids.current": "2",
    "pids.peak": "4",
    "cpu.pressure": PRESSURE,
    "memory.pressure": PRESSURE,
    "io.pressure": PRESSURE,
  }
  for {key, value} in values {
    fp"{group}/{key}".write(value)
  }

  Ok(Tree(root:, cgroup:, group:, proc_root:))
}

# The value of the field `name` of a decoded object.
proc at(value: Any, name: Str) [error] -> Result[Any, Error] {
  Ok(value.require(Map[Any])?.get(name) ?? null)
}

test test_container_window_keeps_unavailable_values_explicit { |ctx|
  let t = tree(ctx)?
  fp"{t.group}/cpu.stat".remove()
  fp"{t.group}/memory.pressure".remove()
  let before = resources.capture(t.proc_root)?
  let after = resources.capture(t.proc_root)?
  let window = diagnostics.diagnostic(before, after)?
  assert at(window, "authority")? == "diagnostic_only"
  assert at(window, "scope")? == diagnostics.SCOPE
  assert at(window, "status")? == "incomplete"
  let observed = at(window, "observation")?
  assert at(observed, "telemetry_complete")? == false
  assert at(observed, "declared_workers")? == json.decode(
    "[[\"container_init\", 1], [\"xsh_driver\", 1], [\"xsh_workload\", 1]]",
  )?
  let usage = at(observed, "cpu_usage_ns")?
  assert at(usage, "availability")? == "unsupported"
  assert "cpu.stat" in at(usage, "reason")?.require(Str)?
  let memory = at(at(observed, "pressure_stall_us")?, "memory")?
  assert at(memory, "availability")? != null
  assert diagnostics.checked(window) == window
}

test test_identity_change_is_diagnostic_and_does_not_discard_the_workload_result { |ctx|
  let t = tree(ctx)?
  let before = resources.capture(t.proc_root)?
  fp"{t.proc_root}/self/cgroup".write("0::/other\n")
  fp"{t.cgroup}/other".mkdir()
  let after = resources.capture(t.proc_root)?
  let window = diagnostics.diagnostic(before, after)?
  assert at(window, "authority")? == "diagnostic_only"
  assert at(window, "status")? == "incomplete"
  assert at(window, "reason")? == "cgroup identity changed during the case"
  assert "observation" not in window.require(Map[Any])?.keys()
  assert diagnostics.checked(window) == window
}

test test_incomplete_resource_diagnostics_do_not_gate_correctness_or_claim_performance { |ctx|
  let f = fixture(ctx, "incomplete")?
  let incomplete = diagnostic(false)
  canned(f, diagnostics: incomplete)
  let report = (qualify(f, config(f)?)?)?
  assert report.correctness_complete and ! report.performance_complete and ! report.timing_complete
  assert json.encode(report.resource_diagnostics)? == json.encode(incomplete)?
  assert json.encode(check.read_json(fp"{f.scratch}/report.json")?)? == json.encode(report)?
}

test test_malformed_resource_diagnostics_are_reported_incomplete_without_losing_correctness { |ctx|
  let f = fixture(ctx, "malformed")?
  var weak: Map[Any] = {scope: diagnostics.SCOPE, telemetry_complete: false}
  canned(f, diagnostics: envelope("complete", weak))
  let report = (qualify(f, config(f)?)?)?
  assert report.correctness_complete and ! report.performance_complete and ! report.timing_complete
  assert at(report.resource_diagnostics, "status")? == "incomplete"
  assert "malformed" in at(report.resource_diagnostics, "reason")?.require(Str)?
}

test test_empty_and_boolean_version_complete_diagnostics_are_rejected { |_|
  let weak: Map[Any] = {scope: diagnostics.SCOPE, telemetry_complete: true}
  var versioned = diagnostic(true)
  versioned["schema"] = true
  for value in [envelope("complete", weak), versioned] {
    let result = diagnostics.checked(value)
    assert at(result, "status")? == "incomplete"
    assert "malformed" in at(result, "reason")?.require(Str)?
  }
}

test test_complete_resource_diagnostics_keep_violations_visible { |ctx|
  let violation = "memory.events oom_kill increased by 1"
  let killed = diagnostic(true, oom_kill: 1)
  assert diagnostics.checked(killed) == killed
  let f = fixture(ctx, "violations")?
  canned(f, diagnostics: killed)
  let report = (qualify(f, config(f)?)?)?
  let observed = at(report.resource_diagnostics, "observation")?
  assert report.correctness_complete and at(observed, "telemetry_complete")? == true
  assert at(observed, "violations")? == [violation]
  assert ! report.performance_complete and ! report.timing_complete
}

test test_observer_record_round_trips_through_host_validator_with_oom_violation { |ctx|
  let t = tree(ctx)?
  let before = resources.capture(t.proc_root)?
  fp"{t.group}/memory.peak".write("131072")
  fp"{t.group}/memory.current".write("65536")
  fp"{t.group}/memory.stat".write("anon 32768\nfile 8192\nkernel 8192\n")
  fp"{t.group}/memory.events".write("oom 0\noom_kill 1\noom_group_kill 0\n")
  fp"{t.group}/cpu.stat".write(
    "usage_usec 120\nuser_usec 70\nsystem_usec 50\nnr_periods 4\nnr_throttled 2\nthrottled_usec 9\n",
  )
  fp"{t.group}/pids.current".write("3")
  fp"{t.group}/pids.peak".write("5")
  let busy = "some avg10=0.00 avg60=0.00 avg300=0.00 total=13\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=7\n"
  for name in ["cpu", "memory", "io"] {
    fp"{t.group}/{name}.pressure".write(busy)
  }

  let after = resources.capture(t.proc_root)?
  let window = diagnostics.diagnostic(before, after)?
  assert at(window, "status")? == "complete"
  let observed = at(window, "observation")?
  assert at(observed, "telemetry_complete")? == true
  assert at(observed, "memory_peak_sample_bytes")? == 131072
  let names = observed.require(Map[Any])?.keys()
  assert "case_memory_peak_bytes" not in names and "container_peak_bytes_at_capture_end" not in names
  assert at(observed, "violations")? == json.decode("[\"memory.events oom_kill increased by 1\"]")?
  assert diagnostics.checked(window) == window
}

test test_resource_diagnostic_rejects_semantic_mismatches { |_|
  for {field, replacement} in [
    {
      field: "cpu_max",
      replacement: "\"garbage\"",
    },
    {
      field: "memory_max",
      replacement: "\"unknown\"",
    },
    {
      field: "cpuset_cpus_effective",
      replacement: "\"??\"",
    },
    {
      field: "memory_events_delta",
      replacement: "{}",
    },
    {
      field: "memory_stat_boundary",
      replacement: "{}",
    },
    {
      field: "memory_stat_boundary",
      replacement: "{\"\": 1}",
    },
    {
      field: "memory_stat_boundary",
      replacement: "{\"\\u00e9\": 1}",
    },
    {
      field: "memory_stat_boundary",
      replacement: "{\"bad key\": 1}",
    },
    {
      field: "memory_events_delta",
      replacement: "{\"oom\": 0, \"oom_kill\": 0, \"oom_group_kill\": 0, \"\\u00e9\": 0}",
    },
    {
      field: "declared_workers",
      replacement: "[[\"invented\", 1]]",
    },
    {
      field: "violations",
      replacement: "[\"memory.events oom_kill increased by 1\"]",
    },
    {
      field: "identity",
      replacement: "{\"device\": 1, \"inode\": 2, \"namespace_inode\": 3, \"membership\": \"/tenant/../outside\"}",
    },
  ] {
    var observed = observation(true)
    observed[field] = json.decode(replacement)?
    let result = diagnostics.checked(envelope("complete", observed))
    assert at(result, "status")? == "incomplete", field
    assert "malformed" in at(result, "reason")?.require(Str)?, field
  }
}

test test_malformed_fixture_rejects_before_admission_and_container { |ctx|
  let f = fixture(ctx, "forged")?
  fp"{f.fixtures}/2048/expected/json".write("forged oracle\n")
  let c = config(f)?
  refused(qualify(f, c)?, "fixture/golden mismatch")
  assert log_lines(fp"{f.tools}/log")?.is_empty()
  # Admission follows fixture qualification: it never ran.
  assert log_lines(fp"{f.tools}/ready.log")?.is_empty()
  assert ! exists(c.output)?
  assert lease_clear(f)?
}

test test_unavailable_admission_rejects_before_container_launch { |ctx|
  let f = fixture(ctx, "admission")?
  fp"{f.tools}/deny".write("")
  let c = config(f)?
  refused(qualify(f, c)?, "admission unavailable: memory below reserve")
  assert log_lines(fp"{f.tools}/ready.log")? == [f"-s {f.scratch}"]
  assert launches(f)? == 0
  assert ! exists(c.output)?
  assert lease_clear(f)?
  # A loaded host is still admitted when the command succeeds.
  fp"{f.tools}/deny".remove()
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  let admitted = env ({PATH: f"{f.tools}:{search}"}) { focused.admission(c)? }?
  assert admitted == focused.Admission(
    command: ["perf-gate-ready", "-s", f.scratch.display()],
    exit_code: 0,
    stdout: "load=31.9 mem_free_pct=63\n",
    stderr: "",
  )
}

test test_report_publication_is_create_only_and_output_parents_cannot_be_links { |ctx|
  let f = fixture(ctx, "publication")?
  canned(f)
  let c = config(f)?
  let report = (qualify(f, c)?)?
  let published = c.output.read_bytes()?
  # A second run finds the report in place, before any container work.
  refused(qualify(f, c)?, "fresh and under owned scratch")
  assert launches(f)? == 1
  assert c.output.read_bytes()? == published
  match focused.publish_report(c.output, report) {
    Ok(_) => assert false, "an existing report must not be replaced"
    Err(_) => {}
  }

  assert c.output.read_bytes()? == published
  assert f.scratch.glob("*")? == [c.output]
  let alias = fp"{f.scratch}/alias"
  alias.symlink(to: f.scratch)
  let linked = focused.parse_config(config_value(f, measurement: {output: f"{alias}/report.json"})?, f.rt.adapter_root)?
  refused(focused.output_path(linked), "fresh and under owned scratch")
}

test test_wrong_output_state_timeout_and_cleanup_cannot_publish_pass { |ctx|
  let f = fixture(ctx, "wrong")?
  watch_lease(f)
  let c = config(f)?
  let rows = [
    "{\"stdout_base64\": \"d3Jvbmc=\"}",
    "{\"effects\": {\"created\": [\"surprise\"]}}",
    "{\"timed_out\": true}",
    "{\"status\": 1}",
    "{\"stderr_base64\": \"ZXJyb3I=\"}",
  ]
  for row in rows {
    canned(f, row: object(row)?)
    match qualify(f, c)? {
      Ok(_) => assert false, f"{row} must not pass"
      Err(focused.FocusedError.WorkloadFailure {message}) => assert message == "focused workload status/output/stderr/effects oracle failed", row
      Err(other) => assert false, f"{row}: {other.message}"
    }

    assert ! exists(c.output)?
    assert lease_clear(f)?
  }

  # A container that stays after the cleanup keeps the fence, and no report.
  canned(f)
  fp"{f.tools}/sticky".write("")
  match qualify(f, c)? {
    Ok(_) => assert false, "an unresolved cleanup must not pass"
    Err(check.DockerCleanupError.Failed {message}) => assert "unresolved" in message, message
    Err(other) => assert false, other.message
  }

  assert ! exists(c.output)?
  assert ! lease_clear(f)?
  assert exists(leases.marker_path(f.rt.lease?.native ?? p""))?
}

test test_prepare_failure_never_starts_a_container_or_releases_a_quarantine { |ctx|
  let f = fixture(ctx, "prepare")?
  let c = config(f)?
  guard let lease = f.rt.lease else { return test.fail("no lease") }
  # The marker of an earlier unresolved cleanup is already there.
  leases.marker_path(lease.native).write("earlier\n")
  watch_lease(f)
  canned(f)
  match qualify(f, c)? {
    Ok(_) => assert false, "the launch must not start"
    Err(_) => {}
  }

  assert launches(f)? == 0
  assert leases.marker_path(lease.native).read_text()? == "earlier\n"
  assert ! exists(c.output)?
}

# The shell script that edits `kind` while the container runs.
pure mutation(f: Fixture, kind: Str) -> Str {
  let committer = "-c user.name=Focused -c user.email=focused@example.invalid"
  match kind {
    "source" => f"printf '# edit\n' >> '{f.source}/{script}'\n"
    "product" => f"printf '# edit\n' >> '{f.xsh}'\n"
    "fixture" => f"printf changed > '{f.fixtures}/2048/index.json'\n"
    "revision" => f"git -C '{f.source}' {committer} commit --allow-empty -qm changed\n"
    else => f"printf 'dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd\n' > '{f.root}/digest'\n"
  }
}

test test_source_product_and_fixture_edits_invalidate_result { |ctx|
  for {kind, message} in [
    {kind: "source", message: "tested source changed during focused check"},
    {kind: "product", message: "tested product changed during focused check"},
    {kind: "fixture", message: "tested fixtures changed during focused check"},
    {kind: "revision", message: "source commit or tree differs from focused configuration"},
    {kind: "selection", message: "gate source selection changed during focused check"},
  ] {
    let f = fixture(ctx, f"edit-{kind}")?
    canned(f)
    fp"{f.tools}/mutate".write(mutation(f, kind))
    let c = config(f)?
    refused(qualify(f, c)?, message)
    assert ! exists(c.output)?
    assert lease_clear(f)?
  }
}

test test_source_and_revision_ignore_inherited_git_overrides { |ctx|
  let f = fixture(ctx, "git-env", lease: false)?
  let c = config(f)?
  let before = focused.source_snapshot(f.source)?
  let overrides: Map[Str] = {GIT_DIR: f"{f.source}/missing", GIT_INDEX_FILE: f"{f.source}/empty-index"}
  env (overrides) {
    assert focused.source_snapshot(f.source)? == before
    let revision = focused.source_revision(c)?
    assert revision == focused.Revision(commit: f.revision, tree: f.tree)
  }?
}

test test_source_snapshot_tracks_staged_untracked_deleted_and_strange_paths { |ctx|
  let f = fixture(ctx, "snapshot", lease: false)?
  let c = config(f)?
  # A name with a newline needs the NUL-separated listing.
  let strange = fp"{f.source}/strange\n.xsh"
  strange.write("one")
  git(f.source, ["add", "."])
  let key = "strange\n.xsh"
  let before = focused.source_snapshot(f.source)?
  strange.write("two")
  let after = focused.source_snapshot(f.source)?
  assert before[key] != after[key]
  strange.remove()
  assert at(focused.source_snapshot(f.source)?[key], "kind")? == "deleted"
  fp"{f.source}/dangling".symlink(to: p"missing")
  let dangling = focused.source_snapshot(f.source)?["dangling"]
  assert at(dangling, "kind")? == "link" and at(dangling, "target")? == "missing"
  fp"{f.source}/escape".symlink(to: c.xsh)
  refused(focused.source_snapshot(f.source), "escapes checkout")
}

type Ran = {status: Int, stdout: Str, stderr: Str}

# The native lease file of the fixture's source checkout.
pure native_lease_path(f: Fixture) -> Path {
  fp"{f.source}/.work/consolidation/infra/native-suite.lock"
}

# Runs the XSH program `program` with the product's `xsh` under the fakes, and
# returns its exit status and output.
proc execute(
  ctx: TestContext,
  f: Fixture,
  program: Path,
  args: List[Str],
) [fs, process, env, error] -> Result[Ran, Error] {
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  let module = f"XSH_MODULE_PATH={f.rt.module_root}"
  let path = f"PATH={f.tools}:{search}"
  let attempt = try run.capture --text --timeout=180s env $module $path $ctx.xsh_bin $program -- @args
  let done = attempt?
  Ok(Ran(status: done.status.shell_code()?, stdout: done.stdout, stderr: done.stderr))
}

# Runs the command line `args` through `run_main` of a script of its own, which
# may bound the container run to `timeout_seconds`.
proc exec_main(
  ctx: TestContext,
  f: Fixture,
  args: List[Str],
  timeout_seconds = 120,
) [fs, process, env, error] -> Result[Ran, Error] {
  let runner = fp"{f.root}/runner.xsh"
  runner.write(
    f"use performance.focused_case as focused\nexit focused.run_main(args, focused.Runtime(adapter_root: p\"{f.rt.adapter_root}\", driver: p\"{f.rt.driver}\", module_root: p\"{f.rt.module_root}\", timeout_seconds: {timeout_seconds}, lease: null))?\n",
  )
  execute(ctx, f, runner, args)
}

proc write_config(f: Fixture, top: Map[Any] = {}, binding: Map[Any] = {}) [fs, error] -> Result[Path, Error] {
  let file = fp"{f.root}/config.json"
  file.write(json.encode(config_value(f, top:, binding:)?)?)
  Ok(file)
}

# What a stopped run prints: the failure's lines and the limits of the scope.
pure limits(binding: Str) -> Str {
  f"Product source binding: {binding}\nPerformance: not measured\nFull cohort: not run\n"
}

test test_cli_uses_the_native_lease_and_reports_scope { |ctx|
  let f = fixture(ctx, "cli", lease: false)?
  watch_lease(f)
  canned(f)
  let config_file = write_config(f)?
  let ran = exec_main(ctx, f, ["--config", config_file.display(), "--case", "json-n"])?
  assert ran.status == 0 and ran.stderr == "", ran.stderr
  assert ran.stdout == "Selected workload: json-n correctness passed\n" + limits(
    "gate-prepared product bound to selected source",
  )
  assert ran.stdout == focused.passed_text("json-n")
  # The container ran under the lease the run took, fenced by its marker.
  assert fp"{f.tools}/during".read_text()?.starts_with(leases.UNRESOLVED_PREFIX)
  assert exists(fp"{f.tools}/marker-present")?
  let native = native_lease_path(f)
  assert native.read_bytes()?.is_empty() and ! exists(leases.marker_path(native))?
  assert check.read_json(fp"{f.scratch}/report.json")?.require(focused.Report)?.case == "json-n"
}

test test_lease_busy_returns_incomplete_status_two { |ctx|
  let f = fixture(ctx, "busy", lease: true)?
  watch_lease(f)
  canned(f)
  let config_file = write_config(f)?
  let ran = exec_main(ctx, f, ["--config", config_file.display(), "--case", "json-n"])?
  assert ran.status == 2 and ran.stdout == ""
  assert ran.stderr.starts_with("Selected workload: incomplete\nReason: "), ran.stderr
  assert ran.stderr.ends_with(limits("gate-prepared product binding not verified")), ran.stderr
  # The busy lease blocked all work.
  assert log_lines(fp"{f.tools}/log")?.is_empty()
  assert ! exists(fp"{f.scratch}/report.json")?
}

test test_bind_mount_paths_reject_unencoded_delimiters_before_effects { |ctx|
  let f = fixture(ctx, "delimiters", lease: false)?
  let root = f.rt.adapter_root
  for delimiter in [":", ","] {
    for field in ["source_root", "xsh", "scratch"] {
      var top: Map[Any] = {}
      top[field] = f"{at(config_value(f)?, field)?.require(Str)?}{delimiter}bad"
      refused(focused.parse_config(config_value(f, top:)?, root), "unsupported delimiter")
    }

    let fixtures = f"{f.fixtures}{delimiter}bad"
    refused(focused.parse_config(config_value(f, measurement: {fixtures: fixtures})?, root), "unsupported delimiter")
  }

  refused(focused.mount_spec(p"/path/with,comma", true), "unsupported delimiter")
  assert focused.mount_spec(f.xsh, true)? == f"type=bind,src={f.xsh},dst={f.xsh},readonly"
  # The command refuses it before the lease, Docker or admission is touched.
  let config_file = write_config(f, top: {source_root: f"{f.source}:bad"})?
  let ran = exec_main(ctx, f, ["--config", config_file.display(), "--case", "json-n"])?
  assert ran.status == 2 and ran.stdout == ""
  assert "unsupported delimiter" in ran.stderr, ran.stderr
  assert log_lines(fp"{f.tools}/log")?.is_empty() and log_lines(fp"{f.tools}/ready.log")?.is_empty()
  assert ! exists(native_lease_path(f))?
}

test test_cli_reports_cleanup_and_marker_errors_with_the_primary_timeout { |ctx|
  # The container outlives the bounded run and its cleanup, so the timeout
  # carries the unresolved cleanup.
  let f = fixture(ctx, "timeout-sticky", lease: false)?
  watch_lease(f)
  fp"{f.tools}/run-sleep".write("30")
  fp"{f.tools}/sticky".write("")
  let config_file = write_config(f)?
  let ran = exec_main(ctx, f, ["--config", config_file.display(), "--case", "json-n"], timeout_seconds: 1)?
  assert ran.status == 2 and ran.stdout == ""
  assert "timed out after 1 seconds" in ran.stderr, ran.stderr
  assert "\nDetail: cleanup unresolved; owned cidfile retained at " in ran.stderr, ran.stderr
  assert ran.stderr.ends_with(limits("gate-prepared product binding not verified")), ran.stderr
  assert exists(leases.marker_path(native_lease_path(f)))?
  # A marker that was replaced while the container stopped is not resolved.
  # The fake swaps the marker from its TERM trap, so the timeout must not fire
  # before a loaded host has reached that trap.
  let swapped = fixture(ctx, "timeout-swapped", lease: false)?
  watch_lease(swapped)
  fp"{swapped.tools}/run-sleep".write("30")
  fp"{swapped.tools}/swap-marker".write("")
  let swapped_config = write_config(swapped)?
  let again = exec_main(ctx, swapped, ["--config", swapped_config.display(), "--case", "json-n"], timeout_seconds: 5)?
  assert again.status == 2
  assert "timed out after 5 seconds" in again.stderr, again.stderr
  assert "Detail: failed to resolve cleanup quarantine after verified container cleanup" in again.stderr, again.stderr
  assert "cleanup marker identity changed before resolution" in again.stderr, again.stderr
  assert exists(leases.marker_path(native_lease_path(swapped)))?
}

test test_cli_exit_statuses_keep_failure_and_incomplete_distinct { |ctx|
  # A wrong workload result is a failure.
  let f = fixture(ctx, "status-failed", lease: false)?
  canned(f, row: object("{\"status\": 1}")?)
  let config_file = write_config(f)?
  let failed = exec_main(ctx, f, ["--config", config_file.display(), "--case", "json-n"])?
  assert failed.status == 1 and failed.stdout == ""
  assert failed.stderr == focused.failed_text("focused workload status/output/stderr/effects oracle failed")
  assert failed.stderr.ends_with(limits("gate-prepared product binding not verified"))
  # Unavailable resources are incomplete.
  let g = fixture(ctx, "status-incomplete", lease: false)?
  fp"{g.tools}/deny".write("")
  let incomplete = exec_main(ctx, g, ["--config", write_config(g)?.display(), "--case", "json-n"])?
  assert incomplete.status == 2 and incomplete.stdout == ""
  assert incomplete.stderr == focused.incomplete_text("focused resource admission unavailable: memory below reserve")
  # A missing config is incomplete too.
  let absent = exec_main(ctx, g, ["--config", f"{g.root}/missing.json", "--case", "json-n"])?
  assert absent.status == 2 and absent.stderr.starts_with("Selected workload: incomplete\nReason: ")
}

test test_entry_prints_help_and_usage_errors { |ctx|
  let f = fixture(ctx, "entry", lease: false)?
  let entry = fp"{f.repo}/dev/performance/focused.xsh"
  let help = execute(ctx, f, entry, ["--help"])?
  assert help.status == 0 and help.stderr == ""
  assert help.stdout == focused.help_text()
  assert help.stdout.starts_with("usage: focused.xsh [-h] --config CONFIG\n")
  let refused_run = execute(ctx, f, entry, ["--case", "unknown"])?
  assert refused_run.status == 2 and refused_run.stdout == ""
  assert "argument --case: invalid choice: 'unknown'" in refused_run.stderr, refused_run.stderr
}

# Stops the entry with `signal` while its container runs, and requires the exit
# status `status`, the cancellation text and the owned container's cleanup. A
# `sticky` container survives the cleanup and keeps the lease fenced.
proc cancel(
  ctx: TestContext,
  name: Str,
  signal: Str,
  status: Int,
  reason: Str,
  sticky: Bool,
) [fs, process, env, time, error, io] {
  let repo = repository(ctx)?
  let f = fixture(ctx, name, lease: false, adapter: repo)?
  defer { let _ = f.scratch.remove() }
  watch_lease(f)
  fp"{f.tools}/run-sleep".write("30")
  if sticky { fp"{f.tools}/sticky".write("") }
  let config_file = write_config(f)?
  let stderr = fp"{f.root}/entry.stderr"
  let search = env.get("PATH") ?? "/usr/bin:/bin"
  let command = process.command_argv(
    "env",
    [
      "env",
      f"XSH_MODULE_PATH={f.rt.module_root}",
      f"PATH={f.tools}:{search}",
      ctx.xsh_bin,
      fp"{repo}/dev/performance/focused.xsh",
      "--",
      "--config",
      config_file,
      "--case",
      "json-n",
    ],
    stderr:,
  )
  let child = spawn command?
  wait until exists(fp"{f.tools}/run-ready") within 120s every 50ms

  process.kill(child.pid, signal)
  guard let done = process.wait_timeout([child], 60s)? else {
    let _ = process.kill(child.pid, "KILL")
    fail "the cancelled run did not exit"
  }
  assert done.status.exit_code()? == status
  let printed = stderr.read_text()?
  assert printed.starts_with(focused.cancelled_text(reason)), printed
  # The cleanup that could not be proven is reported after the cancellation.
  let reported = "\ncleanup unresolved; owned cidfile retained at " in printed
  assert reported == sticky, printed
  let calls = log_lines(fp"{f.tools}/log")?
  assert f"stop --time 3 {container_id}" in calls, calls.join("\n")
  assert f"rm --force {container_id}" in calls, calls.join("\n")
  let native = native_lease_path(f)
  if sticky {
    assert exists(leases.marker_path(native))?
    assert ! native.read_bytes()?.is_empty()
  } else {
    assert native.read_bytes()?.is_empty() and ! exists(leases.marker_path(native))?
  }

  # The owned directory stays only while its container is unproven.
  assert f.scratch.glob("*")?.is_empty() != sticky
}

test test_term_during_the_container_run_cleans_up_and_exits_143 { |ctx|
  cancel(ctx, "term", "TERM", 143, "SIGTERM", false)
}

test test_int_with_an_unverifiable_container_keeps_the_quarantine { |ctx|
  cancel(ctx, "int", "INT", 130, "SIGINT", true)
}

test test_source_snapshot_tracks_non_utf8_paths_where_the_filesystem_allows_them { |ctx|
  let f = fixture(ctx, "non-utf8", lease: false)?
  let name = b"non-utf8-\xff.xsh" as Path
  let raw = bytes.concat([bytes.from_text(f"{f.source}/"), name.bytes()]) as Path
  let created = raw.write("one")
  guard created is Ok(_) else { return test.skip("the file system rejects names that are not UTF-8") }
  git(f.source, ["add", "."])
  let before = focused.source_snapshot(f.source)?
  raw.write("two")
  let after = focused.source_snapshot(f.source)?
  # The snapshot keys entries by their path relative to the source root.
  let key = name.display()
  assert before[key] != after[key]
  raw.remove()
  assert at(focused.source_snapshot(f.source)?[key], "kind")? == "deleted"
}
