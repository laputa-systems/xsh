use leases
use performance.laputa_plan as plan

# Native tests for dev/performance/laputa_plan.xsh, porting the intent of
# test_laputa_plan.py. Where the Python tests patched the repository checks,
# the source observer, the product digests, the image check and the Docker
# runner, these run the real module against fixtures: Git repositories, a
# fake source observer (`dev/gate_source.xsh` of a fixture owner, run by this
# xsh), products that are small executable files, and a fake Docker client
# that records its arguments and plays a scenario. The real native lease of
# the fixture owner is taken, so the quarantine is observed in its files.

const image = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
const identity = ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid"]

# The fake source observer: the digest of a checkout is its `source.txt`.
const observer_script = r"""let source = fp"{fs.cwd()?}/source.txt"
guard source.exists()? else {
  eprint "source unavailable"
  exit 2
}
print source.read_text()?.trim()
"""

# The fake Docker client. `image inspect` answers from the scenario,
# `run` writes the scenario's status and events where the entrypoint would,
# runs its hook and exits with its raw status, and the cleanup commands
# (`ps`, `inspect`, `stop`, `rm`) find no container unless the scenario names
# one.
const docker_script = r"""#!/bin/sh
S=__SCENARIO__
printf '%s\n' "$*" >> "$S/log"
case "$1" in
image)
  case "$3" in
  --format={{.Id}}) if [ -f "$S/image-id" ]; then cat "$S/image-id"; else printf '%s\n' "$4"; fi ;;
  *) if [ -f "$S/volumes" ]; then cat "$S/volumes"; else echo null; fi ;;
  esac
  exit 0 ;;
run)
  status_file=
  events=
  prev=
  for arg in "$@"; do
    [ "$prev" = laputa-plan ] && status_file=$arg
    [ "$prev" = --events-jsonl ] && events=$arg
    prev=$arg
  done
  : > "$S/started"
  [ -f "$S/events" ] && cp "$S/events" "$events"
  [ -f "$S/xsht-status" ] && cp "$S/xsht-status" "$status_file"
  [ -f "$S/hook" ] && . "$S/hook"
  printf out
  printf err >&2
  exit "$(cat "$S/raw")" ;;
ps)
  [ -f "$S/ps" ] && cat "$S/ps"
  exit 0 ;;
inspect)
  if [ -f "$S/inspect" ]; then cat "$S/inspect"; exit 0; fi
  echo "Error: No such object: $2" >&2
  exit 1 ;;
stop|rm)
  exit 0 ;;
esac
exit 99
"""

type Fixture = {
  base: Path,
  owner: Path,
  scratch: Path,
  laputa: Path,
  bin: Path,
  xsh: Path,
  xsht: Path,
  xshi: Path,
  scenario: Path,
  docker: Path,
  marker: Path,
  native: Path,
}

type VerdictRow = {raw: Int, events: Str, changes: Bool, expected: Int}

type CleanupRow = {workload: Int?, evidence: Str?, expected: Int}

type KilledRow = {outcome: Str, expected: Int}

# Asserts that a command was refused for `reason`.
proc assert_refused(result: Result[List[Str], Error], reason: Str) [error] {
  match result {
    Ok(_) => test.fail(f"accepted although it {reason}")
    Err(failure) => assert reason in failure.message, failure.message
  }
}

proc git_init(repo: Path) [process, error] {
  run git init --quiet $repo
}

# An owner checkout with the fake observer, a Laputa checkout, sibling
# products, and a fake Docker client whose run exits with `raw`.
proc make_fixture(ctx: TestContext, name: Str, raw = 0) [fs, process, env, error] -> Result[Fixture, Error] {
  let base = test.temp_dir(ctx, name:)?.resolve()?
  let owner = fp"{base}/owner"
  git_init(owner)
  fp"{owner}/dev".mkdir()
  fp"{owner}/dev/gate_source.xsh".write(observer_script)
  fp"{owner}/source.txt".write("owner-source\n")
  let scratch = fp"{owner}/.work/tmp"
  scratch.mkdir()
  let laputa = fp"{base}/laputa"
  git_init(laputa)
  fp"{laputa}/source.txt".write("laputa-source\n")
  let bin = fp"{base}/bin"
  bin.mkdir()
  for product in ["xsh", "xsht"] {
    fp"{bin}/{product}".write("product", mode: 0o755)
  }
  fp"{bin}/xshi".symlink(to: p"xsh")

  let scenario = fp"{base}/scenario"
  scenario.mkdir()
  fp"{scenario}/raw".write(f"{raw}\n")
  let docker = fp"{base}/docker"
  docker.write(docker_script.replace("__SCENARIO__", with: scenario.display()), mode: 0o755)
  let native = fp"{owner}/{leases.LEASE_DIRECTORY}/native-suite.lock"
  Ok(
    Fixture(
      base:,
      owner:,
      scratch:,
      laputa:,
      bin:,
      xsh: fp"{bin}/xsh",
      xsht: fp"{bin}/xsht",
      xshi: fp"{bin}/xshi",
      scenario:,
      docker:,
      marker: leases.marker_path(native),
      native:,
    ),
  )
}

# Runs the plan on the fixture with this xsh as the source observer.
proc run_fixture(
  ctx: TestContext,
  fixture: Fixture,
  case = plan.CASE,
  expected: List[Str]? = null,
) [fs, process, env, time, error, io] -> Result[plan.Outcome, Error] {
  let xshi = if case == plan.PM_REUSE_CASE { fixture.xshi } else { null }
  plan.run_plan(
    fixture.owner,
    fixture.laputa,
    fixture.xsh,
    fixture.xsht,
    fixture.scratch,
    image,
    expected:,
    case:,
    xshi:,
    observer: ctx.xsh_bin,
    docker: fixture.docker.display(),
  )
}

# The arguments the fake Docker client received, one command per line.
proc docker_log(fixture: Fixture) [fs, error] -> Result[List[Str], Error] {
  let log = fp"{fixture.scenario}/log"
  if log.exists() { [line for line in log.read_lines()? if line != ""] } else { [] }
}

# The values that follow each `flag` in `argv`.
pure values_after(argv: List[Str], flag: Str) -> List[Str] {
  [argv[index + 1] for index in range(argv.len() - 1) if argv[index] == flag]
}

pure reason_of(outcome: Str) -> Any {
  match outcome {
    "passed" => null
    "timed_out" => {kind: "timeout", detail: "limit", limit: "1s"}
    "cancelled" => {kind: "cancellation", detail: "interrupted"}
    "not_executed" => {kind: "skipped", detail: "not run"}
    else => {kind: "assertion", detail: "failure"}
  }
}

# An XSHT event stream for `selected`: each case runs and ends with its
# outcome in `outcomes` (default passed). With a `status`, the run's summary
# follows, with `reason`.
pure event_stream(
  selected: List[Str],
  outcomes: Map[Str] = {},
  status: Int? = 0,
  reason: Any = null,
) -> Result[Str, Error] {
  var lines = [json.encode({schema: 1, run_id: "fixture", event: "run_started", selected: selected, workers: 2})?]
  var counts: Map[Int] = {}
  for outcome in plan.OUTCOMES { counts = counts.set(outcome, 0) }
  for name in selected {
    let outcome = outcomes.get(name) ?? "passed"
    if outcome != "not_executed" {
      lines += [
        json.encode({schema: 1, run_id: "fixture", event: "case_started", case_id: name, worker: 0, start_offset_ns: 0})?,
      ]
    }

    let finished: Map[Any] = {
      schema: 1,
      run_id: "fixture",
      event: "case_finished",
      case_id: name,
      outcome: outcome,
      reason: reason_of(outcome),
      duration_ns: 1,
    }
    lines += [json.encode(finished)?]
    counts = counts.set(outcome, (counts.get(outcome) ?? 0) + 1)
  }

  if let code = status {
    let summary: Map[Any] = {
      schema: 1,
      run_id: "fixture",
      event: "run_finished",
      status: code,
      reason: reason,
      selected: selected.len(),
      completed: selected.len(),
      counts: counts,
      duration_ns: 2,
    }
    lines += [json.encode(summary)?]
  }

  lines.join("\n") + "\n"
}

# The outcomes map with one entry.
pure only(name: Str, outcome: Str) -> Map[Str] {
  var outcomes: Map[Str] = {[name]: outcome}
  outcomes
}

# Sets the next fake container run: its raw Docker status, the XSHT status
# the entrypoint records (none when null), its events (none when null) and a
# shell hook.
proc set_scenario(fixture: Fixture, raw: Int, recorded: Int? = null, events: Str? = null, hook = "") [fs, error] {
  fp"{fixture.scenario}/raw".write(f"{raw}\n")
  for name in ["xsht-status", "events", "hook", "started"] {
    let file = fp"{fixture.scenario}/{name}"
    file.unlink() when file.exists()
  }

  if let code = recorded { fp"{fixture.scenario}/xsht-status".write(f"{code}\n") }
  if let text = events { fp"{fixture.scenario}/events".write(text) }
  if hook != "" { fp"{fixture.scenario}/hook".write(hook + "\n") }
}

proc scratch_entries(fixture: Fixture) [fs, error] -> Result[List[Path], Error] {
  Ok([entry.path for entry in fs.children(fixture.scratch)?])
}

# The lease after a run whose cleanup was proven: no marker, empty lease.
proc assert_resolved(fixture: Fixture) [fs, error] {
  assert ! fixture.marker.exists()?, "the cleanup marker outlived a verified cleanup"
  assert fixture.native.read_bytes()? == b"", "the lease kept its quarantine text"
}

test test_git_root_requires_absolute_top_level { |ctx|
  let root = test.temp_dir(ctx, name: "root")?.resolve()?
  git_init(root)
  let child = fp"{root}/child"
  child.mkdir()
  assert plan.repository(root.display())?.root == root
  assert plan.repository(f"{root}/")?.root == root
  for refused in [child.display(), "relative", f"{root}/../{root.name()}"] {
    match plan.repository(refused) {
      Ok(_) => test.fail(f"{refused} was accepted as a repository root")
      Err(_) => {}
    }
  }
}

test test_repository_ignores_inherited_git_directory { |ctx|
  let root = test.temp_dir(ctx, name: "root")?.resolve()?
  git_init(root)
  let expected = plan.repository(root.display())?
  let inherited = env ({GIT_DIR: f"{root}/missing", GIT_WORK_TREE: "/"}) { plan.repository(root.display())? }?
  assert inherited == expected
  assert expected.metadata == fp"{root}/.git"
}

test test_product_binds_bytes_and_mode { |ctx|
  let file = fp"{test.temp_dir(ctx, name: "product")?.resolve()?}/xsh"
  file.write("first", mode: 0o755)
  let first = plan.product(file)?
  assert first.mode == 0o755
  file.write("second")
  let second = plan.product(file)?
  assert second.digest != first.digest
  file.chmod(0o700)
  assert plan.product(file)?.mode == 0o700
  file.chmod(0o644)
  match plan.product(file) {
    Ok(_) => test.fail("a product without execute permission was accepted")
    Err(failure) => assert failure.message == "product must be an executable regular file"
  }
}

test test_command_confines_mounts_and_selects_only_two_ids {
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let argv = plan.command(
    image,
    p"/fixture/laputa",
    p"/fixture/git",
    p"/fixture/bin/xsh",
    p"/fixture/bin/xsht",
    p"/fixture/work",
  )?
  for flag in ["--network", "none", "--read-only", "--cpus=2", "--memory=4g", "--memory-swap=4g", "--rm", "--init"] {
    assert flag in argv, flag
  }

  let mounts = values_after(argv, "--mount")
  assert [value for value in mounts if ! value.ends_with(",readonly")] == [
    "type=bind,src=/fixture/work,dst=/fixture/work",
  ]
  assert values_after(argv, "--exact-id") == plan.IDS
  assert plan.IDS.len() == 2
  assert values_after(argv, "-e") == [
    "HOME=/fixture/work",
    "TMPDIR=/fixture/work",
    "PATH=/fixture/bin:/usr/bin:/bin",
    "XSH_PREPARED_CACHE=off",
  ]
  match plan.command(
    image,
    p"/fixture/laputa",
    p"/fixture/git",
    p"/fixture/bin/xsh",
    p"/fixture/bin/xsht",
    p"/fixture/laputa/scratch",
  ) {
    Ok(_) => test.fail("scratch inside a read-only input was accepted")
    Err(failure) => assert failure.message == "scratch overlaps a read-only input"
  }

  match plan.command(
    "ubuntu:latest",
    p"/fixture/laputa",
    p"/fixture/git",
    p"/fixture/bin/xsh",
    p"/fixture/bin/xsht",
    p"/fixture/work",
  ) {
    Ok(_) => test.fail("a mutable image reference was accepted")
    Err(failure) => assert failure.message == "image must be an explicit immutable Docker image ID"
  }

  match plan.mount(p"/fixture/a,b", true) {
    Ok(_) => test.fail("a mount path with a comma was accepted")
    Err(failure) => assert failure.message == "unsupported Docker mount path"
  }

  assert plan.mount(p"/fixture/a", true)? == "type=bind,src=/fixture/a,dst=/fixture/a,readonly"
}

test test_every_case_selects_only_its_exact_ids {
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let selections: Map[List[Str]] = {
    "laputa/kbuild/discovery": [
      "packages/linux/tests/main.xsh::test_kbuild_discovers_configured_obj_y_dirs_and_objects",
    ],
    "laputa/pm.root/compose": [
      "tests/pm/pm_root.xsh::test_root_preserves_file_mode_symlink_and_empty_directory",
      "tests/pm/pm_root.xsh::test_root_plan_and_receipt_are_deterministic_for_multiple_artifacts",
      "tests/pm/pm_root.xsh::test_root_coalesces_identical_nested_directories_with_a_canonical_owner",
      "tests/pm/pm_root.xsh::test_root_rejects_collisions_and_same_owner_duplicate_entries_before_mutation",
      "tests/pm/pm_root.xsh::test_root_identifies_the_missing_payload_inventory_entry",
    ],
    "laputa/pm.plan/inventory": [
      "tests/pm/pm_plan.xsh::test_build_plan_is_deterministic_and_has_dependency_first_order",
      "tests/pm/pm_plan.xsh::test_build_plan_reuses_exact_remote_and_carries_retrieval",
      "tests/pm/pm_plan.xsh::test_executor_payload_contract_changes_require_explicit_epoch_invalidation",
      "tests/pm/pm_plan.xsh::test_build_plan_keeps_same_package_dependency_edges_by_kind",
    ],
    "laputa/kbuild/graph-cache": [
      "packages/linux/tests/main.xsh::test_kbuild_plans_x86_efi_stub_objects",
      "packages/linux/tests/main.xsh::test_kbuild_archive_plan_cache_binds_efi_stub_helper",
      "tests/pm/linux_recipe.xsh::test_linux_x86_efi_stubcopy_rejects_absolute_relocations",
      "packages/linux/tests/main.xsh::test_kbuild_local_record_graph_matches_default",
      "packages/linux/tests/main.xsh::test_kbuild_worker_records_bind_included_inputs",
      "packages/linux/tests/main.xsh::test_kbuild_local_record_cache_reuses_and_invalidates",
      "packages/linux/tests/main.xsh::test_kbuild_local_record_cache_binds_parsed_configuration",
      "packages/linux/tests/main.xsh::test_kbuild_rebuilds_legacy_local_records_after_make_semantics_change",
      "packages/linux/tests/main.xsh::test_kbuild_rebuilds_legacy_discovered_plan_cache",
      "packages/linux/tests/main.xsh::test_kbuild_rebuilds_legacy_compile_flags_cache",
      "packages/linux/tests/main.xsh::test_kbuild_compile_flags_cache_binds_parsed_include",
      "packages/linux/tests/main.xsh::test_kbuild_archive_plan_cache_binds_parsed_compile_flags",
      "packages/linux/tests/main.xsh::test_kbuild_archive_plan_cache_invalidates_when_source_appears",
      "packages/linux/tests/main.xsh::test_kbuild_parallel_archive_analysis_matches_serial",
      "packages/linux/tests/main.xsh::test_kbuild_plan_cache_invalidates_nested_and_included_makefiles",
      "packages/linux/tests/main.xsh::test_kbuild_plan_cache_distinguishes_source_architectures",
      "packages/linux/tests/main.xsh::test_kbuild_runs_archive_plan_output_from_json",
      "tests/pm/pm_make.xsh::make_tasks_rebuild_for_subsecond_input_changes",
      "tests/pm/linux_recipe.xsh::test_linux_discovery_pool_executes_worker_from_staged_recipe",
      "tests/pm/linux_recipe.xsh::test_linux_plan_cache_rejects_inputs_changed_after_worker_scan",
      "packages/linux/tests/main.xsh::test_kbuild_writes_text_plan",
    ],
    "laputa/world/host-plan": [
      "tests/system/seed.xsh::test_world_host_plan_scopes_the_mirror_and_keeps_typed_selection",
    ],
    "laputa/kbuild/make-semantics": [
      "packages/linux/tests/main.xsh::test_kbuild_expands_nested_make_functions_and_replaces_object_assignments",
      "packages/linux/tests/main.xsh::test_kbuild_simple_assignments_replace_prior_object_lists",
      "packages/linux/tests/main.xsh::test_kbuild_defined_empty_flags_reject_conditional_defaults",
      "packages/linux/tests/main.xsh::test_kbuild_applies_object_and_subdir_cflags",
      "packages/linux/tests/main.xsh::test_kbuild_applies_composite_makefile_cflags_to_subdir_members",
    ],
  }
  for {key: case, value: expected} in selections {
    assert plan.selected_ids(case)? == expected, case
    let argv = plan.command(
      image,
      p"/fixture/laputa",
      p"/fixture/git",
      p"/fixture/bin/xsh",
      p"/fixture/bin/xsht",
      p"/fixture/work",
      case:,
    )?
    assert values_after(argv, "--exact-id") == expected, case
  }

  assert plan.selected_ids(plan.KBUILD_DISCOVERY_CASE)? == plan.KBUILD_DISCOVERY_IDS
  assert plan.CASES.len() == 8
  match plan.command(
    image,
    p"/fixture/laputa",
    p"/fixture/git",
    p"/fixture/bin/xsh",
    p"/fixture/bin/xsht",
    p"/fixture/work",
    case: "laputa/full",
  ) {
    Ok(_) => test.fail("an unknown case was accepted")
    Err(failure) => assert failure.message.starts_with("unknown Laputa case"), failure.message
  }
}

test test_pm_reuse_selects_only_the_exact_reuse_count_case {
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let laputa = p"/fixture/laputa"
  let metadata = p"/fixture/git"
  let xsh = p"/fixture/bin/xsh"
  let xsht = p"/fixture/bin/xsht"
  let scratch = p"/fixture/work"
  let argv = plan.command(
    image,
    laputa,
    metadata,
    xsh,
    xsht,
    scratch,
    case: plan.PM_REUSE_CASE,
    xshi: p"/fixture/bin/xshi",
  )?
  assert plan.selected_ids(plan.PM_REUSE_CASE)? == plan.PM_REUSE_IDS
  assert values_after(argv, "--exact-id") == plan.PM_REUSE_IDS
  assert "type=bind,src=/fixture/bin/xshi,dst=/fixture/bin/xshi,readonly" in values_after(argv, "--mount")
  assert_refused(
    plan.command(image, laputa, metadata, xsh, xsht, scratch, case: plan.PM_REUSE_CASE),
    "requires the XSHI product",
  )
  let other = p"/fixture/other/xsht"
  assert_refused(
    plan.command(image, laputa, metadata, xsh, other, scratch, case: plan.PM_REUSE_CASE, xshi: p"/fixture/bin/xshi"),
    "sibling xsh, xsht and xshi",
  )
  assert_refused(
    plan.command(image, laputa, metadata, xsh, xsht, scratch, case: plan.PM_REUSE_CASE, xshi: p"/fixture/bin/not-xshi"),
    "sibling xsh, xsht and xshi",
  )
  assert_refused(
    plan.command(image, laputa, metadata, xsh, xsht, scratch, xshi: p"/fixture/bin/xshi"),
    "only required for the PM reuse case",
  )
}

test test_pm_reuse_binds_xshi_before_and_after_container_execution { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "reuse")?
  set_scenario(fixture, 0, recorded: 0, events: event_stream(plan.PM_REUSE_IDS)?)
  let outcome = run_fixture(ctx, fixture, case: plan.PM_REUSE_CASE, expected: ["owner-source", "laputa-source"])?
  assert outcome.verdict == 0 and outcome.status == 0
  let runs = [line for line in docker_log(fixture)? if line.starts_with("run ")]
  assert runs.len() == 1
  assert f"type=bind,src={fixture.xshi},dst={fixture.xshi},readonly" in runs[0], runs[0]

  # XSHI rewritten while the container runs: the products no longer match.
  set_scenario(
    fixture,
    0,
    recorded: 0,
    events: event_stream(plan.PM_REUSE_IDS)?,
    hook: f"printf changed > '{fixture.xshi}'",
  )
  let changed = run_fixture(ctx, fixture, case: plan.PM_REUSE_CASE)?
  assert changed.verdict == 2 and changed.status == 0
  assert scratch_entries(fixture)?.is_empty()
}

test test_cli_passes_the_selected_laputa_case_to_the_shared_runner { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "cli")?
  let fake_bin = fp"{fixture.base}/fake-bin"
  fake_bin.mkdir()
  fp"{fake_bin}/docker".symlink(to: fixture.docker)
  set_scenario(fixture, 0, recorded: 0, events: event_stream(plan.PM_REUSE_IDS)?)
  let script = fp"{ctx.file.parent().parent()}/performance/laputa_plan.xsh".resolve()?
  let argv = [
    ctx.xsh_bin.display(),
    script.display(),
    "--",
    "--case",
    plan.PM_REUSE_CASE,
    "--owner",
    fixture.owner.display(),
    "--observe",
    fixture.laputa.display(),
    "--xsh",
    fixture.xsh.display(),
    "--observer",
    ctx.xsh_bin.display(),
    "--xsht",
    fixture.xsht.display(),
    "--xshi",
    fixture.xshi.display(),
    "--scratch",
    fixture.scratch.display(),
    "--image",
    image,
    "--xsh-source",
    "owner-source",
    "--laputa-source",
    "laputa-source",
  ]
  let stdout = fp"{fixture.base}/stdout"
  let stderr = fp"{fixture.base}/stderr"
  let search = f"{fake_bin}:/usr/bin:/bin"
  let status = process.run(process.command_argv(ctx.xsh_bin, argv, stdout:, stderr:, env: {PATH: search}))?
  let output = stdout.read_text()?
  assert status.exit_code()? == 0, f"{output}{stderr.read_text()?}"
  assert output.starts_with("Selected scope: passed (1 cases; xsht)\n"), output
  assert output.ends_with(f"\nout{plan.PM_REUSE_CASE}: raw_status=0, verdict=0\n"), output
  assert stderr.read_text()? == "err"
}

test test_cli_refuses_incomplete_command_lines { |ctx|
  let fixture = make_fixture(ctx, "cli-refusal")?
  let owner = fixture.owner.display()
  let laputa = fixture.laputa.display()
  assert plan.command_line(["--owner", owner]) == 2
  assert plan.command_line(["--owner", owner, "--observe", laputa, "--case", "laputa/full"]) == 2
  assert plan.command_line(["--owner", owner, "--observe", laputa, "--unknown"]) == 2
  assert plan.command_line(["--owner", owner, "--observe", laputa]) == 2
  assert plan.command_line(["--owner", owner, "--observe", laputa, "--xsh", fixture.xsh.display()]) == 2
  assert plan.command_line(["--owner", f"{owner}/../owner", "--observe", laputa, "--observer", ctx.xsh_bin.display()]) == 2
  assert plan.command_line(["--owner", owner, "--observe", laputa, "--observer", ctx.xsh_bin.display()]) == 0
  assert plan.command_line(["--owner=" + owner, "--observe=" + laputa, "--observer=" + ctx.xsh_bin.display()]) == 0
  let reuse = [
    "--case",
    plan.PM_REUSE_CASE,
    "--owner",
    owner,
    "--observe",
    laputa,
    "--xsh",
    fixture.xsh.display(),
    "--xsht",
    fixture.xsht.display(),
    "--scratch",
    fixture.scratch.display(),
    "--image",
    image,
    "--xsh-source",
    "owner-source",
    "--laputa-source",
    "laputa-source",
  ]
  assert plan.command_line(reuse, docker: fixture.docker.display()) == 2
  assert docker_log(fixture)?.is_empty()
}

test test_fake_container_preserves_failure_and_rejects_changed_source { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "verdicts")?
  let failed = only(plan.IDS[0], "failed")
  let runner_failure: Any = {kind: "runner_failure", detail: "runner"}
  let cancellation: Any = {kind: "cancellation", detail: "interrupted"}
  let change = f"printf 'after\\n' > '{fixture.owner}/source.txt'"
  let marker = f"[ -e '{fixture.marker}' ] && printf quarantined > '{fixture.scenario}/seen'"
  let rows = [
    VerdictRow(raw: 0, events: event_stream(plan.IDS)?, changes: true, expected: 2),
    VerdictRow(raw: 0, events: event_stream(plan.IDS)?, changes: false, expected: 0),
    VerdictRow(raw: 2, events: event_stream(plan.IDS, status: 2, reason: runner_failure)?, changes: true, expected: 2),
    VerdictRow(raw: 1, events: event_stream(plan.IDS, outcomes: failed, status: 1)?, changes: true, expected: 1),
    VerdictRow(
      raw: 130,
      events: event_stream(plan.IDS, status: 130, reason: cancellation)?,
      changes: true,
      expected: 130,
    ),
    VerdictRow(
      raw: 2,
      events: event_stream(plan.IDS, outcomes: failed, status: 2, reason: runner_failure)?,
      changes: true,
      expected: 1,
    ),
  ]
  for row in rows {
    let {raw, changes, expected, ..} = row
    fp"{fixture.owner}/source.txt".write("owner-source\n")
    fp"{fixture.scenario}/seen".unlink() when fp"{fixture.scenario}/seen".exists()
    let hook = if changes { f"{marker}\n{change}" } else { marker }
    set_scenario(fixture, raw, recorded: raw, events: row.events, hook:)
    let outcome = run_fixture(ctx, fixture)?
    assert outcome.verdict == expected and outcome.status == raw, f"raw {raw}: verdict {outcome.verdict}"
    assert outcome.stdout == b"out" and outcome.stderr == b"err"
    assert fp"{fixture.scenario}/seen".read_text()? == "quarantined", "the lease was not quarantined during the run"
    assert_resolved(fixture)
    assert scratch_entries(fixture)?.is_empty()
  }

  let runs = [line for line in docker_log(fixture)? if line.starts_with("run ")]
  assert runs.len() == rows.len()
  for line in runs {
    assert "--label org.xsh.final-performance.stage=adapter" in line, line
    assert "--label org.xsh.final-performance.owner=adapter-" in line, line
    assert "--cidfile " in line, line
  }
}

test test_json_events_reconcile_exact_scope {
  let events = event_stream(plan.IDS)?
  let result = plan.reconcile_xsht(events, plan.IDS, 0)?
  assert result.status == 0 and result.coverage_complete
  assert plan.render_report(result)? == "Selected scope: passed (2 cases; xsht)\nResults: passed=2\nChild status: 0\nCoverage: complete\nUnresolved: none\nFull: not run\n"
  match plan.reconcile_xsht(events.replace(plan.IDS[0], with: "other"), plan.IDS, 0) {
    Ok(_) => test.fail("a stream for another scope was reconciled")
    Err(failure) => assert failure.message == "selected scope differs from runner", failure.message
  }

  match plan.reconcile_xsht(events, plan.IDS, 1) {
    Ok(failed) => assert failed.status == 1 and ! failed.coverage_complete and failed.unreconciled_selected == [id for id in plan.IDS
      |> sort]
    Err(failure) => test.fail(f"a failed runner's contradiction was not kept as a result: {failure.message}")
  }

  match plan.reconcile_xsht(events.replace("\"schema\":1", with: "\"schema\":2"), plan.IDS, 0) {
    Ok(_) => test.fail("an unknown event schema was reconciled")
    Err(failure) => assert failure.message == "unsupported XSHT event schema", failure.message
  }

  let failed = only(plan.IDS[0], "failed")
  let report = plan.render_report(
    plan.reconcile_xsht(event_stream(plan.IDS, outcomes: failed, status: 1)?, plan.IDS, 1)?,
  )?
  let unresolved = "\"" + plan.IDS[0] + "\": failed {\"detail\": \"failure\", \"kind\": \"assertion\"}; runner exited 1"
  assert report == "Selected scope: failed (2 cases; xsht)\nResults: passed=1, failed=1\nChild status: 1\nCoverage: complete\nUnresolved: " + unresolved + "\nFull: not run\n", report
}

test test_cleanup_failure_preserves_observed_child_failure { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let verdicts = [
    CleanupRow(workload: 1, evidence: null, expected: 1),
    CleanupRow(workload: null, evidence: "failed", expected: 1),
    CleanupRow(workload: 130, evidence: null, expected: 130),
    CleanupRow(workload: null, evidence: "cancelled", expected: 130),
    CleanupRow(workload: 125, evidence: null, expected: 2),
    CleanupRow(workload: 2, evidence: null, expected: 2),
    CleanupRow(workload: 1, evidence: "cancelled", expected: 130),
  ]
  for row in verdicts {
    assert plan.cleanup_verdict(row.workload, row.evidence) == row.expected, f"{row.workload ?? -1} {row.evidence ?? "None"}"
  }

  assert plan.cleanup_verdict(null, null) == 2

  # A container that carries this run's owner label but another stage cannot
  # be proven to be ours: the cleanup stays unresolved and the lease stays
  # quarantined. A recorded child failure survives; a success is incomplete.
  for row in [[1, 1], [0, 2]] {
    let raw = row[0]
    let fixture = make_fixture(ctx, f"cleanup-{raw}")?
    let failed: Map[Str] = if raw == 1 { only(plan.IDS[0], "failed") } else { {} }
    set_scenario(fixture, raw, recorded: raw, events: event_stream(plan.IDS, outcomes: failed, status: raw)?)
    fp"{fixture.scenario}/ps".write("0123456789ab\n")
    fp"{fixture.scenario}/inspect".write(r"""[{"Config": {"Labels": {"org.xsh.final-performance.stage": "other"}}}]""")
    let argv = [
      "--owner",
      fixture.owner.display(),
      "--observe",
      fixture.laputa.display(),
      "--xsh",
      fixture.xsh.display(),
      "--observer",
      ctx.xsh_bin.display(),
      "--xsht",
      fixture.xsht.display(),
      "--scratch",
      fixture.scratch.display(),
      "--image",
      image,
      "--xsh-source",
      "owner-source",
      "--laputa-source",
      "laputa-source",
    ]
    assert plan.command_line(argv, docker: fixture.docker.display()) == row[1], f"raw {raw}"
    assert fixture.marker.exists()?, "an unproven cleanup lifted the quarantine"
    assert fixture.native.read_text()?.starts_with(leases.UNRESOLVED_PREFIX)
    assert [line for line in docker_log(fixture)? if line.starts_with("stop ") or line.starts_with("rm ")].is_empty()
    assert ! scratch_entries(fixture)?.is_empty(), "the evidence of an unproven cleanup was removed"
  }
}

test test_selection_source_change_prevents_container_launch { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "selection")?
  match run_fixture(ctx, fixture, expected: ["original", "laputa-source"]) {
    Ok(_) => test.fail("a run whose source changed since selection was launched")
    Err(failure) => assert failure.message == "source changed since selection", failure.message
  }

  assert docker_log(fixture)?.is_empty(), "Docker was used after the source changed"
  assert scratch_entries(fixture)?.is_empty()
  assert_resolved(fixture)
}

test test_image_must_resolve_to_itself_without_volumes { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "image")?
  fp"{fixture.scenario}/image-id".write("sha256:bbbb\n")
  match run_fixture(ctx, fixture) {
    Ok(_) => test.fail("an image that resolves elsewhere was run")
    Err(failure) => assert failure.message == "Docker image inspection did not resolve the requested image ID", failure.message
  }

  fp"{fixture.scenario}/image-id".unlink()
  fp"{fixture.scenario}/volumes".write("{\"/data\":{}}\n")
  match run_fixture(ctx, fixture) {
    Ok(_) => test.fail("an image with volumes was run")
    Err(failure) => assert failure.message == "Docker image declares writable volumes", failure.message
  }

  fp"{fixture.scenario}/volumes".write("{}\n")
  set_scenario(fixture, 0, recorded: 0, events: event_stream(plan.IDS)?)
  assert run_fixture(ctx, fixture)?.verdict == 0
  assert [line for line in docker_log(fixture)? if line.starts_with("run ")].len() == 1
}

test test_linked_worktree_mounts_git_common_directory_read_only { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let base = test.temp_dir(ctx, name: "worktree")?.resolve()?
  let checkout = fp"{base}/checkout"
  git_init(checkout)
  run git -C $checkout @identity commit --quiet --allow-empty -m fixture
  let worktree = fp"{base}/worktree"
  run git -C $checkout worktree add --quiet --detach $worktree
  let found = plan.repository(worktree.display())?
  assert found.root == worktree
  assert found.metadata == fp"{checkout}/.git"
  let argv = plan.command(image, found.root, found.metadata, fp"{base}/xsh", fp"{base}/xsht", fp"{base}/scratch")?
  assert plan.mount(found.metadata, true)? in argv
}

test test_docker_launch_status_is_not_an_xsht_failure { |ctx|
  let work = test.temp_dir(ctx, name: "status")?
  for raw in [1, 125, 126, 127] { assert plan.workload_status(work, raw) == null }
  fp"{work}/xsht-status".write("1\n")
  assert plan.workload_status(work, 1) == 1
  assert plan.workload_status(work, 125) == null
  assert plan.workload_status(work, null) == null
  fp"{work}/xsht-status".write("127\n")
  assert plan.workload_status(work, 127) == null
  fp"{work}/xsht-status".write("130\n")
  assert plan.workload_status(work, 130) == 130
}

test test_product_mutation_after_workload_makes_success_incomplete { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "mutation")?
  set_scenario(fixture, 0, recorded: 0, events: event_stream(plan.IDS)?, hook: f"printf changed > '{fixture.xsh}'")
  let outcome = run_fixture(ctx, fixture)?
  assert outcome.verdict == 2 and outcome.status == 0
}

test test_interrupted_runner_preserves_verified_failure_evidence { |ctx|
  let work = test.temp_dir(ctx, name: "evidence")?
  let events = fp"{work}/events.jsonl"
  let failed = only(plan.IDS[0], "failed").set(plan.IDS[1], "not_executed")
  let partial = event_stream([plan.IDS[0]], outcomes: failed, status: null)?.replace(
    json.encode([plan.IDS[0]])?,
    with: json.encode(plan.IDS)?,
  )
  events.write(partial + "{\"truncated\"")
  assert plan.interrupted_evidence(work) == "failed"
  events.write(partial.replace("\"failed\"", with: "\"cancelled\""))
  assert plan.interrupted_evidence(work) == "cancelled"
  events.write(partial.replace(json.encode(plan.IDS)?, with: json.encode(["unrelated"])?))
  assert plan.interrupted_evidence(work) == null
  events.write(event_stream(plan.IDS)?)
  assert plan.interrupted_evidence(work) == null
  events.write(event_stream(plan.IDS, outcomes: failed, status: 1)?)
  assert plan.interrupted_evidence(work) == "failed"
  events.unlink()
  assert plan.interrupted_evidence(work) == null
}

test test_kbuild_interrupted_evidence_is_bound_to_its_exact_id { |ctx|
  let work = test.temp_dir(ctx, name: "kbuild")?
  let selected = plan.KBUILD_DISCOVERY_IDS
  let failed = only(selected[0], "failed")
  fp"{work}/events.jsonl".write(event_stream(selected, outcomes: failed, status: null)? + "{\"truncated\"")
  assert plan.interrupted_evidence(work, selected:) == "failed"
  assert plan.interrupted_evidence(work) == null
  fp"{work}/events.jsonl".write(event_stream(plan.IDS, outcomes: failed, status: null)?)
  assert plan.interrupted_evidence(work, selected:) == null
}

test test_incomplete_runner_status_keeps_observed_failed_case { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "incomplete")?
  let failed = only(plan.IDS[0], "failed")
  let truncated = event_stream(plan.IDS, outcomes: failed, status: null)? + "{\"truncated\""
  set_scenario(fixture, 2, recorded: 2, events: truncated)
  let first = run_fixture(ctx, fixture)?
  assert first.verdict == 1 and first.status == 2

  # The source observer fails after the run.
  set_scenario(fixture, 2, recorded: 2, events: truncated, hook: f"rm '{fixture.owner}/source.txt'")
  let unobserved = run_fixture(ctx, fixture)?
  assert unobserved.verdict == 1 and unobserved.status == 2
  fp"{fixture.owner}/source.txt".write("owner-source\n")

  let timed_out = only(plan.IDS[0], "timed_out")
  set_scenario(
    fixture,
    2,
    recorded: 2,
    events: event_stream(plan.IDS, outcomes: timed_out, status: null)? + "{\"truncated\"",
  )
  let timeout = run_fixture(ctx, fixture)?
  assert timeout.verdict == 1 and timeout.status == 2
}

test test_killed_container_keeps_failure_and_bare_130_is_incomplete { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "killed")?
  for row in [KilledRow("failed", 1), KilledRow("cancelled", 130)] {
    let outcome = row.outcome
    let outcomes = only(plan.IDS[0], outcome)
    set_scenario(fixture, 137, events: event_stream(plan.IDS, outcomes:, status: null)?)
    let killed = run_fixture(ctx, fixture)?
    assert killed.verdict == row.expected and killed.status == 137, outcome
  }

  for raw in [130, 125] {
    set_scenario(fixture, raw)
    let bare = run_fixture(ctx, fixture)?
    assert bare.verdict == 2 and bare.status == raw, f"raw {raw}"
  }

  assert scratch_entries(fixture)?.is_empty()
}

test test_signal_cancels_the_run_and_lifts_a_proven_quarantine { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let fixture = make_fixture(ctx, "signal")?
  set_scenario(fixture, 0, hook: "sleep 30")
  let script = fp"{ctx.file.parent().parent()}/performance/laputa_plan.xsh".resolve()?
  let fake_bin = fp"{fixture.base}/fake-bin"
  fake_bin.mkdir()
  fp"{fake_bin}/docker".symlink(to: fixture.docker)
  let argv = [
    ctx.xsh_bin.display(),
    script.display(),
    "--",
    "--owner",
    fixture.owner.display(),
    "--observe",
    fixture.laputa.display(),
    "--xsh",
    fixture.xsh.display(),
    "--observer",
    ctx.xsh_bin.display(),
    "--xsht",
    fixture.xsht.display(),
    "--scratch",
    fixture.scratch.display(),
    "--image",
    image,
    "--xsh-source",
    "owner-source",
    "--laputa-source",
    "laputa-source",
  ]
  let stdout = fp"{fixture.base}/stdout"
  let stderr = fp"{fixture.base}/stderr"
  let search = f"{fake_bin}:/usr/bin:/bin"
  let child = spawn process.command_argv(ctx.xsh_bin, argv, stdout:, stderr:, env: {PATH: search})?
  let started = time.monotonic()?
  while ! fp"{fixture.scenario}/started".exists() {
    assert time.monotonic()? - started < 60000000000, "the container did not start"
    time.sleep(50ms)
  }

  process.kill(child.pid, signal: "TERM")
  guard let done = process.wait_timeout([child], 30s)? else {
    let _ = try { process.kill_group(child.pid, "KILL") }
    fail "the plan did not stop after TERM"
  }
  assert done.status.shell_code()? == 130, stderr.read_text()?
  assert stderr.read_text()?.starts_with(f"{plan.CASE}: cancelled: SIGTERM"), stderr.read_text()?
  assert_resolved(fixture)
  # As in Python, the run directory of a cancelled run is kept.
  assert scratch_entries(fixture)?.len() == 1
}

test test_event_reader_rejects_fifo_and_oversize_without_blocking { |ctx|
  let work = test.temp_dir(ctx, name: "events")?
  let events = fp"{work}/events.jsonl"
  run mkfifo $events
  match plan.event_bytes(work) {
    Ok(_) => test.fail("a FIFO was read as events")
    Err(failure) => assert failure.message == "XSHT events must be a regular file"
  }

  assert plan.interrupted_evidence(work) == null
  assert plan.workload_status(work, 0) == null
  events.unlink()
  run truncate -s 16777217 $events
  match plan.event_bytes(work) {
    Ok(_) => test.fail("an oversize stream was read")
    Err(failure) => assert failure.message == "XSHT event stream exceeds limit"
  }

  run truncate -s 16777216 $events
  assert plan.event_bytes(work)?.len() == plan.EVENT_LIMIT
}

test test_container_entrypoint_records_actual_child_completion { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("needs Linux: the plan reads /proc/self/status"); return }
  let status = fp"{test.temp_dir(ctx, name: "entrypoint")?}/status"
  let argv = plan.command(image, p"/laputa", p"/git", p"/xsh", p"/xsht", p"/scratch")?
  let position = [index for index in range(argv.len()) if argv[index] == "-c"][0]
  let script = argv[position + 1]
  assert argv[position + 2] == "laputa-plan" and argv[position + 3] == "/scratch/xsht-status"
  for code in [0, 1, 2] {
    let done = process.run(
      process.command_argv("/bin/sh", ["/bin/sh", "-c", script, "fixture", status, "/bin/sh", "-c", f"exit {code}"]),
    )?
    assert done.exit_code()? == code
    assert status.read_text()? == f"{code}\n"
  }
}
