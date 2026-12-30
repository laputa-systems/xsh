use ci_shards
use docker
use fixtures
use formal.scripts.inventory
use gate_execution
use gate_lane
use gate_source
use gates
use internal as container_internal
use stage_contract as contract
use test_workflows as tests
use unix

const harness_owner_paths = [
  "src/diagnostic.rs",
  "src/syntax/token.rs",
  "src/syntax/grammar.rs",
  "src/sema/check/expr.rs",
  "src/loader.rs",
  "src/runtime/value.rs",
  "src/runtime/eval/route_witness.rs",
  "src/runner.rs",
  "src/trace.rs",
  "src/stdlib.rs",
  "src/modules/json.rs",
  "src/frontend_stats.rs",
  "crates/xsht/src/lint.rs",
  "crates/xsht/src/sugar_expand.rs",
  "crates/xsh-net/src/lib.rs",
  "crates/xsh-registry/src/lib.rs",
  "crates/xsh-fuzz/src/driver.rs",
  "crates/xshi/src/lib.rs",
]

const harnesses_run_outside_change_cases = [
  {package: "xsh", harness: "linux_priv"},
  {package: "xsh-allocator", harness: "first_allocation"},
  {package: "xsht", harness: "profile_parity"},
  {package: "oxish-client", harness: "connect"},
  {package: "oxish-client", harness: "exec"},
  {package: "oxish-client", harness: "stream"},
  {package: "oxish-client", harness: "agent"},
  {package: "oxish-client", harness: "known_hosts"},
  {package: "xsh-archive", harness: "interop"},
]

const harnesses_without_tests = [
  {package: "xsh-archive", harness: "lib"},
]

proc init_gate_repository(root: Path, repository: Path) [fs, process, env, error] {
  let dev = fp"{root}/dev"
  dev.mkdir()
  fp"{dev}/gate_source.xsh".write(fp"{repository}/dev/gate_source.xsh".read_bytes()?)
  fp"{dev}/performance/cli".mkdir()
  fp"{dev}/performance/cli/results.xsh".write(fp"{repository}/dev/performance/cli/results.xsh".read_bytes()?)
  fp"{root}/.gitignore".write(".work/\ntarget/\ntools/\nstdout\nstderr\nready\nchild\ncargo-calls\nharness-calls\n")
  let _ = run.capture --text git -C $root init --quiet
  let _ = run.capture --text git -C $root add .
  let _ = run.capture --text git -C $root -c "user.name=Fixture" -c "user.email=fixture@example.invalid" commit --quiet -m fixture
  open_fixture_to_native_user(root)
}

proc open_fixture_to_native_user(root: Path) [fs, process, error] {
  return when unix.id()?.euid != 0
  fp"{root}/.work/tmp".mkdir()
  for directory in [root, fp"{root}/.work", fp"{root}/.work/tmp", root.parent()] {
    let mode = if directory == root.parent() { "a+x" } else { "a+rwx" }
    let changed = run.capture --text chmod $mode $directory
    guard changed.status.shell_code()? == 0 else { fail f"cannot open {directory} to the native test user: {changed.stderr}" }
  }
}

proc hand_to_native_user(root: Path) [fs, process, env, error] {
  return when unix.id()?.euid != 0
  fp"{root}/.work/tmp".mkdir()
  let owner = f"{env.get("HOST_UID")?.trim()}:{env.get("HOST_GID")?.trim()}"
  for step in [["chown", "-R", owner, root.display()], ["chmod", "a+x", root.parent().display()]] {
    let changed = run.capture --text @step
    guard changed.status.shell_code()? == 0 else { fail f"cannot hand {root} to the native test user: {changed.stderr}" }
  }
}

proc open_to_native_user(directory: Path) [process, error] {
  return when unix.id()?.euid != 0
  let changed = run.capture --text chmod -R a+rwX $directory
  guard changed.status.shell_code()? == 0 else { fail f"cannot open {directory} to the native test user: {changed.stderr}" }
}

proc init_laputa_gate_repository(root: Path, repository: Path) [fs, process, env, error] {
  init_gate_repository(root, repository)
  for entry in fs.children(fp"{repository}/dev/performance")? {
    if entry.name.ends_with(".py") and entry.kind == "file" {
      fp"{root}/dev/performance/{entry.name}".write(entry.path.read_bytes()?)
    }
  }
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  fp"{root}/dev/musl-linker.sh".write(fp"{repository}/dev/musl-linker.sh".read_bytes()?, mode: 0o755)
  let _ = run.capture --text git -C $root add .
  let _ = run.capture --text git -C $root -c "user.name=Fixture" -c "user.email=fixture@example.invalid" commit --quiet -m fixture-performance
}

test test_changed_path_discovery_preserves_git_filename_boundaries_and_staged_changes { |ctx|
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-git-paths")?
  fp"{root}/docs".mkdir()
  fp"{root}/docs/staged.md".write("original\n")
  let _ = run.capture --text git -C $root init --quiet
  let _ = run.capture --text git -C $root add docs/staged.md
  let _ = run.capture --text git -C $root -c "user.name=Fixture" -c "user.email=fixture@example.invalid" commit --quiet -m fixture
  fp"{root}/docs/staged.md".write("staged\n")
  let _ = run.capture --text git -C $root add docs/staged.md
  fp"{root}/docs/staged.md".write("original\n")
  fp"{root}/docs/line\nbreak.md".write("untracked\n")
  let source = f"""
use gates
use fixtures

proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--plan", "--json"])?
}}
"""
  let result = test.expect(ctx, source, status: 0, args: [],
    env: {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", GIT_DIR: f"{root}/missing", DIST_PROFILE: "verification"})?
  assert "docs/staged.md" in result.stdout, result.stdout
  assert "docs/line\\nbreak.md" in result.stdout, result.stdout
  let update = run.capture --text git -C $root update-index --assume-unchanged docs/staged.md
  assert update.status.shell_code()? == 0, update.stderr
  let flags = run.capture --text git -C $root ls-files -v
  assert flags.stdout.starts_with("h "), flags.stdout + flags.stderr
  let flagged = test.expect(ctx, source, status: 2, args: [],
    env: {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", GIT_DIR: f"{root}/missing", DIST_PROFILE: "verification"})?
  assert "assume-unchanged" in flagged.stdout, flagged.stdout + flagged.stderr
  let explicit = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--plan", "--json", "--case", "verification/results"])?
}}
"""
  let explicit_plan = test.expect(ctx, explicit, status: 0, args: [],
    env: {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", GIT_DIR: f"{root}/missing", DIST_PROFILE: "verification"})?
  assert "verification/results" in explicit_plan.stdout
  let _ = run.capture --text git -C $root update-index --no-assume-unchanged docs/staged.md
  let opaque = fp"{root}/docs/{b"\xff.md" as Path}"
  let created = opaque.write("")
  if created is Ok {
    let invalid = test.expect(ctx, source, status: 2, args: [],
      env: {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", DIST_PROFILE: "verification"})?
    assert "UTF-8" in invalid.stderr or "UTF-8" in invalid.stdout, f"stdout={invalid.stdout} stderr={invalid.stderr}"
    opaque.remove()
  } else {
    assert system.uname()?.sysname == "Darwin", "only APFS rejects a non-UTF-8 filename"
    print "non-UTF-8 filename check unavailable: APFS rejects non-UTF-8 names"
  }
  let _ = run.capture --text git -C $root update-ref -d HEAD
  let unborn = test.expect(ctx, source, status: 0, args: [],
    env: {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", DIST_PROFILE: "verification"})?
  assert "docs/staged.md" in unborn.stdout, unborn.stdout
}

test test_gate_rejects_source_changed_after_host_selection { |ctx|
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-selection-source")?
  fp"{root}/Cargo.toml".write("original\n")
  init_gate_repository(root, repository)
  let snapshot = gate_source.capture(root)?
  fp"{root}/Cargo.toml".write("changed\n")
  fp"{root}/tools".mkdir()
  let marker = fp"{root}/started"
  fp"{root}/tools/cargo".write(f"#!/bin/sh\ntouch '{marker}'\nexit 0\n", mode: 0o755)
  let inherited = env.get_or("PATH", "")?
  test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--source-digest", "{snapshot.trim()}", "--case", "showcase/tokei/correctness"])?
}}
main()?
""", status: 2, stdout: ["source changed"], args: [], env: {{
    PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
  assert ! marker.exists()?
}

test test_source_observation_ignores_user_git_excludes { |ctx|
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-source-excludes")?
  init_gate_repository(root, repository)
  fp"{root}/tools".mkdir()
  fp"{root}/tools/excludes".write("local-input\n")
  let config = fp"{root}/tools/gitconfig"
  config.write(f"[core]\n  excludesFile = {root}/tools/excludes\n")
  fp"{root}/local-input".write("input\n")
  let with_excludes = env ({GIT_CONFIG_GLOBAL: config.display()}) { gate_source.capture(root)? }?
  let without_excludes = env ({GIT_CONFIG_GLOBAL: "/dev/null"}) { gate_source.capture(root)? }?
  assert with_excludes == without_excludes
  fp"{root}/local-input".write("changed\n")
  let changed = env ({GIT_CONFIG_GLOBAL: config.display()}) { gate_source.capture(root)? }?
  assert changed != with_excludes
}

test test_analysis_ports_select_their_native_suites {
  let ctx = fixtures.linux_context(p"/repo")?
  for name in ["abstraction", "census", "check", "fingerprint", "m1", "matrix", "rank", "resources", "results", "stats_shape"] {
    let file = f"dev/tests/test-performance-{name.replace("_", with: "-")}.xsh"
    for changed in [f"dev/performance/{name}.xsh", file] {
      let plan = gates.plan_paths(ctx, tests.Verification, [changed], [], gates.Change)?
      let expected = match changed {
        "dev/performance/m1.xsh" => ["abstraction", "m1", "stats-shape"]
        "dev/performance/results.xsh" => ["rank", "results"]
        else => [name.replace("_", with: "-")]
      }
      assert plan.unresolved.is_empty() and plan.cases.len() == expected.len(), changed
      assert tests.Xsht in plan.products and tests.Xsh in plan.products
      let selected = collect {
        for entry in plan.cases {
          if let .RunCommand(spec) = entry.execution {
            assert spec.argv[1] == "test"
            yield spec.argv[2]
          } else { test.fail(changed) }
        }
      }
      assert (selected |> sort()) == [f"dev/tests/test-performance-{stem}.xsh" for stem in expected]
    }
  }
}

test test_shared_measurement_changes_select_consumer_suites {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["dev/performance/measure.xsh"], [], gates.Change)?
  assert plan.unresolved.is_empty()
  assert [entry.id for entry in plan.cases] == [
    "verification/measurement", "verification/profile-bench", "verification/closure-rows",
    "verification/pinned-launch", "verification/worker-dag", "verification/par-map",
  ]
}

test test_the_source_observer_selects_its_native_test {
  let ctx = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/gate_source.xsh", "dev/tests/test-gate-source.xsh"] {
    let selection = gates.select([changed_path])?
    assert selection.areas.is_empty()
    assert selection.native_files == ["dev/tests/test-gate-source.xsh"]
    let plan = gates.lane_plan(ctx, tests.Verification, selection)?
    let native = [spec for spec in plan |> where .stage.starts_with("native-")]
    assert [spec.argv[2] for spec in native] == ["dev/tests/test-gate-source.xsh"]
  }
}

test test_scenario_only_scope_does_not_report_a_focused_pass { |ctx|
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-scenario-only")?
  init_gate_repository(root, repository)
  test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["core/tests/test-gnu-sort.xsh"])?
}}
main()?
""", status: 2, stdout: ["incomplete"], args: [], env: {{
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
}

test test_pipeline_gate_preserves_incomplete_and_cancelled_status { |ctx|
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "pipeline-status")?
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  let products = fp"{root}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  fp"{products}/xsh".write("#!/bin/sh\nexit \"$PIPELINE_STATUS\"\n", mode: 0o755)
  fp"{products}/xsht".write("fixture\n", mode: 0o755)
  init_gate_repository(root, repository)
  let inherited = env.get_or("PATH", "")?
  let source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", "performance/core-pipeline-small/correctness"])?
}}
main()?
"""
  for status in [{raw: 1, expected: 1}, {raw: 2, expected: 2}, {raw: 130, expected: 130}, {raw: 143, expected: 130}] {
    test.expect(ctx, source, status: status.expected, stdout: [f"raw_status={status.raw}"], args: [], env: {
      PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      PIPELINE_STATUS: f"{status.raw}", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
    })?
  }
}

test test_native_gate_reports_required_skips_as_incomplete { |ctx|
  env ({HOST_UID: env.get_or("HOST_UID", "10001")?, HOST_GID: env.get_or("HOST_GID", "10002")?}) {
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-required-skip")?
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  fp"{root}/xsht-config.ini".write("test_roots = tests\n")
  fp"{root}/tests".mkdir()
  fp"{root}/tests/xsh".mkdir()
  fp"{root}/tests/xsh/required.xsh".write("test required { test.skip(\"missing fixture\") }\n")
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl/verification".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl/verification/xsh".write("fixture\n", mode: 0o755)
  fp"{root}/target/x86_64-unknown-linux-musl/verification/xshi".write("fixture\n", mode: 0o755)
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  fp"{root}/target/x86_64-unknown-linux-musl/verification/xsht".write(
    f"#!/bin/sh\nexec '{xsht}' \"$@\"\n", mode: 0o755)
  init_gate_repository(root, repository)
  let source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", "native-tests/xsh/required.xsh"])?
}}
"""
  let inherited = env.get_or("PATH", "")?
  let _ = run.capture --text git -C $root update-ref -d HEAD
  fp"{root}/.git/index".unlink()
  fp"{root}/tests/xsh/required.xsh".write("test required { assert true }\n")
  test.expect(ctx, source, status: 0, stdout: ["1 passed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write("test required { assert true + 1 }\n")
  let invalid = test.expect(ctx, source, status: 2, stdout: ["incomplete"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert "err[check." in invalid.stdout or "err[check." in invalid.stderr, f"stdout={invalid.stdout} stderr={invalid.stderr}"
  assert "tests/xsh/required.xsh:1:" in invalid.stdout or "tests/xsh/required.xsh:1:" in invalid.stderr, f"stdout={invalid.stdout} stderr={invalid.stderr}"
  fp"{root}/tests/xsh/line\nbreak.xsh".write("test required { assert true }\n")
  let newline_id = json.encode("native-tests/xsh/line\nbreak.xsh")?
  let newline_source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", {newline_id}])?
}}
"""
  test.expect(ctx, newline_source, status: 0, stdout: ["1 passed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write("test required { test.skip(\"missing fixture\") }\n")
  test.expect(ctx, source, status: 2, stdout: ["incomplete", "missing fixture"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write("test required { assert true }\n")
  test.expect(ctx, source, status: 0, stdout: ["1 passed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write("test required { assert false }\n")
  test.expect(ctx, source, status: 1, stdout: ["failed", "Results: failed=1"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write(r"""test required { |ctx|
  run sh -c "rmdir \"$1\"; : > \"$1\"" -- ${ctx.temp_root.display()}
  assert false
}
""")
  test.expect(ctx, source, status: 1, stdout: ["failed", "Results: failed=1", "cleanup_failure"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write("pure nothing() { return }\n")
  test.expect(ctx, source, status: 2, stdout: ["incomplete"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  let marker = fp"{root}/started"
  let runner = fp"{root}/target/x86_64-unknown-linux-musl/verification/xsht"
  runner.write(f"#!/bin/sh\nif [ \"$2\" = --list-json ]; then exit 7; fi\nprintf run > '{marker}'\n", mode: 0o755)
  test.expect(ctx, source, status: 1, stdout: ["raw_status=7"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert ! marker.exists()?
  runner.write(f"#!/bin/sh\nif [ \"$2\" = --list-json ]; then exit 130; fi\nprintf run > '{marker}'\n", mode: 0o755)
  test.expect(ctx, source, status: 130, stdout: ["raw_status=130"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert ! marker.exists()?
  runner.write(f"#!/bin/sh\nif [ \"$2\" = --list-json ]; then printf '\\377\\n'; exit 0; fi\nprintf run > '{marker}'\n", mode: 0o755)
  test.expect(ctx, source, status: 2, stdout: ["incomplete", "UTF-8"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert ! marker.exists()?
  runner.write(f"#!/bin/sh\nif [ \"$2\" = --list-json ]; then echo '[\"tests/xsh/unrelated.xsh::other\"]'; exit 0; fi\nprintf run > '{marker}'\n", mode: 0o755)
  test.expect(ctx, source, status: 2, stdout: ["incomplete"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert ! marker.exists()?
  runner.write("#!/bin/sh\nif [ \"$2\" = --list-json ]; then echo '[\"tests/xsh/required.xsh::required\"]'; fi\nexit 0\n", mode: 0o755)
  test.expect(ctx, source, status: 2, stdout: ["incomplete"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  runner.write("#!/bin/sh\nif [ \"$2\" = --list-json ]; then echo '[\"tests/xsh/required.xsh::required\"]'; exit 0; fi\nexit 1\n", mode: 0o755)
  test.expect(ctx, source, status: 1, stdout: ["failed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  let many_ids = [f"tests/xsh/required.xsh::case_{index}_abcdefghijklmnopqrstuvwxyz0123456789" for index in range(2000)]
  let encoded_ids = json.encode(many_ids)?
  assert encoded_ids.byte_len() > 131072
  let listing = fp"{root}/tools/large-ids.json"
  listing.write(encoded_ids)
  runner.write(f"#!/bin/sh\nif [ \"$2\" = --list-json ]; then cat '{listing}'; exit 0; fi\nprintf run > '{marker}'\n", mode: 0o755)
  test.expect(ctx, source, status: 2, stdout: ["incomplete"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert marker.exists()?
  }
}

test test_native_gate_rejects_product_changes_during_execution { |ctx|
  env ({HOST_UID: env.get_or("HOST_UID", "10001")?, HOST_GID: env.get_or("HOST_GID", "10002")?}) {
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-product-change")?
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  fp"{root}/xsht-config.ini".write("test_roots = tests\n")
  fp"{root}/tests".mkdir()
  fp"{root}/tests/xsh".mkdir()
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  let products = fp"{root}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  let product = fp"{products}/xsh"
  product.write("original\n", mode: 0o755)
  fp"{products}/xshi".write("original\n", mode: 0o755)
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  fp"{products}/xsht".write(f"#!/bin/sh\nexec '{xsht}' \"$@\"\n", mode: 0o755)
  fp"{root}/tests/xsh/required.xsh".write(
    f"test required {{ run sh -c \"printf changed > '{product}'\" }}\n")
  init_gate_repository(root, repository)
  open_to_native_user(products)
  let source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", "native-tests/xsh/required.xsh"])?
}}
"""
  let inherited = env.get_or("PATH", "")?
  test.expect(ctx, source, status: 2, stdout: ["incomplete", "xsh"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert product.read_text()? == "changed"
  product.write("original\n")
  fp"{root}/tests/xsh/required.xsh".write("test required { assert true }\n")
  test.expect(ctx, source, status: 0, stdout: ["1 passed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write(
    f"test required {{ run sh -c \"printf changed > '{product}'\"; assert false }}\n")
  test.expect(ctx, source, status: 1, stdout: ["failed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  product.write("original\n")
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ run rm \"{product}\" }}\n")
  test.expect(ctx, source, status: 2, stdout: ["unavailable", "xsh"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  product.write("original\n", mode: 0o600)
  fp"{root}/tests/xsh/required.xsh".write("test required { assert true }\n")
  test.expect(ctx, source, status: 2, stdout: ["unavailable", "xsh"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  }
}

test test_native_gate_rejects_source_changes_during_execution { |ctx|
  env ({HOST_UID: env.get_or("HOST_UID", "10001")?, HOST_GID: env.get_or("HOST_GID", "10002")?}) {
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-source-change")?
  fp"{root}/.gitignore".write(".work/\ntarget/\ntools/\n")
  fp"{root}/xsht-config.ini".write("test_roots = tests\n")
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  fp"{root}/dev/gate_source.xsh".write(fp"{repository}/dev/gate_source.xsh".read_bytes()?)
  fp"{root}/dev/performance/cli".mkdir()
  fp"{root}/dev/performance/cli/results.xsh".write(fp"{repository}/dev/performance/cli/results.xsh".read_bytes()?)
  fp"{root}/tests".mkdir()
  fp"{root}/tests/xsh".mkdir()
  let input = fp"{root}/input.txt"
  input.write("original\n", mode: 0o666)
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ p\"{input}\".write(\"changed\\n\")? }}\n")
  let _ = run.capture --text git -C $root init --quiet
  let _ = run.capture --text git -C $root add .
  let _ = run.capture --text git -C $root -c "user.name=Fixture" -c "user.email=fixture@example.invalid" commit --quiet -m fixture
  hand_to_native_user(root)
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  let products = fp"{root}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  for product in ["xsh", "xshi"] { fp"{products}/{product}".write("fixture\n", mode: 0o755) }
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  fp"{products}/xsht".write(f"#!/bin/sh\nexec '{xsht}' \"$@\"\n", mode: 0o755)
  let source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", "native-tests/xsh/required.xsh"])?
}}
"""
  let inherited = env.get_or("PATH", "")?
  test.expect(ctx, source, status: 2, stdout: ["incomplete", "source"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert input.read_text()? == "changed\n"
  input.write("original\n")
  fp"{root}/tests/xsh/required.xsh".write("test required { assert true }\n")
  test.expect(ctx, source, status: 0, stdout: ["1 passed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ run git -C \"{root}\" update-index --assume-unchanged input.txt }}\n")
  test.expect(ctx, source, status: 2, stdout: ["source changed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  let _ = run.capture --text git -C $root update-index --no-assume-unchanged input.txt
  let untracked = fp"{root}/untracked.txt"
  untracked.write("before\n", mode: 0o666)
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ p\"{untracked}\".write(\"after\\n\")? }}\n")
  test.expect(ctx, source, status: 2, stdout: ["source changed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ p\"{input}\".write(\"staged\\n\")?; run git -C \"{root}\" add input.txt }}\n")
  test.expect(ctx, source, status: 2, stdout: ["source changed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ p\"{input}\".write(\"changed\\n\")?; assert false }}\n")
  test.expect(ctx, source, status: 1, stdout: ["failed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  input.write("original\n")
  fp"{root}/tests/xsh/required.xsh".write("test required { assert true }\n")
  fp"{root}/tools/cargo".write(f"#!/bin/sh\nprintf changed > '{input}'\n", mode: 0o755)
  test.expect(ctx, source, status: 2, stdout: ["source changed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  let link = fp"{root}/source-link"
  link.symlink(to: p"input.txt")
  fp"{root}/tests/xsh/required.xsh".write(
    f"test required {{ p\"{link}\".unlink()?; p\"{link}\".symlink(to: p\"missing\")? }}\n")
  test.expect(ctx, source, status: 2, stdout: ["source changed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ p\"{input}\".unlink()? }}\n")
  test.expect(ctx, source, status: 2, stdout: ["source changed"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  link.unlink()
  link.symlink(to: p"/")
  let marker = fp"{root}/leaf-started"
  fp"{root}/tests/xsh/required.xsh".write(f"test required {{ p\"{marker}\".write(\"started\")? }}\n")
  test.expect(ctx, source, status: 2, stdout: ["source unavailable", "escapes"], args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert ! marker.exists()?
  link.unlink()
  let opaque = fp"{root}/{b"opaque-\xff" as Path}"
  if opaque.write("") is Ok {
    let _ = run.capture --text git -C $root add -A
    let _ = run.capture --text git -C $root -c "user.name=Fixture" -c "user.email=fixture@example.invalid" commit --quiet -m opaque
    test.expect(ctx, source, status: 2, stdout: ["source unavailable", "not UTF-8"], args: [],
      env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
        HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
    assert ! marker.exists()?
  } else {
    assert system.uname()?.sysname == "Darwin", "only APFS rejects a non-UTF-8 filename"
    print "non-UTF-8 filename check unavailable: APFS rejects non-UTF-8 names"
  }
  test.expect(ctx, source, status: 2, stdout: ["source unavailable"], args: [],
    env: {PATH: fp"{root}/tools", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      HOST_UID: env.get("HOST_UID")?, HOST_GID: env.get("HOST_GID")?, XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
  assert ! marker.exists()?
  }
}

# Combining owners preserves their required gates without scheduling a second
# copy for every changed file in the same source family.
test test_changed_paths_select_and_deduplicate_their_verification_owners {
  let selected = gates.select(["src/sema/check/records.rs", "src/sema/check/results.rs", "src/runtime/eval/indexed/full.rs", "tests/xsh/retry.xsh", "tests/xsh/retry.xsh"])?
  assert selected.areas == [gates.Checker, gates.Lowering]
  assert selected.native_files == ["tests/xsh/retry.xsh"]
  assert gates.areas_for("src/syntax/grammar.rs")? == [gates.Syntax, gates.Grammar, gates.Docs]
  assert gates.areas_for("crates/xsht/tests/syntax.rs")? == [gates.Syntax]
  assert gates.areas_for("tests/grammar.rs")? == [gates.Syntax]
  assert gates.areas_for("docs/snippets/api/fs.xsh")? == [gates.Docs, gates.Api]
  assert gates.areas_for("examples/sqlite-settings.xsh")? == [gates.Examples]
  assert gates.areas_for("formal/coverage.json")? == [gates.Formal]
  assert gates.areas_for("formal/Xsh/IR/Raw/Exported.lean")? == [gates.Formal]
  assert gates.areas_for("formal/README.md")? == [gates.Formal]
  assert gates.areas_for("formal/scripts/MembershipCases.lean")? == [gates.Formal]
  assert gates.areas_for("formal/tests/scripts/test-check-inventory.xsh")? == [gates.Formal]
  let baseline = gates.select(["dev/ratchets.json"])?
  assert baseline.areas.is_empty()
  assert baseline.native_files == ["dev/tests/test-source-metrics.xsh", "dev/tests/test-ratchets.xsh"]
  match gates.select(["unowned-family/behavior.rs"]) {
    Ok(_) => test.fail("a changed path without a gate owner was accepted")
    Err(error) => assert error.message == "GateError.UnmappedPath"
  }
}

test test_formal_inventory_covers_the_checkers_exact_rust_owners {
  let ctx = fixtures.linux_context(p"/repo")?
  let owners = inventory.sorted([spec.source for spec in inventory.owner_specs()])
  assert gates.formal_inventory_rust_paths == owners
  for source_path in owners {
    let plan = gates.plan_paths(ctx, tests.Verification, [source_path], [], gates.Change)?
    assert plan.unresolved.is_empty(), source_path
    assert [entry.id for entry in plan.cases if entry.id == "check-formal-inventory"] == ["check-formal-inventory"], source_path
  }
  for case_ids in [[], ["check-formal-inventory"]] {
    let plan = gates.plan_paths(ctx, tests.Verification, owners, case_ids, gates.Change)?
    assert plan.unresolved.is_empty()
    assert [entry.id for entry in plan.cases if entry.id == "check-formal-inventory"] == ["check-formal-inventory"]
  }
  let explicit = gates.plan_paths(ctx, tests.Verification, [], ["check-formal-inventory"], gates.Change)?
  assert [entry.id for entry in explicit.cases] == ["check-formal-inventory"]
  assert explicit.products == [tests.Xsh, tests.Xsht]
}

test test_formal_inventory_keeps_regular_rust_verification_scope {
  let ctx = fixtures.linux_context(p"/repo")?
  let examples = [
    {path: "crates/xsh-registry/src/runtime_op.rs", owner: "test-registry"},
    {path: "src/runtime/eval.rs", owner: "test-runtime"},
    {path: "src/syntax/node.rs", owner: "test-syntax"},
  ]
  for item in examples {
    let plan = gates.plan_paths(ctx, tests.Verification, [item.path], [], gates.Change)?
    let ids = [entry.id for entry in plan.cases]
    assert item.owner in ids and "check-formal-inventory" in ids, item.path
    assert "build-formal-lean" not in ids and "test-formal-raw-export" not in ids and "test-formal-record-export" not in ids, item.path
  }
  let nearby = gates.plan_paths(ctx, tests.Verification, ["crates/xsh-registry/src/signature/docs.rs"], [], gates.Change)?
  let ids = [entry.id for entry in nearby.cases]
  assert nearby.unresolved.is_empty()
  assert "test-registry" in ids and "check-formal-inventory" not in ids
}

test test_generated_formal_artifacts_and_examples_select_their_checks {
  let ctx = fixtures.linux_context(p"/repo")?
  let selected = gates.select(["formal/coverage.json", "formal/Xsh/IR/Raw/Exported.lean", "examples/sqlite-settings.xsh"])?
  let plan = gates.lane_plan(ctx, tests.Verification, selected)?
  let stages = plan |> map .stage
  assert "test-formal-raw-export" in stages
  assert "test-formal-grammar-export" in stages
  assert "test-formal-corpora" in stages
  assert "test-formal-runtime-codes" in stages
  assert "check-formal-inventory" in stages
  assert "check-examples" in stages
  assert "test-formal-connected" in stages
}

# Every Lean source and the Lake manifests have the Formal owner, so a change set
# that touches them can be gated by path.
test test_every_formal_path_has_the_formal_owner {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["formal/Xsh/IR/Raw/Certificate.lean", "formal/Xsh/IR/Raw/FeaturesCertificate.lean", "formal/Xsh/Conformance/Connected/RawRows.lean", "formal/Xsh/Conformance/Connected/RawRecordDocuments.lean", "formal/lakefile.toml", "formal/lean-toolchain"] {
    assert gates.areas_for(changed_path)? == [gates.Formal]
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert plan.unresolved.is_empty()
    assert [entry.id for entry in plan.cases] == ["test-formal-raw-export", "test-formal-grammar-export", "test-formal-corpora", "test-formal-runtime-codes", "test-formal-connected", "check-formal-inventory", "native-formal/tests/scripts"]
  }
}

test test_formal_corpora_gate_can_be_selected_by_case {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, [], ["test-formal-corpora"], gates.Change)?
  assert [entry.id for entry in plan.cases] == ["test-formal-corpora"]
  if let .RunCommand(spec) = plan.cases[0].execution {
    let argv = ["/work/target/corpus", @gates.harness_arguments(spec.argv)]
    assert gates.harness_selects("runtime::eval::statement_cases_tests::production_matches_lean_ordinary_scope_contexts", argv)
    assert gates.harness_selects("lean_corpus::finite_conformance_cases_are_tests_ci_runs", argv)
    assert ! gates.harness_selects("trace::lean::fixture", argv)
  } else {
    test.fail("formal corpus gate does not run a Cargo harness")
  }
}

# Workflow files and the checker that reads them select the checker's native test.
test test_workflow_files_select_the_workflow_checker {
  let ctx = fixtures.linux_context(p"/repo")?
  for changed_path in [".github/workflows/release.yml", ".github/workflows/ci.yml", "dev/check_workflows.xsh", "dev/tests/test-check-workflows.xsh"] {
    let selection = gates.select([changed_path])?
    assert selection.areas.is_empty(), changed_path
    assert selection.native_files == ["dev/tests/test-check-workflows.xsh"], changed_path

    let plan = gates.lane_plan(ctx, tests.Verification, selection)?
    let native = [spec for spec in plan |> where .stage.starts_with("native-")]
    assert [spec.argv[2] for spec in native] == ["dev/tests/test-check-workflows.xsh"], changed_path
  }
}

# The CI container entry and its bootstrap select their native test.
test test_ci_entry_and_bootstrap_select_their_native_test {
  for changed_path in ["dev/ci_container.xsh", "dev/bootstrap/xsh-run", "dev/bootstrap/xsh-runtime.lock", "dev/tests/test-ci-container.xsh"] {
    let selection = gates.select([changed_path])?
    assert selection.areas.is_empty(), changed_path
    assert selection.native_files == ["dev/tests/test-ci-container.xsh"], changed_path
  }
  # The Forge settings feed both the workflows and the CI entry.
  assert gates.select([".github/forge.env"])?.native_files == ["dev/tests/test-check-workflows.xsh", "dev/tests/test-ci-container.xsh"]
  assert gates.select([".github/tools.lock.json"])?.native_files == ["dev/tests/test-check-workflows.xsh"]
}

test test_route_differential_source_selects_its_native_test {
  let ctx = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/route_differential.xsh", "dev/tests/test-route-differential.xsh"] {
    let selection = gates.select([changed_path])?
    assert selection.areas.is_empty()
    assert selection.native_files == ["dev/tests/test-route-differential.xsh"]

    let plan = gates.lane_plan(ctx, tests.Verification, selection)?
    let native = [spec for spec in plan |> where .stage.starts_with("native-")]
    assert [spec.argv[2] for spec in native] == ["dev/tests/test-route-differential.xsh"]
  }
}

# The util-linux adapter, its lease module and its entry script select the
# adapter's native test.
test test_util_linux_adapter_selects_its_native_test {
  let ctx = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/util_linux.xsh", "dev/leases.xsh", "dev/util-linux/check.xsh", "dev/tests/test-util-linux-check.xsh"] {
    let selection = gates.select([changed_path])?
    assert selection.areas.is_empty(), changed_path
    let expected = if changed_path == "dev/leases.xsh" { ["dev/tests/test-util-linux-check.xsh", "dev/tests/test-tokei-scenario.xsh", "dev/tests/test-frontend-cases.xsh", "dev/tests/test-core-cases.xsh"] } else { ["dev/tests/test-util-linux-check.xsh"] }
    assert selection.native_files == expected, changed_path

    let plan = gates.lane_plan(ctx, tests.Verification, selection)?
    let native = [spec for spec in plan |> where .stage.starts_with("native-")]
    assert [spec.argv[2] for spec in native] == expected, changed_path
  }
}

test test_cargo_callers_select_their_exact_native_tests_and_products {
  let ctx = fixtures.linux_context(p"/repo")?
  let cases = [
    {
      path: "dev/cargo_steps.xsh",
      files: ["dev/tests/test-cargo-steps.xsh", "dev/tests/test-lifecycle.xsh"],
    },
    {
      path: "dev/cargo_test_runner.sh",
      files: ["dev/tests/test-cargo-steps.xsh"],
    },
    {
      path: "dev/test_workflows.xsh",
      files: [
        "dev/tests/test-cargo-steps.xsh",
        "dev/tests/test-lifecycle.xsh",
        "dev/tests/test-gates.xsh",
        "dev/tests/test-native-workflows.xsh",
      ],
    },
  ]

  for case in cases {
    let selection = gates.select([case.path])?
    assert selection.areas.is_empty()
    assert selection.native_files == case.files

    let plan = gates.lane_plan(ctx, tests.Verification, selection)?
    var expected_stages = ["test-products"]
    for file in case.files {
      expected_stages += [f"native-{file}"]
    }
    assert [spec.stage for spec in plan] == expected_stages
    let product_build = plan[0]
    assert product_build.argv[1..] == [
      "build", "--locked", "--profile", "verification", "--target", ctx.target.triple,
      "-p", "xsh", "--bins", "-p", "xsht", "--bin", "xsht",
    ]
    let native = [spec for spec in plan |> where .stage.starts_with("native-")]
    assert [spec.argv[2] for spec in native] == case.files
  }

  let combined = gates.select([
    "dev/test_workflows.xsh",
    "dev/cargo_steps.xsh",
    "dev/cargo_test_runner.sh",
  ])?
  assert combined.areas.is_empty()
  assert combined.native_files == [
    "dev/tests/test-cargo-steps.xsh",
    "dev/tests/test-lifecycle.xsh",
    "dev/tests/test-gates.xsh",
    "dev/tests/test-native-workflows.xsh",
  ]

  let broad = gates.select(["dev/release.xsh"])?
  assert broad.areas == [gates.Automation]
  assert broad.native_files.is_empty()
  let broad_plan = gates.lane_plan(ctx, tests.Verification, broad)?
  assert [spec.stage for spec in broad_plan] == ["test-products", "native-dev/tests"]
  assert broad_plan[0].argv[broad_plan[0].argv.len() - 7..] == ["-p", "xsh", "--bins", "-p", "xsht", "--bin", "xsht"]
}

test test_ratchet_changes_select_both_native_contracts {
  let files = [
    "dev/tests/test-source-metrics.xsh",
    "dev/tests/test-ratchets.xsh",
  ]
  let paths = [
    "dev/source_metrics.xsh",
    "dev/ratchets.xsh",
    "dev/ratchets.json",
    @files,
  ]
  let ctx = fixtures.linux_context(p"/repo")?
  for changed_path in paths {
    let selected = gates.select([changed_path])?
    assert selected.areas.is_empty()
    assert selected.native_files == files
    let plan = gates.lane_plan(ctx, tests.Verification, selected)?
    assert [spec.stage for spec in plan] == [
      "test-products",
      "native-dev/tests/test-source-metrics.xsh",
      "native-dev/tests/test-ratchets.xsh",
    ]
  }
  let combined = gates.select([@paths, @paths])?
  assert combined.areas.is_empty()
  assert combined.native_files == files
}

test test_route_witness_leaf_selects_its_direct_unit_cli_and_native_cases {
  let ctx = fixtures.linux_context(p"/repo")?
  let selection = gates.select(["src/runtime/eval/route_witness.rs"])?
  assert selection.areas == [gates.RouteWitness]
  assert selection.native_files.is_empty()

  let plan = gates.lane_plan(ctx, tests.Verification, selection)?
  let stages = [spec.stage for spec in plan]
  assert stages == [
    "test-products", "test-products",
    "test-route-witness-unit",
    "test-route-witness-inherited-env",
    "test-route-witness-cli",
    "native-route-witness-env",
  ]
  assert "test-runtime" not in stages

  let builds = [spec.argv for spec in plan |> where .stage == "test-products"]
  let build = ["cargo", "build", "--locked", "--profile", "verification", "--target", ctx.target.triple]
  assert builds == [
    [@build, "-p", "xsh", "--bins"],
    [@build, "-p", "xsht", "--bin", "xsht"],
  ]

  let unit = [spec for spec in plan |> where .stage == "test-route-witness-unit"][0]
  assert "--lib" in unit.argv
  assert "runtime::eval::route_witness::tests" in unit.argv
  assert "--profile" not in unit.argv

  let inherited = [spec for spec in plan |> where .stage == "test-route-witness-inherited-env"][0]
  assert "--lib" in inherited.argv
  assert "runtime_env_route_witness_tests" in inherited.argv
  assert "--profile" not in inherited.argv

  let cli_gate = [spec for spec in plan |> where .stage == "test-route-witness-cli"][0]
  assert cli_gate.argv[1..] == [
    "test", "--locked", "--target", ctx.target.triple, "--profile", "verification",
    "-p", "xsht", "--test", "integration", "route_witness",
  ]

  let native = [spec for spec in plan |> where .stage.starts_with("native-route-witness-")]
  assert native.len() == 1
  assert native[0].argv[1..] == [
    "test", "--exact",
    "tests/xsh/stdlib/env.xsh::test_route_witness_prefix_names_are_ordinary_environment_entries",
  ]
}

test test_route_witness_selector_preserves_broad_shared_runtime_gates {
  let ctx = fixtures.linux_context(p"/repo")?
  let selected = gates.select(["src/runtime/eval.rs"])?
  assert selected.areas == [gates.Runtime]
  let plan = gates.lane_plan(ctx, tests.Verification, selected)?
  let runtime = [spec for spec in plan |> where .stage == "test-runtime"]
  assert runtime.len() == 1
  assert "runtime::" in runtime[0].argv
  assert "--skip" in runtime[0].argv
}

test test_sema_gate_runs_the_library_unit_tests_of_the_files_it_owns {
  let ctx = fixtures.linux_context(p"/repo")?

  let plan = gates.lane_plan(ctx, tests.Verification, gates.select(["src/sema/builtin_templates.rs"])?)?
  let unit = [spec for spec in plan |> where .stage == "test-sema-unit"]
  assert unit.len() == 1
  assert "--lib" in unit[0].argv
  assert "sema::" in unit[0].argv
  assert "sema::check::resource::tests::w9_resource_scope_attribution" in unit[0].argv
  assert "production_matches_lean_" not in unit[0].argv
  let integration = [spec for spec in plan |> where .stage == "test-sema"]
  assert integration.len() == 1
  assert "--lib" not in integration[0].argv
  let changed = gates.plan_paths(ctx, tests.Verification, ["src/sema/builtin_templates.rs"], [], gates.Change)?
  assert "test-sema-unit" in [entry.id for entry in changed.cases]
}

type RustHarness = {package: Str, harness: Str}

pure planned_harnesses(plan: List[contract.CommandSpec]) -> List[RustHarness] {
  let found: List[RustHarness] = collect {
    for spec in plan {
      continue when spec.executable != "cargo" or spec.argv[1] != "test"
      var package = ""
      var index = 2
      while index < spec.argv.len() {
        let word = spec.argv[index]
        break when word == "--"
        if word == "-p" {
          package = spec.argv[index + 1]
        } else if word == "--lib" {
          yield {package: package, harness: "lib"}
        } else if word == "--test" {
          yield {package: package, harness: spec.argv[index + 1]}
        }
        index += 1
      }
    }
  }
  found
}

proc declared_harnesses(directory: Path) [fs, error] -> Result[List[RustHarness], Error] {
  let manifest = toml.read(fp"{directory}/Cargo.toml")?.require(Record)?
  let package = manifest.get("package")?.require(Record)?
  let name = package.get("name")?.require(Str)?
  var found: List[RustHarness] = []
  found += [{package: name, harness: "lib"}] when fp"{directory}/src/lib.rs".exists()
  var declared = []
  if "test" in manifest.keys() {
    for entry in manifest.get("test")?.require(List[Record])? {
      declared += [entry.get("name")?.require(Str)?]
    }
  }
  let autotests = if "autotests" in package.keys() { package.get("autotests")?.require(Bool)? } else { true }
  if autotests and fp"{directory}/tests".exists() {
    for entry in fs.children(fp"{directory}/tests")? {
      continue when entry.kind != "file" or ! entry.name.ends_with(".rs")
      let stem = entry.name[..entry.name.byte_len() - 3]
      declared += [stem] when stem not in declared
    }
  }
  for harness in declared {
    found += [{package: name, harness: harness}]
  }
  found
}

test test_rust_harnesses_beyond_the_primary_gates_run_in_their_owner_cases {
  let ctx = fixtures.linux_context(p"/repo")?
  let owners = [
    {path: "src/syntax/token.rs", stage: "test-syntax-unit", words: ["-p", "xsh", "--lib", "syntax::"], debug: true},
    {path: "src/modules/json.rs", stage: "test-modules-unit", words: ["-p", "xsh", "--lib", "modules::", "--skip", "modules::linux::real::netlink::tests::live_raw_reply_capture_or_replay_uses_the_network_decoder"], debug: true},
    {path: "src/runner.rs", stage: "test-runner-unit", words: ["-p", "xsh", "--lib", "runner::"], debug: true},
    {path: "src/runtime/value.rs", stage: "test-runtime-unit", words: ["-p", "xsh", "--lib", "runtime::", "formal_bridge::raw_full::image_round_trip::awk_program_image_write", "formal_bridge::raw_full::image_round_trip::awk_program_image_checked_start", "formal_bridge::raw_full::image_round_trip::awk_program_image_cached_", "formal_bridge::raw_full::image_round_trip::write_lean_raw_ir_modules"], debug: true},
    {path: "src/trace.rs", stage: "test-trace-unit", words: ["-p", "xsh", "--lib", "trace::"], debug: true},
    {path: "src/stdlib.rs", stage: "test-stdlib-unit", words: ["-p", "xsh", "--lib", "stdlib::", "--skip", "stdlib::tests::cold_start_phase_profile"], debug: true},
    {path: "src/loader.rs", stage: "test-loader-unit", words: ["-p", "xsh", "--lib", "loader::"], debug: true},
    {path: "src/loader/module_graph.rs", stage: "test-loader-unit", words: ["-p", "xsh", "--lib", "loader::"], debug: true},
    {path: "tests/sema_bundle_view.rs", stage: "test-sema-bundle-view", words: ["-p", "xsh", "--test", "integration", "sema_bundle_view::"], debug: false},
    {path: "tests/stdlib_port.rs", stage: "test-stdlib-port", words: ["-p", "xsh", "--test", "integration", "stdlib_port::"], debug: false},
    {path: "src/diagnostic.rs", stage: "test-core-unit", words: ["-p", "xsh", "--lib", "--skip", "sema::"], debug: true},
    {path: "src/diagnostic.rs", stage: "test-core-integration", words: ["-p", "xsh", "--test", "integration", "--skip", "runtime::"], debug: false},
    {path: "src/diagnostic.rs", stage: "test-core-compat-extra", words: ["-p", "xsh", "--test", "core_compat_extra", "--skip", "split::", "--skip", "date_clock::test_date_set_valid"], debug: false},
    {path: "src/diagnostic.rs", stage: "test-ambient-fs-policy", words: ["-p", "xsh", "--test", "ambient_fs_policy"], debug: true},
    {path: "crates/xsh-allocator/global.rs", stage: "test-allocator-global", words: ["-p", "xsh-allocator", "--test", "global"], debug: false},
    {path: "crates/xsh-root/src/lib.rs", stage: "test-root-security", words: ["-p", "xsh-root", "--test", "security"], debug: true},
    {path: "crates/xsh-root/src/transfer.rs", stage: "test-fs-transfer", words: ["-p", "xsh", "--test", "fs_transfer"], debug: false},
    {path: "crates/xsh-fs/src/discover.rs", stage: "test-fs-engine-discover", words: ["-p", "xsh-fs", "--test", "discover"], debug: true},
    {path: "crates/xsh-fs/src/remove.rs", stage: "test-fs-engine-remove", words: ["-p", "xsh-fs", "--test", "remove"], debug: true},
    {path: "crates/xsh-fs/tests/newest.rs", stage: "test-fs-engine-newest", words: ["-p", "xsh-fs", "--test", "newest"], debug: true},
    {path: "crates/xsh-fs/src/stale.rs", stage: "test-fs-engine-stale", words: ["-p", "xsh-fs", "--test", "stale"], debug: true},
    {path: "crates/xsh-fs/src/planned.rs", stage: "test-fs-engine-planned", words: ["-p", "xsh-fs", "--test", "planned"], debug: true},
    {path: "crates/xsh-fs/src/scan.rs", stage: "test-fs-engine-scan", words: ["-p", "xsh-fs", "--test", "indexed_scan"], debug: true},
    {path: "crates/xsh-fs/src/tree.rs", stage: "test-fs-engine-unit", words: ["-p", "xsh-fs", "--lib"], debug: true},
    {path: "crates/xsh-net/src/lib.rs", stage: "test-net-unit", words: ["-p", "xsh-net", "--lib"], debug: true},
    {path: "crates/xsh-net/tests/explicit_dns.rs", stage: "test-net-explicit-dns", words: ["-p", "xsh-net", "--test", "explicit_dns"], debug: true},
    {path: "crates/graviola-cpu/src/lib.rs", stage: "test-graviola-cpu-unit", words: ["-p", "graviola-cpu", "--lib"], debug: true},
    {path: "crates/xsh-registry/tests/api_reference.rs", stage: "test-registry-reference", words: ["-p", "xsh-registry", "--test", "api_reference"], debug: true},
    {path: "crates/xsh-registry/tests/standard_module_contracts.rs", stage: "test-registry-module-contracts", words: ["-p", "xsh-registry", "--test", "standard_module_contracts"], debug: true},
    {path: "crates/xsh-registry/src/errors.rs", stage: "test-registry-runtime-codes", words: ["-p", "xsh", "--lib", "trace::lean::"], debug: true},
    {path: "crates/xsh-fuzz/src/driver.rs", stage: "test-effect-oracle", words: ["-p", "xsh-fuzz", "--test", "effect_oracle"], debug: true},
    {path: "crates/xsht/src/lint.rs", stage: "test-tooling-unit", words: ["-p", "xsht", "--lib", "--skip", "sugar_expansion_tests", "--skip", "desugar_tests"], debug: true},
    {path: "crates/xshi/src/lib.rs", stage: "test-xshi-unit", words: ["-p", "xshi", "--lib"], debug: true},
    {path: "crates/xshi/src/lib.rs", stage: "test-xshi-cli", words: ["-p", "xsh", "--test", "xshi_cli"], debug: false},
    {path: "crates/xshi/src/lib.rs", stage: "test-xshi-parity", words: ["-p", "xsh", "--test", "xshi_parity", "--test-threads=4"], debug: false},
  ]
  for owner in owners {
    let plan = gates.lane_plan(ctx, tests.Verification, gates.select([owner.path])?)?
    let matching = [spec for spec in plan |> where .stage == owner.stage]
    assert matching.len() == 1
    for word in owner.words {
      assert word in matching[0].argv
    }
    let profiled = "--profile" in matching[0].argv
    assert profiled != owner.debug
  }
  assert gates.select(["crates/xshi/src/lib.rs"])?.areas == [gates.Interactive]
  assert gates.select(["tests/sema_bundle_view.rs"])?.areas == [gates.Checker]
  assert gates.select(["tests/stdlib_port.rs"])?.areas == [gates.Stdlib, gates.Api]
}

# The harnesses and the products build one `xsh` library: a test build of `xshi`
# selects `xsh/default` through its development dependency.
test test_interactive_harnesses_run_in_the_product_target {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.lane_plan(ctx, tests.Verification, gates.select(["crates/xshi/src/lib.rs"])?)?
  let harnesses = [spec for spec in plan |> where .stage.starts_with("test-xshi-")]
  assert harnesses.len() == 4
  for spec in harnesses {
    assert "--target-dir" not in spec.argv, spec.stage
  }
  let parity = [spec for spec in harnesses |> where .stage == "test-xshi-parity"][0]
  assert gates.harness_arguments(parity.argv) == ["--test-threads=4"]
}

test test_harness_selection_ignores_thread_count_options {
  let harness = "/work/target/parity"
  assert gates.harness_selects("scenarios::l_forms", [harness, "--test-threads=4"])
  assert gates.harness_selects("scenarios::l_forms", [harness, "--test-threads", "4"])
  assert gates.harness_selects("scenarios::l_forms", [harness, "scenarios::", "--test-threads=4"])
  assert ! gates.harness_selects("builtins::cd", [harness, "scenarios::", "--test-threads=4"])
  assert ! gates.harness_selects("scenarios::l_forms", [harness, "--skip", "l_forms", "--test-threads=4"])
  assert ! gates.harness_selects("scenarios::l_forms", [harness, "--test-threads"])
  assert ! gates.harness_selects("scenarios::l_forms", [harness, "--include-ignored"])
}

test test_harness_selection_matches_any_exact_filter_unless_skipped {
  let harness = "/work/target/focused"
  let argv = [harness, "alpha::one", "beta::two", "--exact", "--skip", "alpha::one"]
  assert gates.harness_selects("beta::two", argv)
  assert ! gates.harness_selects("alpha::one", argv)
  assert ! gates.harness_selects("beta::two_extra", argv)
}

proc ignored_library_tests(repository: Path) [fs, error] -> Result[List[Str], Error] {
  let source_root = fp"{repository}/src"
  let ids: List[Str] = collect {
    for entry in fs.walk(source_root)? {
      continue when entry.kind != "file" or ! entry.name.ends_with(".rs")
      let text = entry.path.read_text()?
      continue when "#[ignore" not in text
      let owner = entry.path.relative_to(source_root).display().replace("/mod.rs", with: "").replace(".rs", with: "").replace("/", with: "::")
      var ignored = false
      for line in text.split("\n") {
        if line.trim().starts_with("#[ignore") {
          ignored = true
        } else if ignored and line.trim().starts_with("fn ") {
          let name = line.trim().split("(")[0].byte_slice(3)
          yield if line.starts_with("fn ") { f"{owner}::{name}" } else { f"{owner}::tests::{name}" }
          ignored = false
        }
      }
    }
  }
  ids
}

test test_rust_cases_select_no_ignored_test {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.lane_plan(ctx, tests.Verification, gates.select([@harness_owner_paths, "formal/Xsh/Runtime/Codes.lean"])?)?
  let library = ignored_library_tests(fs.cwd()?)?
  assert "trace::lean::tests::write_lean_runtime_codes" in library
  let selected: List[Str] = collect {
    for spec in plan {
      continue when spec.executable != "cargo" or spec.argv[1] != "test" or "xsh" not in spec.argv
      let harness = [spec.stage, @gates.harness_arguments(spec.argv)]
      for id in library {
        yield f"{spec.stage} {id}" when "--lib" in spec.argv and gates.harness_selects(id, harness)
      }
      yield f"{spec.stage} writes the grammar corpus" when "integration" in spec.argv and gates.harness_selects("grammar::write_lean_grammar_corpus", harness)
    }
  }
  assert selected.is_empty(), selected.join("\n")
}

test test_compile_residual_cases_skip_only_prefixes_another_case_runs {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.lane_plan(ctx, tests.Verification, gates.select(harness_owner_paths)?)?
  for residual in [spec for spec in plan if spec.stage in ["test-core-unit", "test-core-integration"]] {
    let harness_word = if "--lib" in residual.argv { "--lib" } else { "integration" }
    var index = 0
    while index < residual.argv.len() {
      if residual.argv[index] == "--skip" {
        let prefix = residual.argv[index + 1]
        let owners = [spec for spec in plan if spec.stage != residual.stage and prefix in spec.argv and harness_word in spec.argv and "xsh" in spec.argv]
        assert ! owners.is_empty()
      }
      index += 1
    }
  }
}

test test_every_workspace_rust_harness_has_a_change_case {
  let repository = fs.cwd()?
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.lane_plan(ctx, tests.Verification, gates.select(harness_owner_paths)?)?
  let owned = planned_harnesses(plan)
  let root = toml.read(fp"{repository}/Cargo.toml")?.require(Record)?
  var directories = [repository]
  for member in root.get("workspace")?.require(Record)?.get("members")?.require(List[Str])? {
    directories += [fp"{repository}/{member}"]
  }
  let declared: List[RustHarness] = collect {
    for directory in directories {
      yield @declared_harnesses(directory)?
    }
  }
  assert declared.len() > 40
  for harness in declared {
    continue when harness in harnesses_run_outside_change_cases or harness in harnesses_without_tests
    assert harness in owned
  }
}

test test_the_shell_product_is_a_link_to_the_built_program {
  let ctx = fixtures.linux_context(p"/repo")?
  let steps = tests.product_builds(ctx, tests.Verification, gates.laputa_products("laputa/pm.execute/reuse-count"))?
  let directory = f"/repo/target/{ctx.target.triple}/verification"
  assert steps.len() == 2
  assert "xshi" not in steps[0].argv
  assert steps[1].argv == ["ln", "-sf", "xsh", f"{directory}/xshi"]
}

test test_soundness_leaf_gates_skip_product_builds {
  let ctx = fixtures.linux_context(p"/repo")?

  let soundness = gates.lane_plan(ctx, tests.Verification, gates.select(["crates/xsh-fuzz/src/driver.rs"])?)?
  assert [spec.stage for spec in soundness] == ["test-soundness", "test-fuzz-unit", "test-effect-oracle"]

  let no_products = tests.product_builds(ctx, tests.Verification, [])?
  assert no_products.is_empty()
}

test test_memory_and_documentation_gates_build_only_their_cli_products {
  let ctx = fixtures.linux_context(p"/repo")?

  let memory = gates.lane_plan(ctx, tests.Verification, gates.select(["src/frontend_stats.rs"])?)?
  assert [spec.stage for spec in memory] == ["test-products", "test-frontend-memory", "frontend-memory-report"]
  assert memory[0].argv[1..] == [
    "build", "--locked", "--profile", "verification", "--target", ctx.target.triple,
    "-p", "xsht", "--bin", "xsht",
  ]

  let documentation = gates.lane_plan(ctx, tests.Verification, gates.select(["docs/TESTING.md"])?)?
  assert [spec.stage for spec in documentation] == ["test-products"]
  assert documentation[0].argv[1..] == [
    "build", "--locked", "--profile", "verification", "--target", ctx.target.triple,
    "-p", "xsh", "--bins", "-p", "xsht", "--bin", "xsht",
  ]
}

test test_route_witness_selector_avoids_duplicate_cli_and_native_runs {
  let ctx = fixtures.linux_context(p"/repo")?
  let selected = gates.select([
    "src/runtime/eval/route_witness.rs",
    "crates/xsht/tests/cli.rs",
    "tests/xsh/stdlib/env.xsh",
  ])?
  let plan = gates.lane_plan(ctx, tests.Verification, selected)?
  let stages = [spec.stage for spec in plan]
  assert "test-tooling" in stages
  assert "test-route-witness-cli" not in stages
  assert "native-route-witness-env" not in stages
  assert "native-tests/xsh/stdlib/env.xsh" in stages
}

test test_process_plan_uses_the_selected_target_profile_and_required_oracles {
  for ctx in [fixtures.linux_context(p"/repo")?, fixtures.linux_aarch64_context(p"/repo")?] {
    for profile in [tests.Verification, tests.Release] {
      let plan = tests.rust_plan(ctx, profile, privileged: true)?
      let stages = [spec.stage for spec in plan]
      assert "test-xsht" in stages
      assert "test-soundness" in stages
      assert "test-linux-priv-core_compat_extra" in stages
      assert "test-linux-priv-linux_priv" in stages
      for unit in ci_shards.lint_slice_units() {
        assert unit in stages
      }
      assert "test-lib" in stages
      let xsht_unit = [spec for spec in plan |> where .stage == "test-xsht-unit"]
      assert xsht_unit.len() == 1
      assert xsht_unit[0].argv[7..] == ["-p", "xsht", "--lib"]
      let allocator = [spec for spec in plan |> where .stage.starts_with("test-allocator-")]
      assert [spec.argv[7..] for spec in allocator] == [
        ["-p", "xsh-allocator", "--lib"],
        ["-p", "xsh-allocator", "--test", "allocator"],
        ["-p", "xsh-allocator", "--test", "fork"],
        ["-p", "xsh-allocator", "--test", "global"],
      ]
      let privileged = [spec for spec in plan |> where .stage.starts_with("test-linux-priv-")]
      assert [spec.argv[10] for spec in privileged] == ["core_compat_extra", "linux_priv"]
      for spec in privileged {
        assert spec.argv[9] == "--test"
        assert "--ignored" in spec.argv
        assert "--features" not in spec.argv
      }
      assert privileged[0].argv[12..] == [
        "--ignored", "--nocapture", "privilege::", "rm::", "cp::privileged::",
        "--skip", "cp::privileged::test_cp_recursive_block_device_",
        "--skip", "cp::privileged::test_cp_reflink_always_override",
      ]
      let ordinary = [spec for spec in plan |> where .stage.starts_with("test-rust-")]
      assert [spec.argv[10] for spec in ordinary] == [
        "integration", "ambient_fs_policy", "symbol_plateau", "core_compat_boundaries", "core_compat_extra", "fs_transfer",
      ]
      for spec in ordinary {
        assert spec.argv[9] == "--test"
        assert spec.argv[spec.argv.len() - 4..] == ["--skip", "split::", "--skip", "runtime::coverage::"]
      }
      for spec in plan {
        assert "--target" in spec.argv
        assert ctx.target.triple in spec.argv
        assert ! spec.environment.keys().is_empty()
        assert tests.profile_name(profile) in spec.argv
        if spec.stage == "test-lib" or spec.stage.ends_with("-unit") {
          assert "--lib" in spec.argv
        } else {
          assert "--lib" not in spec.argv
        }
      }
      let product_build = [spec for spec in plan |> where .stage == "test-products"][0]
      assert product_build.argv[1..] == [
        "build", "--locked", "--profile", tests.profile_name(profile), "--target", ctx.target.triple,
        "-p", "xsh", "--bins", "-p", "xsht", "--bin", "xsht",
      ]
      let xsht_integration = [spec for spec in plan |> where .stage == "test-xsht"][0]
      assert xsht_integration.argv[xsht_integration.argv.len() - 4..] == [
        "--skip", "lint_format_invariance::formatting_preserves_lints_on_laputa_corpus",
        "--skip", "lint_performance::repository_lint_is_clean_within_wall_budget",
      ]
      assert tests.xsht_integration_exclusions == xsht_integration.argv[xsht_integration.argv.len() - 4..]
      assert "examples::example_corpus_lints_without_warnings" not in tests.xsht_integration_exclusions
      assert "lint_performance::lint_gate_terminates_and_reaps_process_at_wall_deadline" not in tests.xsht_integration_exclusions
      let product = tests.product_path(ctx, profile, tests.Xsht)
      assert product == fp"/repo/target/{ctx.target.triple}/{tests.profile_name(profile)}/xsht"
    }
  }
}

test test_lane_native_selection_never_requests_a_full_native_suite {
  let ctx = fixtures.linux_context(p"/repo")?
  let selection = gates.select(["src/sema/check/records.rs", "tests/xsh/retry.xsh"])?
  let plan = gates.lane_plan(ctx, tests.Verification, selection)?
  let native = [spec for spec in plan |> where .executable.ends_with("/xsht")]
  assert native.len() == 2
  for spec in native {
    assert spec.argv.len() == 3
    assert spec.argv[1] == "test"
    assert spec.argv[2] != ""
  }
  assert native[1].argv[2] == "tests/xsh/retry.xsh"

  let native_file = gates.lane_plan(ctx, tests.Verification, gates.select(["tests/xsh/retry.xsh"])?)?
  assert [spec.stage for spec in native_file] == ["test-products", "native-tests/xsh/retry.xsh"]
  assert native_file[0].argv[1..] == [
    "build", "--locked", "--profile", "verification", "--target", ctx.target.triple,
    "-p", "xsh", "--bins", "-p", "xsht", "--bin", "xsht",
  ]
}

test test_core_test_files_select_one_file_and_shared_paths_keep_core_coverage {
  let ctx = fixtures.linux_context(p"/repo")?
  for test_file in ["core/tests/test-taskset.xsh", "core/tests/test-lsmem.xsh"] {
    let leaf = gates.select([test_file])?
    assert leaf.areas.is_empty()
    assert leaf.native_files == [test_file]

    let leaf_plan = gates.lane_plan(ctx, tests.Verification, leaf)?
    assert [spec.stage for spec in leaf_plan] == ["test-products", f"native-{test_file}"]
    let native = leaf_plan[1]
    assert native.argv[1..] == ["test", test_file]
  }

  for changed_path in ["core/lsmem.xsh", "core/tests/support/uu.xsh"] {
    let shared = gates.select([changed_path])?
    assert shared.areas == [gates.Core]
    assert shared.native_files.is_empty()

    let shared_plan = gates.lane_plan(ctx, tests.Verification, shared)?
    assert [spec.stage for spec in shared_plan] == ["test-products", "native-core/tests"]
    assert shared_plan[1].argv[1..] == ["test", "core/tests"]
  }
}

test test_explicit_unsupported_test_profiles_fail_instead_of_using_a_default {
  for requested in ["dev", "", "custom"] {
    env ({DIST_PROFILE: requested}) {
      match tests.execution_profile() {
        Ok(_) => test.fail(f"unsupported profile {requested} was accepted")
        Err(error) => assert error.message == "TestProfileError.Unsupported"
      }
    }
  }
  env ({DIST_PROFILE: "verification"}) { assert tests.execution_profile()? == .Verification }
  env ({DIST_PROFILE: "release"}) { assert tests.execution_profile()? == .Release }
  env ({DIST_PROFILE: "dist"}) { assert tests.execution_profile()? == .Dist }
  let ctx = fixtures.linux_context(p"/repo")?
  assert tests.profile_name(tests.Dist) == "dist"
  assert tests.product_path(ctx, tests.Dist, tests.Xsht) == fp"/repo/target/{ctx.target.triple}/dist/xsht"
  assert tests.product_builds(ctx, tests.Dist, tests.all_products()) is Err(_)
  assert tests.product_builds(ctx, tests.Dist, []) == Ok([])
}


test test_fixtures_select_their_owner_instead_of_running_as_native_modules {
  let selected = gates.select(["tests/fixtures/syntax/valid/literal.xsh", "tests/fixtures/sema/invalid/type.xsh", "tests/fixtures/runtime/loop.xsh", "tests/fixtures/frontend-indexed/stages.xsh"])?
  assert selected.areas == [gates.Syntax, gates.Checker, gates.Runtime, gates.Memory]
  assert selected.native_files.is_empty()
  assert gates.areas_for("src/runtime/eval/lower/calls.rs")? == [gates.Lowering]
  assert gates.areas_for("src/syntax/grammar/productions.rs")? == [gates.Syntax, gates.Grammar, gates.Docs]
}

test test_catalog_and_xsht_exclusions_preserve_the_selected_verification_scope {
  let ctx = fixtures.linux_context(p"/repo")?
  let selected = gates.select(["src/stdlib.rs", "crates/xsht/src/lint.rs", "crates/xsht/tests/syntax.rs"])?
  let plan = gates.lane_plan(ctx, tests.Verification, selected)?
  let catalog = [spec for spec in plan |> where .stage == "test-stdlib-catalog"]
  assert catalog.len() == 1
  assert "--lib" in catalog[0].argv
  assert "--profile" not in catalog[0].argv
  assert "stdlib::tests::every_catalog_module_parses_checks_and_lowers" in catalog[0].argv
  for spec in plan {
    if spec.stage == "test-tooling" {
      assert "lint_format_invariance::formatting_preserves_lints_on_laputa_corpus" in spec.argv
      assert "syntax::formatter_is_idempotent_on_laputa_corpus" in spec.argv
      assert "lint_performance::repository_lint_is_clean_within_wall_budget" in spec.argv
      assert "--skip" in spec.argv
    }
    if spec.stage == "test-syntax" {
      assert "xsht" in spec.argv
      assert "integration" in spec.argv
      assert "syntax::formatter_is_idempotent_on_laputa_corpus" in spec.argv
      assert "--skip" in spec.argv
    }
    if spec.stage == "test-grammar-rust" {
      assert "xsh" in spec.argv
      assert "grammar::" in spec.argv
    }
  }
}

test test_batch_automatic_checks_use_retained_repository_gates {
  let ctx = fixtures.linux_context(p"/repo")?
  let checks = gates.batch_checks(ctx, tests.Verification)
  assert [spec.stage for spec in checks] == ["batch-check", "batch-lint", "batch-diff", "batch-ratchets"]
  let ratchets = checks[3]
  assert ratchets.argv[1..] == ["dev/ratchets.xsh", "check", "--root", ctx.root.display(), "--report", ".work/gate/ratchets.json"]
  for spec in checks {
    assert spec.executable != "python3"
    assert [arg for arg in spec.argv |> where .starts_with("dev/compat/")].is_empty()
  }
  let retained = gates.select(["dev/checks/inventory.xsh"])?
  assert retained.areas == [gates.Automation]
  assert retained.native_files.is_empty()
  let origin_data = gates.select(["core/tests/origins/freeze.json"])?
  assert origin_data.areas.is_empty()
  assert origin_data.native_files == ["dev/tests/test-repository-contracts.xsh", "dev/tests/test-repository-checks.xsh"]
}

pure cargo_flag_values(argv: List[Str], flag: Str) -> List[Str] {
  var expects_value = false
  collect {
    for word in argv {
      break when word == "--"
      yield word when expects_value
      expects_value = word == flag
    }
  }
}

test test_rust_prebuilds_compile_every_plan_test_target_without_unplanned_library_tests {
  for ctx in [fixtures.linux_context(p"/repo")?, fixtures.linux_aarch64_context(p"/repo")?] {
    for privileged in [true, false] {
      let plan = tests.rust_plan(ctx, tests.Verification, privileged:)?
      let prebuilds = tests.rust_prebuilds(ctx, tests.Verification, privileged:)?
      for spec in prebuilds {
        assert spec.argv[..3] == ["cargo", "test", "--no-run"]
        assert ctx.target.triple in spec.argv
        assert ! spec.environment.keys().is_empty()
      }
      assert [cargo_flag_values(spec.argv, "-p") for spec in prebuilds |> where "--lib" in .argv] == [["xsh"], ["oxish-client", "xsht", "xshi"]]
      for spec in plan |> where .argv[1] == "test" {
        let package = cargo_flag_values(spec.argv, "-p")[0]
        let target = cargo_flag_values(spec.argv, "--test")
        let covering = if package in [library.package for library in tests.library_crates] {
          [build for build in prebuilds |> where "--tests" in .argv and cargo_flag_values(.argv, "-p") == [package]]
        } else if target.is_empty() {
          [build for build in prebuilds |> where "--lib" in .argv and package in cargo_flag_values(.argv, "-p")]
        } else {
          [build for build in prebuilds |> where package in cargo_flag_values(.argv, "-p") and target[0] in cargo_flag_values(.argv, "--test")]
        }
        assert covering.len() == 1 or (package == "xsh-allocator" and target.is_empty())
      }
    }
  }
}

test test_ci_skip_extends_only_the_xsh_package_test_units {
  let plan = tests.rust_plan(fixtures.linux_aarch64_context(p"/repo")?, tests.Verification, privileged: true)?
  let skips = ["--skip", "runtime::process::port", "--skip", "other"]
  env ({XSH_CI_SKIP: " runtime::process::port  other "}) {
    for spec in plan {
      let adjusted = tests.with_ci_skips(spec)?
      if spec.stage in ["test-lib", "test-xshi-cli"] {
        assert adjusted == {...spec, argv: [@spec.argv, "--", @skips]}
      } else if spec.stage == "test-xshi-parity" or spec.stage.starts_with("test-rust-") or spec.stage.starts_with("test-linux-priv-") {
        assert adjusted == {...spec, argv: [@spec.argv, @skips]}
      } else {
        assert adjusted == spec
      }
    }
  }
  env ({XSH_CI_SKIP: ""}) {
    for spec in plan {
      assert tests.with_ci_skips(spec)? == spec
    }
  }
}

test test_batch_preserves_rust_plan_and_bounds_native_case_admission { |ctx|
  let fixture_root = test.temp_dir(ctx, name: "batch-native-admission")?
  fixture_root.chmod(0o777)
  let work_root = fp"{fixture_root}/.work"
  work_root.mkdir()
  work_root.chmod(0o2777)
  let target_dir = fp"{fixture_root}/target"
  target_dir.mkdir()
  let product_dir = fp"{target_dir}/x86_64-unknown-linux-musl/verification"
  product_dir.parent().mkdir()
  product_dir.mkdir()
  let observed = fp"{fixture_root}/native-argv"
  fp"{product_dir}/xsht".write(
    f"""#!{ctx.xsh_bin}
p"{observed}".write(args.join("|"))?
""",
    mode: 0o755,
  )
  let workflow_context = fixtures.linux_context(fixture_root, "verification")?
  let rust_plan = tests.rust_plan(workflow_context, tests.Verification, privileged: true)?
  assert [spec.stage for spec in rust_plan] == [
    "test-products",
    "test-rust-integration", "test-rust-ambient_fs_policy", "test-rust-symbol_plateau", "test-rust-core_compat_boundaries",
    "test-rust-core_compat_extra", "test-rust-fs_transfer",
    "test-soundness", "test-lib", "test-xsht-unit", "test-allocator-unit", "test-allocator-raw", "test-allocator-fork", "test-allocator-global",
    @ci_shards.lint_slice_units(), "test-xsht",
    "test-ssh-unit", @[f"test-ssh-{harness}" for harness in tests.ssh_offline_harnesses],
    "test-xshi-unit", "test-xshi-cli", "test-xshi-parity", "test-xshi-preparation",
    @[library.stage for library in tests.library_tests()],
    "test-linux-priv-core_compat_extra", "test-linux-priv-linux_priv",
  ]

  if unix.id()?.euid == 0 {
    env ({HOST_UID: "1000", HOST_GID: "1000"}) {
      tests.native(workflow_context, tests.Verification, ["--jobs", "8"])
    }
  } else {
    tests.native(workflow_context, tests.Verification, ["--jobs", "8"])
  }
  assert observed.read_text()? == "test|--jobs|8"
}

test test_docker_gate_evaluates_context_root_path_expression { |ctx|
  if ! p"/usr/local/bin/mold".exists() { test.skip("requires the host mold linker") }
  let repository = fs.cwd()?
  let tools = test.temp_dir(ctx, name: "docker-gate-tools")?
  let cargo_home = fp"{tools}/cargo"
  let cargo_bin = fp"{cargo_home}/bin"
  cargo_home.mkdir()
  cargo_bin.mkdir()
  for tool in ["kache", "kache-engine"] {
    fp"{cargo_bin}/{tool}".write(
      f"""#!{ctx.xsh_bin}
exit 0
""",
      mode: 0o755,
    )
  }
  let log = fp"{tools}/docker.log"
  fp"{tools}/docker".write(
    f"""#!{ctx.xsh_bin}
let log = p"{log}"
let previous = if log.exists()? {{ log.read_text()? }} else {{ "" }}
log.write(previous + args.join(" ") + "\\n")?
if "--format" in args {{ print "sha256:0000000000000000000000000000000000000000000000000000000000000000" }}
""",
    mode: 0o755,
  )
  let inherited_path = env.get_or("PATH", "")?
  let result = test.expect(
    ctx,
    f"""
use docker
use fixtures

proc main() [fs, process, env, error, io] -> Result[Unit] {{
  let ctx = fixtures.linux_context(p"{repository}")?
  docker.run_internal(ctx, "gate-lane", false, ["tests/xsh/float-equality.xsh"])?
}}

main()?
""",
    status: 0,
    stdout: [
      "docker-gate-lane target=x86_64-unknown-linux-musl",
    ],
    args: [],
    env: {
      PATH: f"{tools}:{inherited_path}",
      CARGO_HOME: cargo_home,
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      XSH_TEST_IMAGE_BUILD: "0",
      XSH_TEST_IMAGE: "xsh-test:cwd-regression",
    },
  )?
  assert "docker-gate-lane" in result.stdout
  assert log.read_lines()?.len() == 2
  assert "sha256:0000000000000000000000000000000000000000000000000000000000000000" in log.read_text()?
  assert f"{repository}/dev/musl-linker.sh:/usr/local/bin/xsh-mold-linker:ro" in log.read_text()?
}

test test_focused_catalogue_rejects_manual_closure_cycles_and_missing_cases {
  let ctx = fixtures.linux_context(p"/repo")?
  let command = gates.CatalogCase(
    id: "safe", tier: gates.Change, limit: .RuntimeSeconds(30),
    products: [tests.Xsht], prerequisite_ids: [], reasons: ["fixture"],
    execution: .RunCommand({stage: "safe", target: ctx.target.triple,
      executable: "never-start", argv: ["never-start"], cwd: ctx.root, environment: {}}),
  )
  let manual = {...command, id: "full", limit: gates.ManualOwner, execution: gates.ManualFull}
  let alias = {...command, id: "alias", prerequisite_ids: ["full"], execution: gates.Alias}
  let transit = {...command, id: "transit", prerequisite_ids: ["alias"]}
  let cycle = {...command, id: "cycle", prerequisite_ids: ["cycle"]}
  let scenario = {...command, id: "scenario", tier: gates.Scenario}
  let implicit_scenario = {...command, id: "implicit-scenario", prerequisite_ids: ["scenario"]}
  let catalogue = [command, manual, alias, transit, cycle, scenario, implicit_scenario]
  for id in ["full", "alias", "transit", "cycle", "missing", "implicit-scenario"] {
    match gates.resolve_selection(catalogue, ["safe", id], ["safe", id], gates.Change) {
      Ok(_) => test.fail(f"invalid closure {id} was accepted")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  let plan = gates.resolve_selection(catalogue, ["safe", "safe"], ["safe", "safe"], gates.Change)?
  assert [entry.id for entry in plan.cases] == ["safe"]
  assert plan.products == [tests.Xsht]
  assert gates.resolve_selection(catalogue, ["scenario"], ["scenario"], gates.Change)?.cases[0].tier == .Scenario
}

test test_gate_request_rejects_all_nonliteral_full_routes {
  for arguments in [
    ["--batch"], ["--full", "src/sema.rs"], ["--plan", "--full"],
    ["--tier", "full"], ["--tier", "scenario"], ["--tier"],
    ["--case"], ["--case", "--full"], ["--json"], ["--from-plan", "saved.json"],
    ["--status", "--plan"], ["--status", "--json"], ["--full", "--status"],
  ] {
    match gates.parse_request(arguments) {
      Ok(_) => test.fail(f"invalid gate request {arguments.join(" ")} was accepted")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  let _ = gates.parse_request(["--full"])?
  let _ = gates.parse_request(["--plan", "--json", "--tier", "edit", "--case", "safe"])?
  let _ = gates.parse_request(["--status", "--case", "safe", "src/sema.rs"])?
}

test test_catalogue_plans_tokei_without_showcase_fallback_and_marks_unknown_scope {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification,
    ["showcase/tokei.xsh", "unknown/import.xsh"], [], gates.Change)?
  assert [entry.id for entry in plan.cases] == ["showcase/tokei/correctness"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved == ["unknown verification owner: unknown/import.xsh"]
  assert plan.cases[0].reasons == ["showcase/tokei.xsh output and classification contract"]
  match gates.plan_paths(ctx, tests.Verification, [], ["full"], gates.Change) {
    Ok(_) => test.fail("explicit case ID conferred manual authority")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
}

test test_invalid_gate_dispatch_never_starts_docker_or_cargo { |ctx|
  test.timeout(ctx, 120s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-invalid-repository")?
  init_gate_repository(root, repository)
  let tools = test.temp_dir(ctx, name: "gate-forbidden-processes")?
  let marker = fp"{tools}/started"
  for name in ["cargo", "docker"] {
    fp"{tools}/{name}".write(f"""#!{ctx.xsh_bin}
p"{marker}".write("started")?
exit 99
""", mode: 0o755)
  }
  let inherited = env.get_or("PATH", "")?
  # The source observer runs under the running interpreter, which is xsht
  # in this process, so the requests run under xsh as the gate does.
  test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  let context = fixtures.linux_context(p"{root}")?
  for arguments in [["--batch"], ["--full", "src/sema.rs"], ["--case", "full"], ["--tier", "full"], ["--from-plan", "plan.json"]] {{
    match gates.execute_request(context, arguments) {{
      Err(gates.PlanError.Invalid {{..}}) => {{}}
      Err(failure) => fail f"unexpected error for {{arguments.join(" ")}}: {{failure.message}}"
      Ok(_) => fail f"invalid gate request was accepted: {{arguments.join(" ")}}"
    }}
    assert ! p"{marker}".exists()?
  }}
  print "every request was invalid"
}}
main()?
""", status: 0, stdout: ["every request was invalid"], args: [], env: {{
    PATH: f"{tools}:{inherited}",
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    DIST_PROFILE: "verification",
    XSH_TOKEI_REFERENCE: "",
    XSH_TOKEI_CORPUS_ROOT: "",
  }})?
  assert ! marker.exists()?
  for arguments in [
    ["--case", "showcase/tokei/uutils-rust-correctness"],
    ["--case", "showcase/tokei/uutils-rust-correctness", "--case", "core/cat/byte-stream"],
    ["--case", "showcase/tokei/UUTILS-RUST-CORRECTNESS"],
  ] {
    let encoded = json.encode(arguments)?
    test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  let ctx = fixtures.linux_context(p"{root}")?
  let arguments = json.decode({json.encode(encoded)?})?.require(List[Str])?
  gates.execute(ctx, arguments)?
}}
main()?
""", status: 2, args: [], env: {{
      TMPDIR: tools.display(),
      PATH: f"{tools}:{inherited}",
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      DIST_PROFILE: "verification",
      XSH_TOKEI_REFERENCE: "",
      XSH_TOKEI_CORPUS_ROOT: "",
    }})?
    assert ! marker.exists()?
  }
}

test test_tokei_gate_requires_each_external_input_before_launch { |ctx|
  test.timeout(ctx, 90s)
  let repository = fs.cwd()?
  let tools = test.temp_dir(ctx, name: "gate-missing-tokei-input")?
  let marker = fp"{tools}/started"
  for name in ["cargo", "docker"] {
    fp"{tools}/{name}".write(f"""#!{ctx.xsh_bin}
p"{marker}".write("started")?
exit 99
""", mode: 0o755)
  }
  let inherited = env.get_or("PATH", "")?
  for inputs in [["", "/corpus"], ["/reference", ""]] {
    let encoded = json.encode(inputs)?
    test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  let ctx = fixtures.linux_context(p"{repository}")?
  let inputs = json.decode({json.encode(encoded)?})?.require(List[Str])?
  env XSH_TOKEI_REFERENCE=inputs[0] XSH_TOKEI_CORPUS_ROOT=inputs[1] {{
    gates.execute(ctx, ["--case", "showcase/tokei/uutils-rust-correctness"])?
  }}
}}
main()?
""", status: 2, args: [], env: {{
      PATH: f"{tools}:{inherited}",
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    }})?
    assert ! marker.exists()?
  }
}

test test_catalogue_core_case_keeps_product_dependencies_separate_from_ownership {
  let ctx = fixtures.linux_context(p"/repo")?
  let heavy = "core/tests/test-lsmem.xsh::test_lsmem_util_linux_2_42_4_upstream_x86_64_16g"
  let module_tests = [line for line in fp"{fs.cwd()?}/core/tests/test-lsmem.xsh".read_text()?.split("\n") if line.starts_with("test ")]
  var expected = ["test"]
  for line in module_tests {
    let id = f"core/tests/test-lsmem.xsh::{line.split(" ")[1]}"
    expected += ["--exact-id", id] when id != heavy
  }
  assert expected.len() == 1 + 2 * (module_tests.len() - 1)
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/lsmem.xsh"], [], gates.Edit)?
  assert plan.tier == .Edit
  assert [entry.id for entry in plan.cases] == ["core/lsmem/correctness"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == expected
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("core correctness was not a native command")
  }
}

test test_lsmem_change_adds_the_exact_native_tests_outside_its_own_module {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/lsmem.xsh"], [], gates.Change)?
  assert [entry.id for entry in plan.cases] == ["core/lsmem/correctness", "core/lsmem/heavy-inventory", "core/lsmem/consumers"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[1].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == ["test", "--exact-id", "core/tests/test-lsmem.xsh::test_lsmem_util_linux_2_42_4_upstream_x86_64_16g"]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("the heavy lsmem case was not one exact native command")
  }
  assert plan.cases[1].tier == .Change
  match plan.cases[2].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "core/tests/test-util-linux-contexts.xsh::test_util_linux_context_terminal_rooted_memory",
      "--exact-id", "core/tests/test-util-linux-io-boundaries.xsh::test_util_linux_lsmem_preserves_raw_sysroot_argv",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("lsmem consumers were not one exact native command")
  }
  match gates.plan_paths(ctx, tests.Verification, ["core/lsmem.xsh"], ["core/lsmem/consumers"], gates.Edit) {
    Ok(_) => test.fail("Edit accepted a Change-only case")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
}

test test_net_change_selects_unprivileged_download_command_tests {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let plan = gates.plan_paths(ctx, tests.Verification, ["crates/xsh-net/src/lib.rs"], [], gates.Change)?
  assert plan.unresolved.is_empty()
  for file in ["core/tests/test-curl.xsh", "core/tests/test-wget.xsh"] {
    let cases = [entry for entry in plan.cases if entry.id == f"native-{file}"]
    assert cases.len() == 1, f"missing native case for {file}"
    match cases[0].execution {
      gates.RunCommand(spec) => assert spec.argv[1..] == ["test", file]
      gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("download command case was not a native test")
    }
  }
}

test test_core_change_selects_the_applet_module_and_reports_shared_paths_as_gaps {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let ls_plan = gates.plan_paths(ctx, tests.Verification, ["core/ls.xsh"], [], gates.Change)?
  assert [entry.id for entry in ls_plan.cases] == ["native-core/tests/test-ls.xsh"]
  assert ls_plan.unresolved.len() == 1 and ls_plan.unresolved[0].starts_with("core/tests/test-ls.xsh: 1 of ")
  for shared in ["core/lib/accounts.xsh", "core/blkid.xsh"] {
    let plan = gates.plan_paths(ctx, tests.Verification, [shared], [], gates.Change)?
    assert plan.cases.is_empty()
    assert plan.unresolved == [f"no Change case owns {shared}; its shared core coverage is the explicit native-core/tests scenario"]
    assert plan.available_scenarios == ["native-core/tests"]
  }
  let suite = gates.plan_paths(ctx, tests.Verification, ["core/lib/accounts.xsh"], ["native-core/tests"], gates.Change)?
  assert [entry.id for entry in suite.cases] == ["native-core/tests"]
  assert suite.cases[0].tier == .Scenario
  assert suite.cases[0].limit == gates.RuntimeSeconds(3600)
}

test test_corpus_wide_xsht_tests_are_scenarios_outside_the_change_cases {
  let ctx = fixtures.linux_context(p"/repo")?
  let tooling = gates.plan_paths(ctx, tests.Verification, ["crates/xsht/src/cli/files.rs"], [], gates.Change)?
  assert "test-lint-format-corpus" not in [entry.id for entry in tooling.cases]
  assert "test-lint-format-corpus" in tooling.available_scenarios
}

test test_lane_scope_tables_name_declared_tests_once {
  let root = fs.cwd()?
  var declared: List[Str] = [@gate_lane.root_tests, @gate_lane.namespace_tests, @gate_lane.cgroup_tests]
  for exclusion in gate_lane.lane_exclusions {
    declared += exclusion.tests
  }
  var seen = []
  for id in declared {
    assert id not in seen, f"{id} is declared twice"
    seen += [id]
    let parts = id.split("::")
    assert parts.len() == 2, f"{id} is not FILE::TEST"
    let source = fp"{root}/{parts[0]}".read_text()?
    assert "test " + parts[1] + " {" in source, f"{id} names no native test"
  }
}

test test_lane_groups_are_separate_scenarios_each_selected_alone {
  let ctx = fixtures.linux_context(p"/repo")?
  for pair in [{id: "lane/root-native", tests: gate_lane.root_tests}, {id: "lane/namespace-native", tests: gate_lane.namespace_tests}, {id: "lane/cgroup-native", tests: gate_lane.cgroup_tests}] {
    let plan = gates.plan_paths(ctx, tests.Verification, [], [pair.id], gates.Change)?
    assert [entry.id for entry in plan.cases] == [pair.id]
    assert plan.cases[0].tier == .Scenario
    match plan.cases[0].execution {
      gates.RunCommand(spec) => {
        var expected = ["test"]
        for id in pair.tests { expected += ["--exact-id", id] }
        assert spec.argv[1..] == expected
      }
      gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("the lane case was not one exact native command")
    }
    match gates.parse_request(["--case", pair.id, "--case", "test-api"]) {
      Ok(_) => test.fail("a lane case was accepted beside another case")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
    match gates.parse_request(["--case", pair.id, "docs/TESTING.md"]) {
      Ok(_) => test.fail("a lane case was accepted beside a path")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  assert ! gate_lane.root_tests.is_empty() and ! gate_lane.namespace_tests.is_empty() and ! gate_lane.cgroup_tests.is_empty()
}

test test_a_partly_excluded_native_module_is_reported_with_counts_and_its_scenario {
  let root = fs.cwd()?
  let ctx = fixtures.linux_context(root)?
  var excluded: List[Str] = [@gate_lane.root_tests, @gate_lane.namespace_tests, @gate_lane.cgroup_tests]
  for exclusion in gate_lane.lane_exclusions { excluded += exclusion.tests }
  let cases = [
    {applet: "lslocks", scenarios: []},
    {applet: "chroot", scenarios: ["lane/root-native"]},
    {applet: "lsns", scenarios: ["lane/namespace-native"]},
    {applet: "unshare", scenarios: ["lane/namespace-native"]},
  ]
  for item in cases {
    let applet_file = f"core/tests/test-{item.applet}.xsh"
    let declared = [line for line in fp"{root}/{applet_file}".read_text()?.split("\n") if line.starts_with("test ")].len()
    let outside = [id for id in excluded if id.starts_with(f"{applet_file}::")].len()
    assert outside > 0 and outside < declared
    let plan = gates.plan_paths(ctx, tests.Verification, [f"core/{item.applet}.xsh"], [], gates.Change)?
    assert plan.unresolved.len() == 1, f"{item.applet}: {plan.unresolved.join(";")}"
    assert plan.unresolved[0].starts_with(f"{applet_file}: {outside} of {declared} native tests are outside the unprivileged Linux lane")
    for scenario in item.scenarios { assert scenario in plan.available_scenarios, f"{item.applet} lists {plan.available_scenarios.join(",")}" }
    if item.scenarios.is_empty() { assert "lane/root-native" not in plan.available_scenarios and "lane/namespace-native" not in plan.available_scenarios }
  }
}

test test_a_file_with_cgroup_tests_names_the_cgroup_lane {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  for file in ["core/tests/test-workload.xsh", "tests/xsh/run-cpumax.xsh"] {
    let plan = gates.plan_paths(ctx, tests.Verification, [file], [], gates.Change)?
    assert "lane/cgroup-native" in plan.available_scenarios
    assert plan.unresolved.len() == 1 and "outside the unprivileged Linux lane" in plan.unresolved[0]
  }
}

test test_a_reduced_run_says_so_in_its_verdict_line {
  assert gates.reduced_verdict(29) == "Selected scope: passed, reduced (29 tests outside the lane; see lane/root-native, lane/namespace-native, lane/cgroup-native)"
}

test test_one_native_file_partly_outside_the_lane_is_incomplete_by_case_id_as_by_path {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let by_path = gates.plan_paths(ctx, tests.Verification, ["core/tests/test-lslocks.xsh"], [], gates.Change)?
  let by_case = gates.plan_paths(ctx, tests.Verification, [], ["native-core/tests/test-lslocks.xsh"], gates.Change)?
  assert by_path.unresolved.len() == 1
  assert by_case.unresolved == by_path.unresolved
  assert [entry.id for entry in by_case.cases] == ["native-core/tests/test-lslocks.xsh"]
  let suite = gates.plan_paths(ctx, tests.Verification, [], ["native-tests/xsh/stdlib"], gates.Change)?
  assert suite.unresolved.is_empty()
}

test test_other_platform_tests_do_not_leave_linux_scope_unresolved {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let file = "tests/xsh/tooling-trace.xsh"
  let by_path = gates.plan_paths(ctx, tests.Verification, [file], [], gates.Change)?
  let by_case = gates.plan_paths(ctx, tests.Verification, [], [f"native-{file}"], gates.Change)?
  assert by_path.unresolved.is_empty()
  assert by_case.unresolved.is_empty()
  assert [entry.id for entry in by_path.cases] == [f"native-{file}"]
  assert [entry.id for entry in by_case.cases] == [f"native-{file}"]
}

test test_macos_only_native_tests_are_outside_the_linux_lane {
  let repository = fs.cwd()?
  var other_platform = []
  for exclusion in gate_lane.lane_exclusions {
    other_platform += exclusion.tests when exclusion.missing == gate_lane.other_platform
  }
  let macos_only: List[Str] = collect {
    for folder in ["core/tests", "tests/xsh"] {
      for entry in fs.walk(fp"{repository}/{folder}")? {
        continue when entry.kind != "file" or ! entry.name.ends_with(".xsh")
        let lines = entry.path.read_text()?.split("\n")
        var name = ""
        for index in range(lines.len() - 1) {
          name = lines[index].fields()[1] when lines[index].starts_with("test ")
          let leaves_linux = lines[index].starts_with("  guard system.uname()?.sysname == \"Darwin\" else {") or lines[index].starts_with("  if system.uname()?.sysname != \"Darwin\"")
          yield f"{entry.path.relative_to(repository)}::{name}" when leaves_linux and lines[index + 1].starts_with("    test.skip(")
        }
      }
    }
  }
  assert macos_only.len() >= 7
  let selected = [id for id in macos_only if id not in other_platform]
  assert selected.is_empty(), selected.join("\n")
}

test test_evidence_is_current_only_for_the_target_and_profile_it_ran_on { |ctx|
  let root = test.temp_dir(ctx, name: "evidence-profile")?
  let on_linux = fixtures.linux_context(root)?
  let darwin = fixtures.darwin_context(root)?
  let record = gates.case_evidence_path(on_linux, "check-compile")
  gates.store_evidence(record, "check-compile", "source", [], "x86_64-unknown-linux-musl", "verification")
  let cases = [
    {context: on_linux, profile: "verification", expected: "current (passed"},
    {context: on_linux, profile: "release", expected: "stale (profile changed: verification to release)"},
    {context: darwin, profile: "verification", expected: "stale (target changed: x86_64-unknown-linux-musl to aarch64-apple-darwin)"},
  ]
  for item in cases {
    let state = gates.evidence_state(item.context, record, "check-compile", Ok("source"), item.profile)?
    assert gates.evidence_label(state)?.starts_with(item.expected), gates.evidence_label(state)?
  }
}

test test_evidence_for_a_reduced_native_selection_is_not_labelled_current {
  let reduced = gates.evidence_label(.Reduced(3))?
  assert reduced.starts_with("reduced")
  assert "3 tests outside the lane" in reduced
  assert gates.evidence_label(.Current(1700000000000))?.starts_with("current")
}

test test_evidence_recorded_in_the_container_is_current_on_the_host { |ctx|
  let repository = fs.cwd()?
  let container = test.temp_dir(ctx, name: "evidence-container")?
  let host = test.temp_dir(ctx, name: "evidence-host")?
  let relative = "target/x86_64-unknown-linux-musl/verification/xsh"
  for root in [container, host] {
    fp"{root}/dev".mkdir()
    fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
    fp"{root}/target/x86_64-unknown-linux-musl/verification".mkdir()
    fp"{root}/{relative}".write("fixture\n", mode: 0o755)
  }
  let environment = {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"}
  let record = fp"{host}/record.json"
  let store = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  let container = fixtures.linux_context(p"{container}")?
  let digest = hash.sha256(p"{container}/{relative}")?.hex()
  let product = gates.evidence_product(container, p"{container}/{relative}".display(), digest, 0o755)
  gates.store_evidence(p"{record}", "check-compile", "source", [product], "x86_64-unknown-linux-musl", "verification")?
}}
main()?
"""
  test.expect(ctx, store, status: 0, args: [], env: environment)?
  fp"{container}/{relative}".unlink()
  let observe = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  let host = fixtures.linux_context(p"{host}")?
  print gates.evidence_label(gates.evidence_state(host, p"{record}", "check-compile", Ok("source"), "verification")?)?
}}
main()?
"""
  test.expect(ctx, observe, status: 0, stdout: ["current (passed"], args: [], env: environment)?
  fp"{host}/{relative}".write("changed\n", mode: 0o755)
  test.expect(ctx, observe, status: 0, stdout: ["stale (product changed"], args: [], env: environment)?
}

test test_laputa_evidence_is_current_only_for_the_laputa_checkout_it_ran_against { |ctx|
  let ctx_root = fixtures.linux_context(test.temp_dir(ctx, name: "laputa-evidence")?)?
  let record = gates.case_evidence_path(ctx_root, "laputa/pm.make/plan")
  let ran: gates.LaputaBinding = gates.LaputaBinding(root: "/laputa", source: "a")
  gates.store_evidence(record, "laputa/pm.make/plan", "xsh", [], "x86_64-unknown-linux-musl", "verification", laputa: ran)
  let cases = [
    {observed: ran, expected: "current (passed"},
    {observed: {root: "/laputa", source: "b"}, expected: "stale (Laputa source changed)"},
    {observed: {root: "/elsewhere", source: "a"}, expected: "stale (Laputa root changed)"},
  ]
  for item in cases {
    let state = gates.evidence_state(ctx_root, record, "laputa/pm.make/plan", Ok("xsh"), "verification", laputa: item.observed)?
    assert gates.evidence_label(state)?.starts_with(item.expected)
  }
  let unobserved = gates.evidence_state(ctx_root, record, "laputa/pm.make/plan", Ok("xsh"), "verification")?
  assert gates.evidence_label(unobserved)? == "stale (Laputa checkout not observed; pass --laputa-root)"
  assert tests.Xshi in gates.laputa_products("laputa/pm.execute/reuse-count")
  assert tests.Xshi not in gates.laputa_products("laputa/pm.make/plan")
}

test test_only_the_root_lane_runs_without_a_network {
  assert gates.lane_confinement(["lane/root-native"]) == .Isolated
  assert gates.lane_confinement(["lane/namespace-native"]) == .Namespaces
  assert gates.lane_confinement(["lane/cgroup-native"]) == .Cgroups
  assert gates.lane_confinement(["native-tests/xsh/stdlib"]) == .Default
  assert gates.lane_confinement([]) == .Default
}

test test_a_native_file_with_no_unprivileged_lane_test_is_a_gap_not_a_case {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let gap = "core/tests/test-syslog-libc.xsh has no test the unprivileged Linux lane can run; lane/root-native, lane/namespace-native, lane/cgroup-native run the ones that need root, namespaces or a cgroup of their own"
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/tests/test-syslog-libc.xsh"], [], gates.Change)?
  assert plan.cases.is_empty()
  assert plan.unresolved == [gap]
  match gates.plan_paths(ctx, tests.Verification, [], ["native-core/tests/test-syslog-libc.xsh"], gates.Change) {
    Ok(_) => test.fail("a native file with no unprivileged lane test was offered as a case")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
  let mixed = gates.plan_paths(ctx, tests.Verification, ["tests/xsh/stdlib/linux_namespaces.xsh"], [], gates.Change)?
  assert [entry.id for entry in mixed.cases] == ["native-tests/xsh/stdlib/linux_namespaces.xsh"]
  assert mixed.unresolved.len() == 1 and "outside the unprivileged Linux lane" in mixed.unresolved[0]
}

test test_catalogue_preserves_documentation_verification_and_products {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["docs/TESTING.md"], [], gates.Change)?
  assert [entry.id for entry in plan.cases] == ["check-docs"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.cases[0].execution == .DocumentationCheck
}

test test_readme_routes_to_the_documentation_gate {
  let ctx = fixtures.linux_context(p"/repo")?
  for paths in [["README.md"], ["README.md", "docs/TESTING.md"]] {
    let plan = gates.plan_paths(ctx, tests.Verification, paths, [], gates.Change)?
    assert plan.unresolved.is_empty()
    assert [entry.id for entry in plan.cases] == ["check-docs"]
    assert plan.cases[0].execution == .DocumentationCheck
  }
  let mixed = gates.plan_paths(ctx, tests.Verification, ["README.md", "unknown/README.md"], [], gates.Change)?
  assert [entry.id for entry in mixed.cases] == ["check-docs"]
  assert mixed.unresolved == ["unknown verification owner: unknown/README.md"]
}

test test_catalogue_preserves_combined_route_witness_exclusions {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification,
    ["src/runtime/eval/route_witness.rs", "crates/xsht/src/commands.rs", "tests/xsh/stdlib/env.xsh"], [], gates.Change)?
  let ids = [entry.id for entry in plan.cases]
  assert "test-route-witness-unit" in ids
  assert "test-route-witness-cli" not in ids
  assert "native-route-witness-env" not in ids
  assert "native-tests/xsh/stdlib/env.xsh" in ids
  let exact = gates.plan_paths(ctx, tests.Verification, [], ["test-route-witness-cli"], gates.Change)?
  assert [entry.id for entry in exact.cases] == ["test-route-witness-cli"]
}

test test_edit_rejects_change_only_cases_before_execution {
  let ctx = fixtures.linux_context(p"/repo")?
  for changed_path in ["src/sema/check/records.rs", "docs/TESTING.md"] {
    match gates.plan_paths(ctx, tests.Verification, [changed_path], [], gates.Edit) {
      Ok(_) => test.fail("Edit admitted a Change-only case")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  assert gate_execution.limit_ms(30, 9000000)? == 9
  assert gate_execution.limit_ms(1, 30000000000)? == 1000
  match gate_execution.limit_ms(1, 0) {
    Ok(_) => test.fail("an exhausted runtime budget admitted a process")
    Err(error) => assert error.message == "LimitError.Expired"
  }
}

test test_soundness_fuzzing_is_an_explicit_scenario_offered_for_semantic_changes {
  let ctx = fixtures.linux_context(p"/repo")?
  let semantic = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/records.rs"], [], gates.Change)?
  assert "test-soundness" not in [entry.id for entry in semantic.cases]
  assert semantic.available_scenarios == ["test-soundness"]
  let owner = gates.plan_paths(ctx, tests.Verification, ["crates/xsh-fuzz/src/driver.rs"], [], gates.Change)?
  assert [entry.id for entry in owner.cases] == ["test-fuzz-unit", "test-effect-oracle"]
  assert owner.available_scenarios == ["test-soundness"]
  let unrelated = gates.plan_paths(ctx, tests.Verification, ["docs/TESTING.md"], [], gates.Change)?
  assert unrelated.available_scenarios.is_empty()
  let requested = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/records.rs"], ["test-soundness"], gates.Change)?
  let soundness = [entry for entry in requested.cases |> where .id == "test-soundness"]
  assert soundness.len() == 1
  assert soundness[0].tier == .Scenario
  assert requested.available_scenarios.is_empty()
}

test test_bounded_gate_execution_preserves_finished_failed_and_cancelled_statuses { |ctx|
  test.timeout(ctx, 10s)
  let root = test.temp_dir(ctx, name: "gate-child-status")?
  for raw in [0, 7, 130] {
    let argv = ["sh", "-c", f"exit {raw}"]
    let spec = {stage: "child", target: "fixture", executable: "sh", argv: argv, cwd: root, environment: {}}
    match gate_execution.execute(spec, 1000)? {
      gate_execution.Finished(status) => assert status.shell_code()? == raw
      gate_execution.TimedOut(_) | .CouldNotExecute(_) => test.fail("completed child lost its raw status")
    }
    let output = fp"{root}/output-{raw}"
    let captured = {...spec, argv: ["sh", "-c", f"printf captured; exit {raw}"]}
    match gate_execution.execute(captured, 1000, output:)? {
      gate_execution.Finished(status) => assert status.shell_code()? == raw
      gate_execution.TimedOut(_) | .CouldNotExecute(_) => test.fail("captured child lost its raw status")
    }
    assert output.read_text()? == "captured"
  }
}

test test_bounded_gate_timeout_consumes_leader_and_descendant_cleanup { |ctx|
  if process.parent_pid()? <= 1 { test.skip("requires a supervisor to reap orphaned descendants") }
  test.timeout(ctx, 10s)
  let root = test.temp_dir(ctx, name: "gate-timeout-cleanup")?
  let leader_file = fp"{root}/leader"
  let child_file = fp"{root}/child"
  let source = f"echo $$ > '{leader_file}'; sleep 30 & echo $! > '{child_file}'; wait"
  let spec = {stage: "deadline", target: "fixture", executable: "sh", argv: ["sh", "-c", source], cwd: root, environment: {}}
  match gate_execution.execute(spec, 100)? {
    gate_execution.TimedOut(cause) => assert cause is ProcessError.Timeout {..}
    gate_execution.Finished(_) | .CouldNotExecute(_) => test.fail("deadline did not stop owned work")
  }
  for file in [leader_file, child_file] {
    let pid = file.read_text()?.trim() as Int
    let started = time.monotonic()?
    while process.kill(pid, signal: "0") is Ok {
      test.fail(f"owned process {pid} survived its consumed deadline") when time.monotonic()? - started > 2000000000
      time.sleep(10ms)
    }
  }
}

test test_gate_prepares_each_cargo_harness_once_and_runs_filters_without_cargo { |ctx|
  test.timeout(ctx, 120s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-prepared-harness")?
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{root}/{name}".write("") }
  fp"{root}/dev".mkdir()
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl/verification".mkdir()
  for product in ["xsh", "xsht", "xshi"] {
    fp"{root}/target/x86_64-unknown-linux-musl/verification/{product}".write("fixture\n", mode: 0o755)
  }
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/dev/gate_case.xsh".write(fp"{repository}/dev/gate_case.xsh".read_bytes()?)
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  let cargo_calls = fp"{root}/cargo-calls"
  let harness_calls = fp"{root}/harness-calls"
  let harness = fp"{root}/target/prepared-test"
  harness.write(f"""#!{ctx.xsh_bin}
let name = args[0] + "::case"
if "--list" in args {{
  print json.encode({{type: "suite", event: "discovery"}})?
  print json.encode({{type: "test", event: "discovered", name: name, ignore: false}})?
  print json.encode({{type: "suite", event: "completed", tests: 1, benchmarks: 0, total: 1, ignored: 0}})?
}} else {{
  let output = p"{harness_calls}"
  let previous = if output.exists()? {{ output.read_text()? }} else {{ "" }}
  output.write(previous + args[0] + "\\n")?
  print json.encode({{type: "suite", event: "started", test_count: 1}})?
  print json.encode({{type: "test", event: "started", name: name}})?
  print json.encode({{type: "test", event: "ok", name: name}})?
  print json.encode({{type: "suite", event: "ok", passed: 1, failed: 0, ignored: 0}})?
}}
""", mode: 0o755)
  fp"{root}/tools/cargo".write(f"""#!{ctx.xsh_bin}
let output = p"{cargo_calls}"
let previous = if output.exists()? {{ output.read_text()? }} else {{ "" }}
output.write(previous + args.join(" ") + "\\n")?
if args[0] == "test" {{
  if "--no-run" not in args {{ exit 99 }}
  print json.encode({{reason: "compiler-artifact", profile: {{test: true}}, executable: "{harness}"}})?
  print json.encode({{reason: "build-finished", success: true}})?
}}
""", mode: 0o755)
  init_gate_repository(root, repository)
  let inherited = env.get_or("PATH", "")?
  let request_source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  let ctx = fixtures.linux_context(p"{root}")?
  gates.lane(ctx, ["--case", "test-route-witness-unit", "--case", "test-route-witness-inherited-env"])?
}}
main()?
"""
  test.expect(ctx, request_source, status: 0, args: [], env: {{PATH: f"{root}/tools:{inherited}",
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"}})?
  let compile_calls = cargo_calls.read_lines()? |> where .starts_with("test ")
  assert compile_calls.len() == 1
  assert "--no-run" in compile_calls[0]
  assert "--message-format=json-render-diagnostics" in compile_calls[0]
  assert harness_calls.read_lines()? == ["runtime::eval::route_witness::tests", "runtime_env_route_witness_tests"]
  # Simulate per-Cargo-invocation collection: preparing a distinct harness
  # deletes the first one after its selected tests finished.
  let cargo = fp"{root}/tools/cargo"
  let usual_cargo = cargo.read_text()?
  let first_program = harness.read_text()?
  let recorded_calls = harness_calls.read_text()?
  let template = fp"{root}/target/harness-source"
  template.write(first_program, mode: 0o755)
  let other = fp"{root}/target/other-test"
  other.write(first_program.replace("let name = args[0] + \"::case\"", with: "let name = \"ambient_case\""), mode: 0o755)
  cargo.write(usual_cargo.replace(
    f"  print json.encode({{reason: \"compiler-artifact\", profile: {{test: true}}, executable: \"{harness}\"}})?",
    with: f"""  let executable = if "ambient_fs_policy" in args {{
    p"{harness}".remove()
    "{other}"
  }} else {{
    let desired = p"{harness}"
    if ! desired.exists()? {{ desired.write(p"{template}".read_text()?, mode: 0o755) }}
    "{harness}"
  }}
  print json.encode({{reason: "compiler-artifact", profile: {{test: true}}, executable: executable}})?
""",
  ), mode: 0o755)
  let scope = ["--case", "test-route-witness-unit", "--case", "test-ambient-fs-policy"]
  let invocation = f"""
use gates
use fixtures
proc main(checkout: Path, ...argv: List[Str]) [fs, process, env, time, error, io] {{
  let owner = fixtures.linux_context(checkout)?
  let ctx = {{...owner, target_dir: p"{root}/target"}}
  if "--status" in argv {{
    gates.execute(ctx, argv)?
  }} else {{
    gates.lane(ctx, argv)?
  }}
}}
"""
  let environment = {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"}
  test.expect(ctx, invocation, status: 0, args: [root, @scope], env: environment)?
  assert ! harness.exists()?
  let readback = test.expect(ctx, invocation, status: 0, args: [root, @scope, "--status"], env: environment)?
  assert "test-route-witness-unit: current" in readback.stdout, readback.stdout
  assert "test-ambient-fs-policy: current" in readback.stdout, readback.stdout

  let evidence = fp"{root}/target/.gate-evidence"
  let evicted_link = evidence.glob("*/test-route-witness-unit")?[0]
  evicted_link.write("tampered retained executable\n", mode: 0o755)
  let evicted_changed = test.expect(ctx, invocation, status: 0, args: [root, @scope, "--status"], env: environment)?
  assert f"test-route-witness-unit: stale (product changed: {evicted_link})" in evicted_changed.stdout, evicted_changed.stdout
  evicted_link.write(first_program, mode: 0o755)

  # A present replacement is not an eviction, and modifying the shared inode
  # in place cannot leave either the original or its evidence link current.
  harness.write("wrong executable\n", mode: 0o755)
  let replaced = test.expect(ctx, invocation, status: 0, args: [root, @scope, "--status"], env: environment)?
  assert "test-route-witness-unit: stale (product changed" in replaced.stdout, replaced.stdout
  harness.write(first_program, mode: 0o755)
  let other_source = other.read_text()?
  other.write("mutated in place\n", mode: 0o755)
  let changed = test.expect(ctx, invocation, status: 0, args: [root, @scope, "--status"], env: environment)?
  assert f"test-ambient-fs-policy: stale (product changed: {other})" in changed.stdout, changed.stdout
  other.write(other_source, mode: 0o755)

  # A live, correct original does not excuse bad retained evidence.
  let other_link = evidence.glob("*/test-ambient-fs-policy")?[0]
  other_link.unlink()
  other_link.write("wrong retained executable\n", mode: 0o755)
  let retained_changed = test.expect(ctx, invocation, status: 0, args: [root, @scope, "--status"], env: environment)?
  assert f"test-ambient-fs-policy: stale (product changed: {other_link})" in retained_changed.stdout, retained_changed.stdout

  # The last filter needs the first harness again; the fake Cargo must be
  # invoked a third time to recreate it, never execute the saved link.
  cargo_calls.write("")
  test.expect(ctx, invocation, status: 0, args: [root, @scope, "--case", "test-route-witness-inherited-env"], env: environment)?
  assert (cargo_calls.read_lines()? |> where .starts_with("test ")).len() == 3
  assert harness.exists()?
  let shared = fp"{root}/target"
  let links = fp"{shared}/.gate-evidence".glob("*/test-route-witness-unit")?
  assert links.len() == 1
  let retained = links[0]
  assert retained.exists()?
  assert hash.sha256(harness)? == hash.sha256(retained)?

  # Kache's collection obeys its switch: the first step of a run collects, and
  # no later step removes a harness the run prepared.
  cargo_calls.write("")
  cargo.write(cargo.read_text()?.replace(f"    p\"{harness}\".remove()",
    with: f"    p\"{harness}\".remove() when env.get_or(\"KACHE_CARGO_GC\", \"1\")? != \"0\""), mode: 0o755)
  test.expect(ctx, invocation, status: 0, args: [root, @scope, "--case", "test-route-witness-inherited-env"], env: environment)?
  assert (cargo_calls.read_lines()? |> where .starts_with("test ")).len() == 2
  test.expect(ctx, invocation, status: 0, args: [root, "--case", "test-ambient-fs-policy"], env: environment)?
  assert ! harness.exists()?
  harness.write(first_program, mode: 0o755)

  cargo.write(usual_cargo, mode: 0o755)
  let second = test.temp_dir(ctx, name: "gate-second-checkout")?
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{second}/{name}".write("") }
  fp"{second}/dev".mkdir()
  for name in ["gate_case.xsh", "gate_product.xsh"] {
    fp"{second}/dev/{name}".write(fp"{repository}/dev/{name}".read_bytes()?)
  }
  init_gate_repository(second, repository)
  let first_scope = ["--case", "test-route-witness-unit"]
  test.expect(ctx, invocation, status: 0, args: [second, @first_scope], env: environment)?
  let siblings = fp"{shared}/.gate-evidence".glob("*/test-route-witness-unit")?
  assert siblings.len() == 2 and retained in siblings
  let second_link = [link for link in siblings if link != retained][0]
  let first_status = test.expect(ctx, invocation, status: 0, args: [root, @first_scope, "--status"], env: environment)?
  assert "test-route-witness-unit: current" in first_status.stdout, first_status.stdout

  let obsolete = fp"{retained.parent()}/obsolete-case"
  let second_obsolete = fp"{second_link.parent()}/obsolete-case"
  retained.hardlink(at: obsolete)
  second_link.hardlink(at: second_obsolete)
  # A gate-owned evidence link is not an eligible prepared executable, even
  # when a Cargo fixture reports a path in the shared target directory.
  cargo.write(usual_cargo.replace(harness.display(), with: second_link.display()), mode: 0o755)
  test.expect(ctx, invocation, status: 2, args: [root, @first_scope], stdout: ["reserved gate evidence directory"], env: environment)?
  assert ! obsolete.exists()? and second_obsolete.exists()?
  assert second_link.exists()?
  let second_status = test.expect(ctx, invocation, status: 0, args: [second, @first_scope, "--status"], env: environment)?
  assert "test-route-witness-unit: current" in second_status.stdout, second_status.stdout
  cargo.write(usual_cargo, mode: 0o755)
  test.expect(ctx, invocation, status: 0, args: [root, @first_scope], env: environment)?
  assert retained.exists()?
  harness_calls.write(recorded_calls)
  harness.write(f"""#!{ctx.xsh_bin}
p"{harness}".write("changed")?
""", mode: 0o755)
  test.expect(ctx, request_source, status: 2, stdout: ["product changed", "prepared-test"], args: [], env: {{
    PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
  assert ! retained.exists()?, "a failed rerun cleans the prior harness receipt and link"
  fp"{root}/tools/cargo".write(f"""#!{ctx.xsh_bin}
if args[0] == "test" {{
  for index in range(17) {{
    print json.encode({{reason: "compiler-message", message: {{rendered: f"error: distinct compiler diagnostic {{index}}"}}}})?
  }}
  exit 7
}}
""", mode: 0o755)
  let results = fp"{root}/dev/performance/cli/results.xsh"
  results.write(f"""time.sleep(1250ms)?
let xsh = applet.current_exe()?.display()
let child = process.run(process.command_argv(xsh, [xsh, p"{repository}/dev/performance/cli/results.xsh", "--", @args]))?
exit child.shell_code()?
""")
  let failed = test.expect(ctx, request_source, status: 1, args: [], env: {{
    PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
  assert "error: distinct compiler diagnostic 0" in failed.stdout, failed.stdout
  assert "Cargo diagnostics limited to 16 messages" in failed.stdout, failed.stdout
  assert "error: distinct compiler diagnostic 16" not in failed.stdout, failed.stdout
  assert "raw_status=3" in failed.stdout, failed.stdout
  fp"{root}/dev/performance/cli/results.xsh".write("time.sleep(30s)?\n")
  let slow = test.expect(ctx, request_source, status: 1, args: [], env: {{
    PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
  assert "Cargo diagnostics could not be read" in slow.stdout, slow.stdout
  assert "reader timed out" in slow.stdout, slow.stdout
  assert "raw_status=3" in slow.stdout, slow.stdout
  let ready = fp"{root}/ready"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  fp"{root}/dev/performance/cli/results.xsh".write(f"p{json.encode(ready.display())?}.write(\"ready\")?\ntime.sleep(30s)?\n")
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, fp"{repository}/dev/main.xsh", "--", "internal", "gate-lane", "--case", "test-route-witness-unit"],
    cwd: root, env: {{PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification", TARGET: "x86_64-unknown-linux-musl", CARGO_TARGET_DIR: fp"{root}/target".display()}}, stdout:, stderr:, timeout: 60s)
  let handle = spawn command?
  defer handle.cancel(signal: "KILL", kill_after: 0ms)
  while ! ready.exists() {{
    if let _ = process.wait_timeout([handle], 10ms)? {{ test.fail(stdout.read_text()? + stderr.read_text()?) }}
  }}
  process.kill(handle.pid, signal: "TERM")
  if let finished = process.wait_timeout([handle], 3s)? {{
    assert finished.status.shell_code()? == 130, stdout.read_text()? + stderr.read_text()?
    assert "cargo preparation failed: test-route-witness-unit raw_status=3" in stdout.read_text()?, stdout.read_text()?
  }} else {{ test.fail("cancelled diagnostic reader did not finish") }}
  fp"{root}/dev/performance/cli/results.xsh".write(fp"{repository}/dev/performance/cli/results.xsh".read_bytes()?)
  fp"{root}/dev/gate_case.xsh".write("exit 130\n")
  test.expect(ctx, request_source, status: 130, stdout: ["raw_status=130"], args: [], env: {{
    PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 7\n", mode: 0o755)
  test.expect(ctx, request_source, status: 1, stdout: ["execution_error=exit 7"], args: [], env: {{
    PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
  assert harness_calls.read_lines()?.len() == 2
}

test test_cargo_harness_reports_required_results { |ctx|
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-cargo-results")?
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{root}/{name}".write("") }
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_case.xsh".write(fp"{repository}/dev/gate_case.xsh".read_bytes()?)
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  let products = fp"{root}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  for product in ["xsh", "xsht", "xshi"] { fp"{products}/{product}".write("fixture\n", mode: 0o755) }
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  let mode_file = fp"{root}/tools/mode"
  let harness = fp"{root}/target/prepared-test"
  harness.write(f"""#!{ctx.xsh_bin}
let inherited = "runtime_env_route_witness_tests" in args
let requested = p"{mode_file}".read_text()?.trim()
let mode = if requested not in ["skip-then-pass", "skip-then-fail"] {{ requested }} else if ! inherited {{ "skip" }} else if requested == "skip-then-pass" {{ "pass" }} else {{ "fail" }}
let name = if inherited {{ "runtime_env_route_witness_tests::selected" }} else if mode == "outside" {{ "unrelated" }} else if mode == "excluded" {{ "runtime::coverage::selected" }} else {{ "runtime::eval::route_witness::tests::selected" }}
if "--list" in args {{
  print json.encode({{type: "suite", event: "discovery"}})?
  print json.encode({{type: "test", event: "discovered", name: name, ignore: false}})?
  print json.encode({{type: "suite", event: "completed", tests: 1, benchmarks: 0, total: 1, ignored: 0}})?
}} else if mode == "missing" {{
  exit 0
}} else {{
  print json.encode({{type: "suite", event: "started", test_count: 1}})?
  print json.encode({{type: "test", event: "started", name: name}})?
  let outcome = if mode == "skip" {{ "ignored" }} else if mode == "fail" {{ "failed" }} else {{ "ok" }}
  print json.encode({{type: "test", event: outcome, name: name}})?
  print json.encode({{type: "suite", event: if mode == "fail" {{ "failed" }} else {{ "ok" }},
    passed: if mode in ["pass", "outside", "excluded"] {{ 1 }} else {{ 0 }}, failed: if mode == "fail" {{ 1 }} else {{ 0 }},
    ignored: if mode == "skip" {{ 1 }} else {{ 0 }}}})?
  exit 101 when mode == "fail"
}}
""", mode: 0o755)
  fp"{root}/tools/cargo".write(f"""#!{ctx.xsh_bin}
if args[0] == "test" {{
  print json.encode({{reason: "compiler-artifact", profile: {{test: true}}, executable: "{harness}"}})?
  print json.encode({{reason: "build-finished", success: true}})?
}}
""", mode: 0o755)
  init_gate_repository(root, repository)
  let inherited = env.get_or("PATH", "")?
  let request = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", "test-route-witness-unit"])?
}}
main()?
"""
  for case in [{mode: "pass", status: 0}, {mode: "skip", status: 2}, {mode: "missing", status: 2}, {mode: "fail", status: 1}, {mode: "outside", status: 2}] {
    mode_file.write(case.mode)
    test.expect(ctx, request, status: case.status, args: [], env: {{
      PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
    }})?
  }
  let both = request.replace("\"test-route-witness-unit\"", with: "\"test-route-witness-unit\", \"--case\", \"test-route-witness-inherited-env\"")
  for case in [{mode: "skip-then-pass", status: 2}, {mode: "skip-then-fail", status: 1}] {
    mode_file.write(case.mode)
    let result = test.expect(ctx, both, status: case.status, args: [], env: {
      PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
    })?
    assert "incomplete: test-route-witness-unit raw_status=2" in result.stdout, result.stdout
    let evidence = fp"{root}/.work/gate/cases"
    assert ! fp"{evidence}/test-route-witness-unit.json".exists()?
    assert fp"{evidence}/test-route-witness-inherited-env.json".exists()? == (case.mode == "skip-then-pass")
  }
  mode_file.write("excluded")
  test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", "test-runtime"])?
}}
main()?
""", status: 2, args: [], env: {{
    PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
}

test test_gate_cancel_consumes_owned_descendants_before_exit_130 { |ctx|
  env ({HOST_UID: env.get_or("HOST_UID", "10001")?, HOST_GID: env.get_or("HOST_GID", "10002")?}) {
  test.timeout(ctx, 90s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-cancel-cleanup")?
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  let child_file = fp"{root}/child"
  let ready = fp"{root}/ready"
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{root}/{name}".write("") }
  let script = fp"{repository}/dev/main.xsh"
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  let products = fp"{root}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  fp"{products}/xsh".write("fixture\n", mode: 0o755)
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{products}/xsht".write(f"#!/bin/sh\nsleep 30 & child=$!; trap 'wait $child; exit 143' TERM INT; echo $child > '{child_file}'; touch '{ready}'; wait $child\n", mode: 0o755)
  init_gate_repository(root, repository)
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script, "--", "internal", "gate-lane", "--case", "showcase/tokei/correctness"],
    cwd: root, env: {XSH_MODULE_PATH: f"{repository}/dev:{repository}/dev/tests",
      PATH: f"{root}/tools:{env.get_or("PATH", "")?}", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification", TARGET: "x86_64-unknown-linux-musl", CARGO_TARGET_DIR: fp"{root}/target"}, stdout:, stderr:, timeout: 60s)
  let handle = spawn command?
  defer handle.cancel(signal: "KILL", kill_after: 0ms)
  while ! ready.exists() {
    if let _ = process.wait_timeout([handle], 10ms)? {
      test.fail(stdout.read_text()? + stderr.read_text()?)
    }
  }
  process.kill(handle.pid, signal: "TERM")
  let finished = process.wait_timeout([handle], 2s)?
  if let observed = finished {
    assert observed.status.shell_code()? == 130, stdout.read_text()? + stderr.read_text()?
  } else {
    handle.cancel(signal: "KILL", kill_after: 0ms)
    test.fail("cancelled gate driver did not finish: " + stdout.read_text()? + stderr.read_text()?)
  }
  let pid = child_file.read_text()?.trim() as Int
  match process.kill(pid, signal: "0") {
    Err(_) => {}
    Ok(_) => test.fail(f"cancelled gate left descendant {pid} alive")
  }
  }
}

test test_gate_cancel_consumes_product_inspection_before_exit_130 { |ctx|
  test.timeout(ctx, 90s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-product-cancel")?
  let child_file = fp"{root}/child"
  let ready = fp"{root}/ready"
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{root}/{name}".write("") }
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_product.xsh".write(
    f"p\"{child_file}\".write(f\"{{process.current_pid()?}}\")?\np\"{ready}\".write(\"ready\")?\ntime.sleep(30s)?\n")
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  let products = fp"{root}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  for product in ["xsh", "xsht"] { fp"{products}/{product}".write("fixture\n", mode: 0o755) }
  init_gate_repository(root, repository)
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let script = fp"{repository}/dev/main.xsh"
  let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, script, "--", "internal", "gate-lane", "--case", "showcase/tokei/correctness"],
    cwd: root, env: {XSH_MODULE_PATH: f"{repository}/dev:{repository}/dev/tests",
      PATH: f"{root}/tools:{env.get_or("PATH", "")?}", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification", TARGET: "x86_64-unknown-linux-musl", CARGO_TARGET_DIR: fp"{root}/target"}, stdout:, stderr:, timeout: 60s)
  let handle = spawn command?
  defer handle.cancel(signal: "KILL", kill_after: 0ms)
  while ! ready.exists() {
    if let _ = process.wait_timeout([handle], 10ms)? {
      test.fail(stdout.read_text()? + stderr.read_text()?)
    }
  }
  process.kill(handle.pid, signal: "TERM")
  let finished = process.wait_timeout([handle], 2s)?
  if let observed = finished {
    assert observed.status.shell_code()? == 130, stdout.read_text()? + stderr.read_text()?
  } else {
    handle.cancel(signal: "KILL", kill_after: 0ms)
    test.fail("cancelled product inspection did not finish")
  }
  let pid = child_file.read_text()?.trim() as Int
  match process.kill(pid, signal: "0") {
    Err(_) => {}
    Ok(_) => test.fail(f"cancelled product inspection left helper {pid} alive")
  }
}

test test_product_inspection_respects_the_selected_case_deadline { |ctx|
  test.timeout(ctx, 55s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-product-deadline")?
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{root}/{name}".write("") }
  fp"{root}/dev".mkdir()
  fp"{root}/dev/gate_product.xsh".write("time.sleep(5s)?\n")
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/tools/cargo".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  let products = fp"{root}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  for product in ["xsh", "xsht"] { fp"{products}/{product}".write("fixture\n", mode: 0o755) }
  init_gate_repository(root, repository)
  let source = f"""
use gates
use fixtures
use test_workflows as tests
proc main() [fs, process, env, time, error, io] {{
  let context = fixtures.linux_context(p"{root}")?
  let plan = gates.plan_paths(context, tests.Verification, [], ["showcase/tokei/correctness"], gates.Change)?
  let selected = [{{...plan.cases[0], limit: gates.RuntimeSeconds(2)}}]
  match gates.execute_plan(context, tests.Verification, {{...plan, cases: selected}}, [], null) {{
    Err(gates.ExecutionError.TimedOut {{case_id: id, ..}}) => assert id == "products"
    Err(failure) => test.fail(f"unexpected error: {{failure.message}}")
    Ok(_) => test.fail("product inspection exceeded its deadline")
  }}
}}
main()?
"""
  let inherited = env.get_or("PATH", "")?
  test.expect(ctx, source, status: 0, args: [],
    env: {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"})?
}

test test_container_status_returns_gate_errors {
  for raw in [1, 2, 130] {
    let status = run.status sh -c "exit $1" -- $raw
    match gates.container_status(status) {
      Err(gates.ExecutionError.Failed {case_id: id, raw_status: observed}) => assert id == "container" and raw == 1 and observed == raw
      Err(gates.ExecutionError.Incomplete {case_id: id, raw_status: observed}) => assert id == "container" and raw == 2 and observed == raw
      Err(gates.ExecutionError.Cancelled {case_id: id, raw_status: observed}) => assert id == "container" and raw == 130 and observed == raw
      Err(failure) => test.fail(f"unexpected error: {failure.message}")
      Ok(_) => test.fail(f"container exit {raw} was accepted")
    }
  }
}

test test_gate_container_preserves_selected_failure_incomplete_and_cancel_statuses { |ctx|
  if ! p"/usr/local/bin/mold".exists() { test.skip("requires the host mold linker") }
  test.timeout(ctx, 120s)
  let repository = fs.cwd()?
  let tools = test.temp_dir(ctx, name: "gate-container-status")?
  let root = fp"{tools}/checkout"
  root.mkdir()
  init_gate_repository(root, repository)
  fp"{root}/dev/musl-linker.sh".write(fp"{repository}/dev/musl-linker.sh".read_bytes()?)
  let cargo_home = fp"{tools}/cargo"
  cargo_home.mkdir()
  fp"{cargo_home}/bin".mkdir()
  fp"{cargo_home}/bin/kache".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  let requested_status = fp"{tools}/requested-status"
  let invocation = fp"{tools}/invocation"
  fp"{tools}/docker".write(f"""#!{ctx.xsh_bin}
if "cargo" in args and "build" in args {{ exit 0 }}
if args[0] == "image" {{
  let inspect_status = env.get_or("INSPECT_STATUS", "0")? as Int
  let identity_status = env.get_or("IDENTITY_STATUS", "0")? as Int
  exit inspect_status when inspect_status != 0
  if "--format" in args {{
    exit identity_status when identity_status != 0
    let image_id = if env.get_or("BAD_IMAGE_ID", "")? == "1" {{ "invalid" }} else {{ "sha256:0000000000000000000000000000000000000000000000000000000000000000" }}
    print $image_id
  }}
  exit 0
}}
p"{invocation}".write(args.join("\\n"))?
let requested = p"{requested_status}".read_text()?.trim() as Int
exit requested
""", mode: 0o755)
  let inherited = env.get_or("PATH", "")?
  for status in [1, 2, 130] {
    requested_status.write(f"{status}")
    test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.execute(fixtures.linux_context(p"{root}")?, ["--case", "showcase/tokei/correctness"])?
}}
main()?
""", status:, stdout: [f"raw_status={status}"], args: [], env: {{
      PATH: f"{tools}:{inherited}", CARGO_HOME: cargo_home,
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      DIST_PROFILE: "verification",
      XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "xsh-test:status-fixture",
    }})?
    assert "--source-digest" in invocation.read_lines()?
  }
  invocation.unlink()
  let inspect = f"""
use docker
use fixtures
use gates
proc main() [fs, process, env, time, error, io] {{
  match gates.execute_request(fixtures.linux_context(p"{root}")?, ["--case", "showcase/tokei/correctness"]) {{
    Err(docker.ImageError.Unavailable {{raw_status: raw}}) => print f"unavailable {{raw}}"
    Err(docker.ImageError.Cancelled {{raw_status: raw}}) => print f"cancelled {{raw}}"
    Err(docker.ImageError.InvalidIdentity {{detail: detail}}) => print f"invalid identity: {{detail}}"
    Err(failure) => return Err(failure)
    Ok(_) => print "accepted"
  }}
}}
main()?
"""
  let image_env = {PATH: f"{tools}:{inherited}", CARGO_HOME: cargo_home.display(),
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", DIST_PROFILE: "verification", XSH_TEST_IMAGE_BUILD: "0"}
  for scenario in [{inspect: "1", identity: "0", expected: "unavailable 1"}, {inspect: "0", identity: "1", expected: "unavailable 1"}, {inspect: "130", identity: "0", expected: "cancelled 130"}, {inspect: "0", identity: "130", expected: "cancelled 130"}] {
    test.expect(ctx, inspect, status: 0, stdout: [scenario.expected], args: [], env: {
      ...image_env, INSPECT_STATUS: scenario.inspect, IDENTITY_STATUS: scenario.identity, XSH_TEST_IMAGE: "xsh-test:status-fixture",
    })?
    assert ! invocation.exists()?
  }
  for scenario in [
    {image: "xsh-test:status-fixture", bad: "1", detail: "Docker returned an invalid image ID"},
    {image: "sha256:1111111111111111111111111111111111111111111111111111111111111111", bad: "", detail: "Docker resolved a different image ID"},
  ] {
    test.expect(ctx, inspect, status: 0, stdout: [f"invalid identity: {scenario.detail}"], args: [], env: {
      ...image_env, BAD_IMAGE_ID: scenario.bad, XSH_TEST_IMAGE: scenario.image,
    })?
    assert ! invocation.exists()?
  }
  assert ! invocation.exists()?
}

test test_native_file_case_ids_replay_the_same_owned_case_and_products {
  let repository = fs.cwd()?
  let ctx = fixtures.linux_context(repository)?
  let path_plan = gates.plan_paths(ctx, tests.Verification, ["tests/xsh/stdlib/env.xsh"], [], gates.Change)?
  assert path_plan.cases.len() == 1
  let id = path_plan.cases[0].id
  let replay = gates.plan_paths(ctx, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in replay.cases] == [id]
  assert replay.cases[0].execution == path_plan.cases[0].execution
  assert replay.cases[0].tier == path_plan.cases[0].tier
  assert replay.products == path_plan.products
  for ids in [
    ["native-tests/xsh/not-a-real-test.xsh"], ["native-src/runner.xsh"], ["native-unknown/test.xsh"],
    ["native-/etc/passwd.xsh"], ["native-tests/xsh/../../outside.xsh"], [id, id],
  ] {
    match gates.plan_paths(ctx, tests.Verification, [], ids, gates.Change) {
      Ok(_) => test.fail("invalid native file selection was accepted")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  match gates.parse_request(["--case", id, "--case", id]) {
    Ok(_) => test.fail("duplicate explicit case IDs were accepted")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
}

test test_native_file_case_discovery_rejects_symlink_escapes { |ctx|
  let root = test.temp_dir(ctx, name: "native-case-owned-root")?
  let outside = test.temp_dir(ctx, name: "native-case-outside-root")?
  fp"{root}/tests".mkdir()
  fp"{root}/tests/xsh".mkdir()
  let target = fp"{outside}/external.xsh"
  target.write("test test_external {}")
  fp"{root}/tests/xsh/escape.xsh".symlink(to: target)
  match gates.plan_paths(fixtures.linux_context(root)?, tests.Verification, [], ["native-tests/xsh/escape.xsh"], gates.Change) {
    Ok(_) => test.fail("native case discovery escaped its owned root")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
}

test test_full_catalogue_validates_alias_dependency_and_product_closure {
  let ctx = fixtures.linux_context(p"/repo")?
  let command = {stage: "substitute", target: ctx.target.triple, executable: "never-start",
    argv: ["never-start"], cwd: ctx.root, environment: {}}
  let base = gates.CatalogCase(id: "prepare", tier: gates.Change, limit: gates.ManualOwner,
    products: [], prerequisite_ids: [], reasons: ["fixture"],
    execution: .ManualPreparation({products: [tests.Xsht], command: command}))
  let check = {...base, id: "check", products: [tests.Xsht], prerequisite_ids: ["prepare"], execution: gates.ManualCommand(command)}
  let alias = {...base, id: "alias", prerequisite_ids: ["check"], execution: gates.Alias}
  let full = {...base, id: "full", prerequisite_ids: ["alias"], execution: gates.ManualFull}
  let valid = gates.resolve_full([base, check, alias, full])?
  assert [entry.id for entry in valid.cases] == ["prepare", "check", "alias", "full"]
  assert valid.products == [tests.Xsht]
  let missing = {...check, prerequisite_ids: ["missing"]}
  let cycle = {...check, prerequisite_ids: ["alias"]}
  let unprepared = {...check, products: [tests.Xshi]}
  for catalogue in [
    [base, missing, alias, full], [base, cycle, alias, full],
    [base, unprepared, alias, full], [base, check, check, alias, full],
    [base, check, alias], [base, check, alias, full, full],
  ] {
    match gates.resolve_full(catalogue) {
      Ok(_) => test.fail("invalid manual closure was accepted")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  match gates.resolve_selection([base, check, alias, full], ["alias"], ["alias"], gates.Change) {
    Ok(_) => test.fail("a manual child acquired focused authority through its alias")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
}

test test_full_catalogue_preserves_the_existing_batch_owner_sequence {
  let ctx = fixtures.linux_context(p"/repo")?
  let rust = tests.rust_plan(ctx, tests.Verification, privileged: true)?
  let plan = gates.full_plan(ctx, tests.Verification)?
  let commands = collect {
    for entry in plan.cases {
      match entry.execution {
        gates.ManualPreparation(preparation) => yield preparation.command
        gates.ManualCommand(spec) => yield spec
        gates.RunCommand(_) | .DocumentationCheck | .Alias | .ManualFull | .ManualNative | .ManualDocumentation => {}
      }
    }
  }
  assert commands == [@rust, @gates.batch_checks(ctx, tests.Verification)]
  assert [entry.id for entry in plan.cases |> where .execution == gates.ManualNative] == ["full/native"]
  assert [entry.id for entry in plan.cases |> where .execution == gates.ManualDocumentation] == ["full/docs"]
  assert plan.products == tests.all_products()
}

test test_manual_dispatch_validates_every_closure_before_any_substitute_process { |ctx|
  test.timeout(ctx, 90s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "full-dispatch-contract")?
  let marker = fp"{root}/started"
  let runner = fp"{root}/substitute.sh"
  runner.write("printf '%s\\n' \"$1\" >> \"$2\"\n")
  let source = f"""
use gates
use fixtures
use test_workflows as tests
proc main(...arguments: List[Str]) [fs, process, env, time, error, io] {{
  let ctx = fixtures.linux_context(p"{root}")?
  let prepare_command = {{stage: "fixture-prepare", target: ctx.target.triple, executable: "sh",
    argv: ["sh", "{runner}", "prepare", "{marker}"], cwd: ctx.root, environment: {{}}}}
  let check_command = {{...prepare_command, stage: "fixture-check", argv: ["sh", "{runner}", "check", "{marker}"]}}
  let preparation = gates.CatalogCase(id: "prepare", tier: gates.Change, limit: gates.ManualOwner,
    products: [], prerequisite_ids: [], reasons: ["fixture"],
    execution: gates.ManualPreparation({{products: [tests.Xsht], command: prepare_command}}))
  let check = {{...preparation, id: "check", products: [tests.Xsht], prerequisite_ids: ["prepare"], execution: gates.ManualCommand(check_command)}}
  let alias = {{...preparation, id: "alias", prerequisite_ids: ["check"], execution: gates.Alias}}
  let full = {{...preparation, id: "full", prerequisite_ids: ["alias"], execution: gates.ManualFull}}
  let variant = arguments[0]
  let entries = match variant {{
    "missing" => [preparation, {{...check, prerequisite_ids: ["missing"]}}, alias, full]
    "cycle" => [preparation, {{...check, prerequisite_ids: ["alias"]}}, alias, full]
    "duplicate" => [preparation, check, check, alias, full]
    "missing-root" => [preparation, check, alias]
    "wrong-root" => [preparation, check, alias, {{...full, execution: gates.RunCommand(check_command)}}]
    "empty-root" => [preparation, check, alias, {{...full, prerequisite_ids: []}}]
    "unprovided" => [{{...preparation, execution: gates.ManualPreparation({{products: [], command: prepare_command}})}}, check, alias, full]
    "manual-runtime-limit" => [{{...preparation, limit: gates.RuntimeSeconds(1)}}, check, alias, full]
    "automatic-manual-owner" => [preparation, {{...check, execution: gates.RunCommand(check_command)}}, alias, full]
    "zero-runtime" => [preparation, {{...check, limit: gates.RuntimeSeconds(0), execution: gates.RunCommand(check_command)}}, alias, full]
    "product-order" => [preparation, {{...check, prerequisite_ids: []}}, alias, {{...full, prerequisite_ids: ["check", "prepare"]}}]
    else => [preparation, check, alias, full]
  }}
  let request = if variant == "focused" {{ gates.parse_request(["--case", "alias"])? }} else {{ gates.parse_request(["--full"])? }}
  gates.dispatch_catalogue(ctx, tests.Verification, request, entries)?
}}
"""
  for variant in ["missing", "cycle", "duplicate", "missing-root", "wrong-root", "empty-root", "unprovided", "product-order", "manual-runtime-limit", "automatic-manual-owner", "zero-runtime", "focused"] {
    test.expect(ctx, source, status: 2, args: [variant],
      env: {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev"})?
    assert ! marker.exists()?
  }
  test.expect(ctx, source, status: 0, args: ["valid"],
    env: {XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev"})?
  assert marker.read_lines()? == ["prepare", "check"]
}

test test_internal_full_rejects_automatic_operation_identity_before_effects {
  let ctx = fixtures.linux_context(p"/path-that-must-not-be-created")?
  for operation in ["", "gate-lane", "test-linux", "plan.json"] {
    match container_internal.gate_full(ctx, operation) {
      Ok(_) => test.fail("an automatic or serialized operation acquired Full authority")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
}

test test_laputa_root_is_explicit_and_scoped {
  for arguments in [
    ["--case", "laputa/pm.make/plan"],
    ["--laputa-root", "/laputa"],
    ["--case", "laputa/pm.make/plan", "--laputa-root", "relative"],
    ["--case", "laputa/pm.make/plan", "--laputa-root", "/laputa/../other"],
    ["--case", "laputa/pm.make/plan", "--laputa-root", "/laputa", "--laputa-root", "/other"],
  ] {
    match gates.parse_request(arguments) {
      Ok(_) => test.fail("invalid Laputa request accepted")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  let _ = gates.parse_request(["--plan", "--case", "laputa/pm.make/plan", "--laputa-root", "/laputa"])?
  let context = fixtures.linux_context(p"/repo")?
  let selected = gates.plan_paths(context, tests.Verification, [], ["laputa/pm.make/plan"], gates.Change)?
  assert [entry.id for entry in selected.cases] == ["laputa/pm.make/plan"]
  assert selected.cases[0].tier == .Scenario
}

test test_laputa_kbuild_discovery_is_an_explicit_scenario {
  let id = "laputa/kbuild/discovery"
  for arguments in [
    ["--case", id],
    ["--laputa-root", "/laputa"],
    ["--case", id, "--case", "laputa/pm.make/plan", "--laputa-root", "/laputa"],
    ["--case", id, "--case", "performance/json-n/correctness", "--laputa-root", "/laputa"],
  ] {
    match gates.parse_request(arguments) {
      Ok(_) => test.fail("invalid Laputa Kbuild request accepted")
      Err(error) => assert error.message == "PlanError.Invalid"
    }
  }
  let _ = gates.parse_request(["--plan", "--case", id, "--laputa-root", "/laputa"])?
  let selected = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].products == [tests.Xsh, tests.Xsht]
}

test test_laputa_root_composition_is_an_explicit_scenario {
  let id = "laputa/pm.root/compose"
  match gates.parse_request(["--case", id]) {
    Ok(_) => test.fail("Laputa composition was accepted without a root")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
  let _ = gates.parse_request(["--plan", "--case", id, "--laputa-root", "/laputa"])?
  let selected = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].products == [tests.Xsh, tests.Xsht]
}

test test_laputa_package_inventory_is_an_explicit_scenario {
  let id = "laputa/pm.plan/inventory"
  match gates.parse_request(["--case", id]) {
    Ok(_) => test.fail("Laputa package inventory was accepted without a root")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
  let _ = gates.parse_request(["--plan", "--case", id, "--laputa-root", "/laputa"])?
  let selected = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].products == [tests.Xsh, tests.Xsht]
}

test test_laputa_kbuild_graph_cache_is_an_explicit_scenario {
  let id = "laputa/kbuild/graph-cache"
  match gates.parse_request(["--case", id]) {
    Ok(_) => test.fail("Laputa Kbuild graph cache was accepted without a root")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
  let _ = gates.parse_request(["--plan", "--case", id, "--laputa-root", "/laputa"])?
  let selected = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].products == [tests.Xsh, tests.Xsht]
}

test test_laputa_world_host_plan_is_an_explicit_scenario {
  let id = "laputa/world/host-plan"
  match gates.parse_request(["--case", id]) {
    Ok(_) => test.fail("Laputa world host plan was accepted without a root")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
  let _ = gates.parse_request(["--plan", "--case", id, "--laputa-root", "/laputa"])?
  let selected = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].products == [tests.Xsh, tests.Xsht]
}

test test_laputa_kbuild_make_semantics_is_an_explicit_scenario {
  let id = "laputa/kbuild/make-semantics"
  match gates.parse_request(["--case", id]) {
    Ok(_) => test.fail("Laputa Kbuild Make semantics was accepted without a root")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
  let _ = gates.parse_request(["--plan", "--case", id, "--laputa-root", "/laputa"])?
  let selected = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].products == [tests.Xsh, tests.Xsht]
}

test test_laputa_preparation_selects_and_validates_its_requested_case { |ctx|
  let repository = fs.cwd()?
  for pair in [
    {id: "laputa/pm.make/plan", other: "laputa/kbuild/discovery"},
    {id: "laputa/kbuild/discovery", other: "laputa/pm.make/plan"},
    {id: "laputa/kbuild/graph-cache", other: "laputa/pm.make/plan"},
    {id: "laputa/kbuild/make-semantics", other: "laputa/pm.make/plan"},
    {id: "laputa/pm.execute/reuse-count", other: "laputa/pm.make/plan"},
    {id: "laputa/pm.root/compose", other: "laputa/pm.make/plan"},
    {id: "laputa/pm.plan/inventory", other: "laputa/pm.make/plan"},
    {id: "laputa/world/host-plan", other: "laputa/pm.make/plan"},
  ] {
    let source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{repository}")?, ["--laputa-preparation", "{pair.id}", "--plan", "--tier", "change"])?
}}
main()?
"""
    let result = test.expect(ctx, source, status: 0, args: [], env: {{
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
    }})?
    assert pair.id in result.stdout, result.stdout
    assert pair.other not in result.stdout, result.stdout
  }
  let invalid = test.expect(ctx, f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{repository}")?, ["--laputa-preparation", "laputa/full", "--plan", "--tier", "change"])?
}}
main()?
""", status: 2, stdout: ["known case ID"], args: [], env: {{
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
  }})?
  assert "laputa/pm.make/plan" not in invalid.stdout
}

test test_laputa_pm_reuse_is_an_explicit_separate_scenario {
  let id = "laputa/pm.execute/reuse-count"
  let _ = gates.parse_request(["--plan", "--case", id, "--laputa-root", "/laputa"])?
  let selected = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].products == [tests.Xsh, tests.Xsht, tests.Xshi]
  let pm = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], ["laputa/pm.make/plan"], gates.Change)?
  let kbuild = gates.plan_paths(fixtures.linux_context(p"/repo")?, tests.Verification, [], ["laputa/kbuild/discovery"], gates.Change)?
  assert pm.cases[0].products == [tests.Xsh, tests.Xsht]
  assert kbuild.cases[0].products == [tests.Xsh, tests.Xsht]
  match gates.parse_request(["--case", id]) {
    Ok(_) => test.fail("Laputa reuse request without root was accepted")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
}

test test_laputa_and_json_n_must_be_selected_separately {
  match gates.parse_request([
    "--case", "laputa/pm.make/plan",
    "--case", "performance/json-n/correctness",
    "--laputa-root", "/laputa",
  ]) {
    Ok(_) => test.fail("Laputa and json-n mixed selection was accepted")
    Err(error) => assert error.message == "PlanError.Invalid"
  }
}

test test_core_workload_scenarios_require_explicit_selection { |ctx|
  # Twenty-odd catalog plans take about 5 s alone; the default 120 s ran out
  # when the whole native suite shared a 10-core Mac.
  test.timeout(ctx, 600s)
  let context = fixtures.linux_context(p"/repo")?
  for id in ["performance/core-json-small/correctness", "performance/core-json-medium/correctness", "performance/core-json-large/correctness"] {
    let selected = gates.plan_paths(context, tests.Verification, [], [id], gates.Change)?
    assert [entry.id for entry in selected.cases] == [id]
    assert selected.products == [tests.Xsh]
  }
  let json_trace = gates.plan_paths(context, tests.Verification, [], ["performance/core-json-small/trace"], gates.Change)?
  assert [entry.id for entry in json_trace.cases] == ["performance/core-json-small/trace"]
  assert json_trace.products == [tests.Xsh, tests.Xsht]
  for id in ["performance/core-wc-small/correctness", "performance/core-wc-medium/correctness", "performance/core-wc-large/correctness", "performance/core-sort-small/correctness", "performance/core-sort-medium/correctness", "performance/core-sort-large/correctness", "performance/core-traversal-small/correctness", "performance/core-traversal-medium/correctness", "performance/core-traversal-large/correctness", "performance/core-awk-small/correctness", "performance/core-awk-medium/correctness", "performance/core-awk-large/correctness"] {
    let selected = gates.plan_paths(context, tests.Verification, [], [id], gates.Change)?
    assert [entry.id for entry in selected.cases] == [id]
    assert selected.products == [tests.Xsh]
    assert selected.cases[0].tier == .Scenario
  }
  assert gates.plan_paths(context, tests.Verification, [], [], gates.Change)?.cases.is_empty()
  for changed_path in ["dev/performance/core_bench.xsh", "dev/performance/cli/core_bench.xsh", "dev/performance/core_trace.xsh", "dev/performance/core_trace_run.xsh", "dev/tests/test-performance-core-bench.xsh"] {
    let changed = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in changed.cases] == ["verification/core-bench"]
  }
  for changed_path in ["dev/performance/core_cases.xsh", "dev/performance/core-cases.xsh", "dev/tests/test-core-cases.xsh"] {
    let changed = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in changed.cases] == ["verification/core-cases"]
  }
  let fixture = gates.plan_paths(context, tests.Verification, ["dev/performance/fixtures/core-cases/traversal.xsh"], [], gates.Change)?
  assert [entry.id for entry in fixture.cases] == ["verification/core-cases"]
  for id in ["performance/core-wc-small/trace", "performance/core-wc-medium/trace", "performance/core-sort-small/trace", "performance/core-awk-small/trace", "performance/core-traversal-small/trace", "performance/core-traversal-medium/trace", "performance/core-traversal-large/trace", "performance/core-spawn-small/trace", "performance/core-spawn-medium/trace", "performance/core-spawn-large/trace"] {
    let trace = gates.plan_paths(context, tests.Verification, [], [id], gates.Change)?
    assert [entry.id for entry in trace.cases] == [id]
    assert trace.products == [tests.Xsh, tests.Xsht]
    assert trace.cases[0].tier == .Scenario
  }
  for id in ["performance/core-pipeline-small/correctness", "performance/core-pipeline-medium/correctness", "performance/core-pipeline-large/correctness"] {
    let pipeline = gates.plan_paths(context, tests.Verification, [], [id], gates.Change)?
    assert [entry.id for entry in pipeline.cases] == [id]
    assert pipeline.products == [tests.Xsh, tests.Xsht]
    assert pipeline.cases[0].tier == .Scenario
  }
}

test test_inference_corpus_changes_do_not_select_unrelated_native_tests {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/corpus/check.sh", "dev/performance/corpus/check_views.sh", "dev/performance/corpus/witnesses/source-read.erased.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert selected.cases.is_empty()
    assert selected.unresolved == [f"inference corpus verification requires explicit external inputs: {changed_path}"]
  }
}

test test_an_adapter_stopped_by_sigint_or_sigterm_is_cancelled_not_failed {
  assert gates.workload_cancelled(130)
  assert gates.workload_cancelled(143)
  for raw in [0, 1, 2, 137] { assert ! gates.workload_cancelled(raw) }
}

test test_compile_only_cases_do_not_report_a_runtime_budget {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["Cargo.toml"], [], gates.Change)?
  let compile = [entry for entry in plan.cases |> where .id == "check-compile"]
  assert compile.len() == 1
  let report = gates.limit_report(compile[0])
  assert report.timeout_seconds == null
  assert report.limit_owner == "compilation"
  let timed = [entry for entry in plan.cases |> where .id == "test-api"]
  assert timed.len() == 1
  let timed_report = gates.limit_report(timed[0])
  assert timed_report.timeout_seconds == 300 and timed_report.limit_owner == "runtime"
}

test test_frozen_witness_tool_changes_select_their_contract_tests {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/corpus/frozen_witnesses.xsh", "dev/performance/corpus/frozen_witness_corpus.xsh", "dev/performance/corpus/trees.xsh", "dev/performance/corpus/tsv.xsh", "dev/performance/corpus/arguments.xsh", "dev/tests/test-performance-corpus-frozen-witnesses.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in selected.cases] == ["verification/frozen-witnesses"]
    assert selected.products == [tests.Xsh, tests.Xsht]
    assert selected.unresolved.is_empty()
  }
}

test test_corpus_tool_changes_select_their_native_contracts {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/corpus/compare_tree.xsh", "dev/performance/corpus/typing/cohort.xsh", "dev/performance/corpus/typing/validate.xsh", "dev/tests/test-performance-corpus-tools.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in selected.cases] == ["verification/corpus-tools"]
    assert selected.unresolved.is_empty()
  }
  for changed_path in ["dev/performance/corpus/apply_spans.xsh", "dev/performance/corpus/append_probes.xsh", "dev/tests/test-performance-corpus-spans.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in selected.cases] == ["verification/corpus-spans"]
    assert selected.unresolved.is_empty()
  }
}

test test_closure_row_changes_select_their_contract_tests {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/closure_fixture.xsh", "dev/performance/closure_rows.xsh", "dev/tests/test-performance-closure-rows.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in selected.cases] == ["verification/closure-rows"]
    assert selected.products == [tests.Xsh, tests.Xsht]
    assert selected.unresolved.is_empty()
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-performance-closure-rows.xsh"]
    } else {
      assert false
    }
  }
}

test test_worker_dag_changes_select_their_contract_tests {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/worker_dag.xsh", "dev/performance/worker_dag/driver.xsh", "dev/performance/worker_dag/worker.xsh", "dev/tests/test-performance-worker-dag.xsh", "dev/performance/pinned_launch.xsh", "dev/performance/pinned_launch/launch.sh", "dev/tests/test-performance-pinned-launch.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in selected.cases] == ["verification/pinned-launch", "verification/worker-dag"]
    assert selected.products == [tests.Xsh, tests.Xsht]
    assert selected.unresolved.is_empty()
    if let .RunCommand(pinned) = selected.cases[0].execution {
      assert pinned.argv[1..] == ["test", "dev/tests/test-performance-pinned-launch.xsh"]
    } else {
      assert false
    }
    if let .RunCommand(spec) = selected.cases[1].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-performance-worker-dag.xsh"]
    } else {
      assert false
    }
  }
}

test test_par_map_changes_select_their_contract_tests {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/par_map.xsh", "dev/performance/par_map/setup-one.xsh", "dev/tests/test-performance-par-map.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in selected.cases] == ["verification/par-map"]
    assert selected.products == [tests.Xsh, tests.Xsht]
    assert selected.unresolved.is_empty()
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-performance-par-map.xsh"]
    } else {
      assert false
    }
  }
}

test test_annotation_erasure_tool_changes_select_their_contract_tests {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/corpus/erase_sites.xsh", "dev/performance/corpus/pycompat.xsh", "dev/tests/test-performance-corpus-erase-sites.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    let expected = if changed_path.ends_with("pycompat.xsh") { ["verification/erase-sites", "verification/corpus-spans"] } else { ["verification/erase-sites"] }
    assert [entry.id for entry in selected.cases] == expected
    assert selected.products == [tests.Xsh, tests.Xsht]
    assert selected.unresolved.is_empty()
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-performance-corpus-erase-sites.xsh"]
    } else {
      test.fail("the erasure case was not a native test command")
    }
  }
  let other = gates.plan_paths(context, tests.Verification, ["dev/performance/corpus/inventory.sh"], [], gates.Change)?
  assert other.unresolved.len() == 1
}

test test_frontend_disposal_scenarios_select_exact_runtime_controls {
  let context = fixtures.linux_context(p"/repo")?
  for id in ["compiler/frontend-disposal/schemes", "compiler/frontend-disposal/compact-entry"] {
    let selected = gates.plan_paths(context, tests.Verification, [], [id], gates.Change)?
    assert [entry.id for entry in selected.cases] == [id]
    assert selected.products.is_empty()
    assert selected.cases[0].tier == .Scenario
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert "--exact" in spec.argv
    } else {
      test.fail("frontend disposal case must run its exact Rust control")
    }
  }
}

test test_frontend_scenario_and_owner_are_explicit {
  let context = fixtures.linux_context(p"/repo")?
  let id = "performance/frontend-edit/correctness"
  let scenario = gates.plan_paths(context, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in scenario.cases] == [id]
  assert scenario.products == [tests.Xsh, tests.Xsht]
  assert scenario.cases[0].tier == .Scenario
  for changed_path in ["dev/performance/frontend_cases.xsh", "dev/performance/frontend_run.xsh", "dev/performance/frontend_scenario.xsh", "dev/tests/test-frontend-cases.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    let expected = ["verification/frontend-cases"]
    assert [entry.id for entry in selected.cases] == expected
    assert selected.products == [tests.Xsh, tests.Xsht]
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-frontend-cases.xsh"]
    } else { test.fail("expected a native test command") }
  }
}

test test_inference_workload_changes_select_their_native_contracts {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/inference_workloads.xsh", "dev/tests/test-inference-workloads.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    let expected = if changed_path == "dev/tests/test-inference-workloads.xsh" { ["verification/inference-workloads"] } else { ["verification/inference-workloads", "verification/inference-measurement", "verification/frontend-cases"] }
    assert [entry.id for entry in selected.cases] == expected
    assert selected.products == [tests.Xsh, tests.Xsht]
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-inference-workloads.xsh"]
    } else { test.fail("expected a native test command") }
  }
}

test test_json_n_case_has_correctness_only_scope_and_requires_explicit_selection {
  let context = fixtures.linux_context(p"/repo")?
  let id = "performance/json-n/correctness"
  let selected = gates.plan_paths(context, tests.Verification, [], [id], gates.Change)?
  assert [entry.id for entry in selected.cases] == [id]
  assert selected.products == [tests.Xsh]
  assert selected.cases[0].tier == .Scenario
  assert selected.cases[0].reasons == [
    "json-n output/status/state correctness only; product and source bound to gate preparation; performance not measured",
  ]
  assert gates.plan_paths(context, tests.Verification, [], [], gates.Change)?.cases.is_empty()
}

test test_performance_python_owners_select_contract_tests {
  let context = fixtures.linux_context(p"/repo")?
  for changed_path in ["dev/performance/consolidation-run.xsh", "dev/performance/consolidation_harness.xsh", "dev/tests/test-consolidation-harness.xsh", "bench/consolidation/fetch.xsh", "bench/consolidation/versions.lock.json"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in plan.cases] == ["verification/consolidation-harness"]
  }
  for changed_path in ["dev/performance/consolidation-prepare.xsh", "dev/performance/consolidation_prepare.xsh", "dev/tests/test-consolidation-prepare.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in plan.cases] == ["verification/consolidation-prepare"]
  }
  for changed_path in ["dev/performance/stdlib_run.xsh", "dev/performance/stdlib_parity.xsh", "dev/performance/stdlib_port.xsh", "dev/performance/stdlib-port-run.xsh", "dev/performance/stdlib-port-parity.xsh", "dev/tests/test-stdlib-port.xsh", "bench/stdlib-port/linux-runner.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in plan.cases] == ["verification/stdlib-port"]
  }
  for changed_path in ["dev/performance/tokei_scenario.xsh", "dev/performance/tokei_case.xsh", "dev/performance/tokei_driver.xsh", "dev/tests/test-tokei-scenario.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    let expected = ["verification/tokei-scenario"]
    assert [entry.id for entry in selected.cases] == expected
    assert selected.products == [tests.Xsh, tests.Xsht]
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-tokei-scenario.xsh"]
    } else { test.fail("expected a native test command") }
  }
  for changed_path in ["dev/performance/tokei_corpus.xsh", "dev/tests/test-tokei-corpus.xsh"] {
    let selected = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    let expected = if changed_path == "dev/tests/test-tokei-corpus.xsh" { ["verification/tokei-corpus"] } else { ["verification/tokei-corpus", "verification/tokei-scenario"] }
    assert [entry.id for entry in selected.cases] == expected
    assert selected.products == [tests.Xsh, tests.Xsht]
    if let .RunCommand(spec) = selected.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-tokei-corpus.xsh"]
    } else { test.fail("expected a native test command") }
  }
  for changed_path in ["dev/performance/focused.xsh", "dev/performance/focused_case.xsh", "dev/performance/focused_driver.xsh", "dev/performance/focused_diagnostics.xsh", "dev/tests/test-performance-focused.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in plan.cases] == ["verification/focused-adapter"]
    assert plan.products == [tests.Xsh, tests.Xsht]
    if let .RunCommand(spec) = plan.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-performance-focused.xsh"]
    } else {
      test.fail("focused owner did not select its native contract test")
    }
  }
  for changed_path in ["dev/performance/consolidation_fixtures.xsh", "dev/performance/consolidation-fixtures.xsh", "dev/tests/test-consolidation-fixtures.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    let expected = if changed_path.ends_with("consolidation_fixtures.xsh") { ["verification/workloads", "verification/consolidation-fixtures", "verification/consolidation-harness"] } else { ["verification/consolidation-fixtures"] }
    assert [entry.id for entry in plan.cases] == expected
    assert plan.products == [tests.Xsh, tests.Xsht]
  }
  for changed_path in ["dev/performance/check.xsh", "dev/tests/test-performance-check.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in plan.cases] == ["verification/performance-check"]
  }
  for changed_path in ["dev/performance/owned_containers.xsh", "dev/tests/test-performance-owned-containers.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert "verification/owned-containers" in [entry.id for entry in plan.cases]
  }
  let workloads = gates.plan_paths(context, tests.Verification, ["dev/performance/workloads.xsh"], [], gates.Change)?
  assert [entry.id for entry in workloads.cases] == ["verification/workloads"]
  for changed_path in ["dev/performance/resources.xsh", "dev/tests/test-performance-resources.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in plan.cases] == ["verification/resource-diagnostics"]
    if let .RunCommand(spec) = plan.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-performance-resources.xsh"]
    } else {
      test.fail("resource owner did not select its contract test")
    }
  }
  for changed_path in ["dev/performance/laputa_plan.xsh", "dev/tests/test-performance-laputa-plan.xsh"] {
    let plan = gates.plan_paths(context, tests.Verification, [changed_path], [], gates.Change)?
    assert [entry.id for entry in plan.cases] == ["verification/laputa-adapter"]
    if let .RunCommand(spec) = plan.cases[0].execution {
      assert spec.argv[1..] == ["test", "dev/tests/test-performance-laputa-plan.xsh"]
    } else {
      test.fail("Laputa adapter did not select its contract test")
    }
  }
}

test test_product_observer_can_run_after_cargo_relinks_the_driver { |ctx|
  return when system.uname()?.sysname != "Linux"

  let repo = fs.cwd()?
  let scratch = test.temp_dir(ctx, name: "gate-observer-relink")?
  let driver = fp"{scratch}/xsh"
  fs.install(ctx.xsh_bin, driver, 0o755)
  let script = fp"{scratch}/observe.xsh"
  script.write("""
use gates

Path(args[0]).remove()
let executable = gates.product_observer_program()?
run $executable (Path(args[1])) -- (Path(args[2]))
""")
  let observed = env ({XSH_MODULE_PATH: fp"{repo}/dev".display()}) {
    run.capture --text $driver $script -- $driver fp"{repo}/dev/gate_product.xsh" $ctx.xsh_bin
  }?
  assert observed.status.exited_with(0), observed.stderr
  assert hash.sha256(ctx.xsh_bin)?.hex() in observed.stdout, observed.stdout
}

test test_product_observer_binds_the_program_a_linked_product_names { |ctx|
  let repo = fs.cwd()?
  let scratch = test.temp_dir(ctx, name: "gate-observer-link")?
  let program = fp"{scratch}/xsh"
  program.write("fixture\n", mode: 0o755)
  fp"{scratch}/xshi".symlink(to: p"xsh")
  let observed = run.capture --text $ctx.xsh_bin fp"{repo}/dev/gate_product.xsh" -- fp"{scratch}/xshi"
  assert observed.status.exited_with(0), observed.stderr
  assert hash.sha256(program)?.hex() in observed.stdout, observed.stdout
}

test test_focused_json_n_binds_prepared_product_and_rejects_incomplete_report { |ctx|
  if ! p"/usr/local/bin/mold".exists() { test.skip("requires the host mold linker") }
  test.timeout(ctx, 60s)
  let repository = fs.cwd()?
  let tools = test.temp_dir(ctx, name: "gate-focused-json")?
  let root = fp"{tools}/checkout"
  root.mkdir()
  init_gate_repository(root, repository)
  fp"{root}/dev/musl-linker.sh".write(fp"{repository}/dev/musl-linker.sh".read_bytes()?)
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  let cargo_home = fp"{tools}/cargo"
  fp"{cargo_home}/bin".mkdir()
  fp"{cargo_home}/bin/kache".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  let target_dir = fp"{tools}/target"
  let product = fp"{target_dir}/x86_64-unknown-linux-musl/verification/xsh"
  let preparation = fp"{tools}/preparation"
  let image_inspections = fp"{tools}/image-inspections"
  let adapter_config = fp"{tools}/adapter-config.json"
  let image = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
  fp"{tools}/docker".write(f"""#!{ctx.xsh_bin}
if "cargo" in args and "build" in args {{ exit 0 }}
if args[0] == "image" {{
  let calls = if p"{image_inspections}".exists()? {{ p"{image_inspections}".read_text()? }} else {{ "" }}
  p"{image_inspections}".write(calls + args.join(" ") + "\\n")?
  if "--format" in args {{ print "{image}" }}
  exit 0
}}
if "gate-lane" in args {{
  p"{product.parent()}".mkdir(parents: true)?
  p"{product}".write(p"{tools}/product-wrapper".read_text()?, mode: 0o755)?
  let pinned = env.get_or("XSH_TEST_IMAGE", "")?
  let build = env.get_or("XSH_TEST_IMAGE_BUILD", "")?
  p"{preparation}".write(args.join("\\n") + "\\nPIN=" + pinned + "\\nBUILD=" + build)?
  exit 0
}}
exit 2
""", mode: 0o755)
  fp"{tools}/adapter.xsh".write(f"""
let config = json.decode(fp"{{args[1]}}".read_text()?)?.require(Record)?
let measurement = config.get("measurement")?.require(Record)?
let fixture = fp"{{measurement.get("fixtures")?.require(Str)?}}/2048/expected/json"
if ! fixture.is_file()? {{ exit 2 }}
fp"{adapter_config}".write(json.encode(config)?)
let binding = config.get("gate_binding")?.require(Record)?
let diagnostics = {{
  schema: 1,
  authority: "diagnostic_only",
  scope: "fresh_case_container",
  status: "incomplete",
  reason: "memory PSI unavailable",
}}
let product = {{sha256: binding.get("product_digest")?, mode: binding.get("product_mode")?}}
let report = if env.get_or("REPORT_MODE", "")? == "missing" {{
  json.encode({{
    case: "json-n", correctness_complete: true, cleanup_complete: true, full_cohort_run: false,
    performance_complete: false, timing_complete: false,
    product_source_binding: "gate-prepared-product-bound-to-source-snapshot",
    image_id: config.get("image_id")?, gate_binding: binding, product: product,
    resource_diagnostics: diagnostics,
  }})?
}} else {{
  json.encode({{
    case: "json-n", correctness_complete: true, cleanup_complete: true, full_cohort_run: false,
    performance_complete: false, timing_complete: false, performance_status: "not-measured",
    product_source_binding: "gate-prepared-product-bound-to-source-snapshot",
    image_id: config.get("image_id")?, gate_binding: binding, product: product,
    resource_diagnostics: diagnostics,
  }})?
}}
fp"{{measurement.get("output")?.require(Str)?}}".write(report)
exit env.get_or("ADAPTER_STATUS", "0")? as Int
""")
  fp"{tools}/product-wrapper".write(f"""#!/bin/sh
script=$1
shift
case "$script" in
  dev/performance/focused.xsh) exec '{ctx.xsh_bin}' '{tools}/adapter.xsh' "$@" ;;
  dev/performance/consolidation-fixtures.xsh)
    XSH_MODULE_PATH='{repository}/dev' exec '{ctx.xsh_bin}' '{repository}'/"$script" "$@" ;;
esac
exit 2
""", mode: 0o755)
  let inherited = env.get_or("PATH", "")?
  let source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  let base = fixtures.linux_context(p"{root}", "verification")?
  gates.execute({{...base, target_dir: p"{target_dir}"}}, ["--case", "performance/json-n/correctness"])?
}}
main()?
"""
  let result = test.expect(ctx, source, status: 0,
    stdout: ["Selected scope: json-n correctness passed", "Resource diagnostics (diagnostic only):",
      "status", "incomplete", "memory PSI unavailable", "Performance: not measured", "Full cohort: not run"],
    args: [], env: {{
      PATH: f"{tools}:{inherited}",
      CARGO_HOME: cargo_home,
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "fixture", DIST_PROFILE: "verification",
    }})?
  assert result.status == 0
  let prepared = preparation.read_text()?
  assert "performance/json-n/correctness" in prepared
  assert "--source-digest" in prepared
  assert f"PIN={image}" in prepared
  assert "BUILD=0" in prepared
  assert image in image_inspections.read_text()?
  let config = json.decode(adapter_config.read_text()?)?.require(Record)?
  assert config.get("image_id")?.require(Str)? == image
  let binding = config.get("gate_binding")?.require(Record)?
  assert binding.get("source_digest")?.require(Str)? == gate_source.capture(root)?
  assert binding.get("product_digest")?.require(Str)? == hash.sha256(product)?.hex()
  assert binding.get("product_mode")?.require(Int)? == 0o755
  let unavailable = test.expect(ctx, source, status: 2, stdout: ["incomplete", "results unavailable"],
    args: [], env: {{
      PATH: f"{tools}:{inherited}",
      CARGO_HOME: cargo_home,
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "fixture", DIST_PROFILE: "verification",
      REPORT_MODE: "missing",
    }})?
  assert unavailable.status == 2
  assert "Selected scope: json-n correctness passed" not in unavailable.stdout
}

test test_laputa_mixed_case_preserves_regular_child_status { |ctx|
  if ! p"/usr/local/bin/mold".exists() { test.skip("requires the host mold linker") }
  test.timeout(ctx, 180s)
  let repository = fs.cwd()?
  let tools = test.temp_dir(ctx, name: "laputa-mixed")?
  let checkout = fp"{tools}/checkout"
  checkout.mkdir()
  init_laputa_gate_repository(checkout, repository)
  let products = fp"{checkout}/target/x86_64-unknown-linux-musl/verification"
  products.mkdir()
  for product in ["xsh", "xsht", "xshi"] { fp"{products}/{product}".write("fixture\n", mode: 0o755) }
  let laputa = fp"{tools}/laputa"
  laputa.mkdir()
  let _ = run.capture --text git -C $laputa init --quiet
  let cargo_home = fp"{tools}/cargo"
  cargo_home.mkdir()
  fp"{cargo_home}/bin".mkdir()
  fp"{cargo_home}/bin/kache".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  let desired = fp"{tools}/status"
  let adapter_status = fp"{tools}/adapter-status"
  let adapter_called = fp"{tools}/adapter-called"
  fp"{checkout}/dev/performance/laputa_plan.xsh".write(f"""
if "--xsh" in args {{
  p"{adapter_called}".write(args.join("\\n"))?
  exit p"{adapter_status}".read_text()?.trim() as Int
}}
let result = run.capture --text p"{ctx.xsh_bin}" p"{repository}/dev/performance/laputa_plan.xsh" -- @args
print result.stdout.trim()
exit result.status.shell_code()?
""")
  let invocation = fp"{tools}/invocation"
  let preparation_invocation = fp"{tools}/preparation"
  let tag_seen = fp"{tools}/tag-seen"
  let build_calls = fp"{tools}/image-builds"
  fp"{tools}/docker".write(f"""#!{ctx.xsh_bin}
if "cargo" in args and "build" in args {{ exit 0 }}
if args[0] == "build" {{
  let log = p"{build_calls}"
  let existing = if log.exists()? {{ log.read_text()? }} else {{ "" }}
  log.write(existing + "build\\n")?
  let status = env.get_or("IMAGE_SETUP_STATUS", "0")? as Int
  exit status when status != 0
  var index = 0
  while index < args.len() {{
    if args[index] == "--iidfile" {{ Path(args[index + 1]).write("sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")? }}
    index += 1
  }}
  exit 0
}}
if args[0] == "image" {{
  let setup_status = env.get_or("IMAGE_SETUP_STATUS", "0")? as Int
  exit setup_status when setup_status != 0
  if "--format" in args {{
    if "fixture" in args and p"{tag_seen}".exists()? {{
      print "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
    }} else {{
      if "fixture" in args {{ p"{tag_seen}".write("seen")? }}
      print "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    }}
  }}
  exit 0
}}
if "--laputa-preparation" in args {{ p"{preparation_invocation}".write(args.join("\\n"))?; exit 0 }}
p"{invocation}".write(args.join("\\n"))?
exit p"{desired}".read_text()?.trim() as Int
""", mode: 0o755)
  let inherited = env.get_or("PATH", "")?
  let source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.execute(fixtures.linux_context(p"{checkout}")?, ["--case", "showcase/tokei/correctness", "--case", "laputa/pm.make/plan", "--laputa-root", "{laputa}"])?
}}
main()?
"""
  for pair in [[0, 0], [2, 1], [1, 0], [130, 0]] {
    let status = pair[0]
    let external = pair[1]
    desired.write(f"{status}")
    if tag_seen.exists() { tag_seen.remove() }
    adapter_status.write(f"{external}")
    let expected = if status == 130 { 130 } else if status == 1 or external == 1 { 1 } else if status == 2 { 2 } else { 0 }
    test.expect(ctx, source, status: expected, args: [], env: {{
      PATH: f"{tools}:{inherited}", CARGO_HOME: cargo_home,
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "fixture", DIST_PROFILE: "verification",
    }})?
    assert "laputa/pm.make/plan" not in invocation.read_lines()?
    assert "showcase/tokei/correctness" in invocation.read_lines()?
    let pinned = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    assert pinned in preparation_invocation.read_lines()?
    assert pinned in invocation.read_lines()?
    if status in [0, 2] { assert pinned in adapter_called.read_lines()? }
  }
  invocation.remove()
  preparation_invocation.remove()
  test.expect(ctx, source, status: 2, stdout: ["incomplete"], args: [], env: {{
    PATH: f"{tools}:{inherited}", CARGO_HOME: cargo_home, DIST_PROFILE: "verification",
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_TEST_IMAGE_BUILD: "0",
    XSH_TEST_IMAGE: "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
  }})?
  assert ! invocation.exists()?
  assert ! preparation_invocation.exists()?
  if tag_seen.exists() { tag_seen.remove() }
  desired.write("0")
  adapter_status.write("0")
  test.expect(ctx, source, status: 0, args: [], env: {{
    PATH: f"{tools}:{inherited}", CARGO_HOME: cargo_home, DIST_PROFILE: "verification",
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
    XSH_TEST_IMAGE_BUILD: "1", XSH_TEST_IMAGE: "fixture",
  }})?
  assert build_calls.read_lines()? == ["build"]
  assert "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" in preparation_invocation.read_lines()?
  invocation.remove()
  preparation_invocation.remove()
  for setup in [["0", "1", "2"], ["1", "1", "2"], ["0", "130", "130"], ["1", "130", "130"]] {
    test.expect(ctx, source, status: setup[2] as Int, args: [], env: {{
      PATH: f"{tools}:{inherited}", CARGO_HOME: cargo_home, DIST_PROFILE: "verification",
      XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev",
      XSH_TEST_IMAGE_BUILD: setup[0], IMAGE_SETUP_STATUS: setup[1], XSH_TEST_IMAGE: "fixture",
    }})?
    assert ! invocation.exists()?
    assert ! preparation_invocation.exists()?
  }
}

test test_local_inference_case_owns_only_its_compiler_source_and_exact_tests {
  let ctx = fixtures.linux_context(p"/repo")?
  let id = "compiler/local-inference/correctness"
  let plan = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/local_inference.rs"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == [id]
  let matching = [entry for entry in plan.cases if entry.id == id]
  assert matching.len() == 1
  assert matching[0].tier == .Edit
  assert matching[0].limit == gates.RuntimeSeconds(120)
  assert matching[0].products == [tests.Xsh, tests.Xsht]
  match matching[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "tests/xsh/local-inference.xsh::nullable_local_has_one_fixed_optional_type",
      "--exact-id", "tests/xsh/local-inference.xsh::empty_list_collects_loop_contributions_before_earlier_reads",
      "--exact-id", "tests/xsh/local-inference.xsh::nullable_local_rejects_incompatible_branch_contributions",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("local inference correctness was not an exact native command")
  }
  let explicit = gates.plan_paths(ctx, tests.Verification, [], [id], gates.Edit)?
  assert [entry.id for entry in explicit.cases] == [id]
  let changed = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/local_inference.rs"], [], gates.Change)?
  let changed_ids = [entry.id for entry in changed.cases]
  assert id in changed_ids
  assert "test-sema" in changed_ids
  assert "native-tests/xsh/checker-" in changed_ids
  let unrelated = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/host_obligations.rs"], [], gates.Change)?
  assert id not in [entry.id for entry in unrelated.cases]
}


test test_imported_inference_case_owns_scheme_source_and_exact_tests {
  let ctx = fixtures.linux_context(p"/repo")?
  let id = "compiler/imported-inference/correctness"
  let plan = gates.plan_paths(ctx, tests.Verification, ["src/sema/schemes.rs"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == [id]
  assert plan.cases[0].limit == gates.RuntimeSeconds(120)
  assert plan.products == [tests.Xsh, tests.Xsht]
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "tests/xsh/full-inference-callables.xsh::test_full_inference_imported_generic_alias_instantiates_int_str_bool",
      "--exact-id", "tests/xsh/full-inference-callables.xsh::test_full_inference_imported_alias_flows_through_proc_result_and_producer",
      "--exact-id", "tests/xsh/full-inference-callables.xsh::test_full_inference_private_module_callables_remain_inaccessible",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("imported inference correctness was not an exact native command")
  }
  let explicit = gates.plan_paths(ctx, tests.Verification, [], [id], gates.Edit)?
  assert [entry.id for entry in explicit.cases] == [id]
  let changed = gates.plan_paths(ctx, tests.Verification, ["src/sema/schemes.rs"], [], gates.Change)?
  let changed_ids = [entry.id for entry in changed.cases]
  assert id in changed_ids
  assert "test-sema" in changed_ids
  assert "native-tests/xsh/checker-" in changed_ids
  let unrelated = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/local_inference.rs"], [], gates.Edit)?
  assert [entry.id for entry in unrelated.cases] == ["compiler/local-inference/correctness"]
}


test test_inference_work_case_owns_collection_source_and_exact_unit_test {
  let ctx = fixtures.linux_context(p"/repo")?
  let id = "compiler/inference-work/correctness"
  let plan = gates.plan_paths(ctx, tests.Verification, ["src/sema/inference_work.rs"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == [id]
  assert plan.cases[0].limit == gates.RuntimeSeconds(120)
  assert plan.products == []
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[5..] == [
      "-p", "xsh", "--lib",
      "frontend_stats::tests::inference_work_invocations_are_isolated_and_generic_calls_count_instantiations",
      "--", "--exact",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("inference work correctness was not an exact Rust unit test")
  }
  let explicit = gates.plan_paths(ctx, tests.Verification, [], [id], gates.Edit)?
  assert [entry.id for entry in explicit.cases] == [id]
  let changed = gates.plan_paths(ctx, tests.Verification, ["src/sema/inference_work.rs"], [], gates.Change)?
  let changed_ids = [entry.id for entry in changed.cases]
  assert id in changed_ids
  assert "test-sema" in changed_ids
  assert "native-tests/xsh/checker-" in changed_ids
  let unrelated = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/local_inference.rs"], [], gates.Edit)?
  assert [entry.id for entry in unrelated.cases] == ["compiler/local-inference/correctness"]
}

test test_cat_edit_selects_bounded_byte_stream_and_error_contracts {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/cat.xsh"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["core/cat/byte-stream"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "core/tests/test-cat.xsh::test_cat_file_and_stdin",
      "--exact-id", "core/tests/test-cat.xsh::test_cat_preserves_non_utf8_bytes_across_chunks",
      "--exact-id", "core/tests/test-cat.xsh::test_cat_reports_each_failure_and_exits_one",
      "--exact-id", "core/tests/test-cat.xsh::test_cat_accepts_non_utf8_file_path_arguments",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("cat byte-stream case was not an exact native command")
  }
}

test test_cat_change_selects_its_module_and_exact_external_consumers {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/cat.xsh"], [], gates.Change)?
  assert [entry.id for entry in plan.cases] == ["core/cat/full-module", "core/cat/external-consumers"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == ["test", "core/tests/test-cat.xsh"]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("cat module was not a native file selection")
  }
  match plan.cases[1].execution {
    gates.RunCommand(spec) => {
      assert spec.argv[1] == "test"
      assert spec.argv.len() == 134
      let ids: List[Str] = collect {
        for index in range(spec.argv.len()) {
          continue when index < 2 or index % 2 != 0
          assert spec.argv[index] == "--exact-id"
          yield spec.argv[index + 1]
        }
      }
      assert ids.len() == 66
      for id in [
        "core/tests/test-bb-cat.xsh::test_bb_cat_cat_n_17793a2a",
        "core/tests/test-gnu-cat.xsh::test_gnu_cat_cat_self_log",
        "core/tests/test-gnu-cksum.xsh::test_gnu_cksum_md5sum_parallel_log",
        "core/tests/test-gnu-cp.xsh::test_gnu_cp_sparse_to_pipe_log",
        "core/tests/test-gnu-misc.xsh::test_gnu_misc_invalid_opt_log",
        "core/tests/test-gnu-wc.xsh::test_gnu_wc_wc_parallel_log",
        "core/tests/test-uu-cat.xsh::test_uu_cat_fifo_symlink",
        "core/tests/test-uu-numfmt-1.xsh::test_uu_numfmt_diagnostics_plain_message_when_stderr_is_a_pipe",
        "core/tests/test-uu-stat.xsh::test_uu_stat_diagnostics_plain_message_when_stderr_is_a_pipe",
        "core/tests/test-uu-support.xsh::test_uu_support_non_utf8_argv",
      ] {
        assert id in ids, f"cat external consumer missing: {id}"
      }
      assert "native-core/tests" not in ids
    }
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("cat external consumers were not exact native tests")
  }
}

test test_uniq_edit_selects_record_grouping_and_stream_contracts {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/uniq.xsh"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["core/uniq/records"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "core/tests/test-uniq.xsh::test_uniq_merges_adjacent_lines_and_counts",
      "--exact-id", "core/tests/test-uniq.xsh::test_uniq_count_spans_stdin_chunks",
      "--exact-id", "core/tests/test-uniq.xsh::test_uniq_skips_fields_chars_and_limits_width",
      "--exact-id", "core/tests/test-uniq.xsh::test_uniq_zero_terminated",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("uniq records case was not an exact native command")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["core/uniq.xsh"], [], gates.Change)?
  assert [entry.id for entry in change.cases] == ["native-core/tests/test-uniq.xsh"]
  assert change.unresolved.is_empty()
}

test test_find_edit_selects_traversal_and_path_contracts {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/find.xsh"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["core/find/traversal"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "core/tests/test-find.xsh::test_find_boolean_expression_prune_and_print0",
      "--exact-id", "core/tests/test-find.xsh::test_find_parentheses_negation_depth_and_predicates",
      "--exact-id", "core/tests/test-find.xsh::test_find_metadata_survives_delete_for_later_actions",
      "--exact-id", "core/tests/test-find.xsh::test_find_accepts_non_utf8_operands",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("find traversal case was not an exact native command")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["core/find.xsh"], [], gates.Change)?
  assert [entry.id for entry in change.cases] == ["native-core/tests/test-find.xsh"]
  assert change.unresolved.is_empty()
}

test test_sort_edit_selects_ordering_and_spill_contracts {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/sort.xsh"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["core/sort/ordering"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "core/tests/test-sort.xsh::test_sort_unique_reverse",
      "--exact-id", "core/tests/test-sort.xsh::test_sort_numeric_preserves_decimal_precision_and_uniqueness",
      "--exact-id", "core/tests/test-sort.xsh::test_sort_separator_null_and_invalid_character_counts",
      "--exact-id", "core/tests/test-sort.xsh::test_sort_buffer_size_spills_sorted_runs",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("sort ordering case was not an exact native command")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["core/sort.xsh"], [], gates.Change)?
  assert [entry.id for entry in change.cases] == ["native-core/tests/test-sort.xsh"]
  assert change.unresolved.is_empty()
}

test test_xargs_edit_selects_process_and_stream_contracts {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/xargs.xsh"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["core/xargs/processes"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "core/tests/test-xargs.xsh::test_xargs_quotes_and_nul_preserve_argument_boundaries",
      "--exact-id", "core/tests/test-xargs.xsh::test_xargs_batch_replacement_empty_and_status",
      "--exact-id", "core/tests/test-xargs.xsh::test_xargs_parallel_and_fatal_child_status",
      "--exact-id", "core/tests/test-xargs.xsh::test_xargs_argfile_preserves_child_standard_input",
      "--exact-id", "core/tests/test-xargs.xsh::test_xargs_token_spans_reader_chunk_boundary",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("xargs processes case was not an exact native command")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["core/xargs.xsh"], [], gates.Change)?
  assert [entry.id for entry in change.cases] == ["native-core/tests/test-xargs.xsh"]
  assert change.unresolved.is_empty()
}

test test_awk_edit_selects_record_and_program_contracts {
  let ctx = fixtures.linux_context(fs.cwd()?)?
  let plan = gates.plan_paths(ctx, tests.Verification, ["core/awk.xsh"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["core/awk/records"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "core/tests/test-awk.xsh::test_awk_fields_begin_end_and_precedence",
      "--exact-id", "core/tests/test-awk.xsh::test_awk_arrays_functions_and_loops",
      "--exact-id", "core/tests/test-awk.xsh::test_awk_record_and_field_mutation",
      "--exact-id", "core/tests/test-awk.xsh::test_awk_gawk_regex_record_separators_and_rt",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("awk records case was not an exact native command")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["core/awk.xsh"], [], gates.Change)?
  assert [entry.id for entry in change.cases] == ["core/awk/records"]
  assert change.unresolved.is_empty()
  assert change.available_scenarios == ["native-core/tests/test-awk.xsh"]
}

test test_json_edit_selects_structured_data_contracts {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["src/modules/json.rs"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["runtime/json/structured-data"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "tests/xsh/stdlib/json.xsh::test_json_codec_rejects_duplicates_and_preserves_numeric_boundaries",
      "--exact-id", "tests/xsh/stdlib/json.xsh::test_json_get_overloads_and_encoded_lines",
      "--exact-id", "tests/xsh/stdlib/json.xsh::test_json_set_updates_the_named_position",
      "--exact-id", "tests/xsh/stdlib/json.xsh::test_json_remove_drops_the_named_position",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("JSON structured-data case was not an exact native command")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["src/modules/json.rs"], [], gates.Change)?
  assert "test-stdlib-catalog" in [entry.id for entry in change.cases]
  assert "runtime/json/structured-data" not in [entry.id for entry in change.cases]
}

test test_effect_inference_edit_selects_capability_contracts {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/infer_effects.rs"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["compiler/effect-inference/correctness"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved.is_empty()
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[1..] == [
      "test",
      "--exact-id", "tests/xsh/full-inference-effect-union.xsh::test_imported_effect_union_preserves_promised_bounds_and_independent_types",
      "--exact-id", "tests/xsh/full-inference-effect-union.xsh::test_imported_effect_union_reports_a_missing_capability",
      "--exact-id", "tests/xsh/full-inference-effect-union.xsh::test_imported_effect_union_keeps_unknown_dynamic_effects_rejected",
      "--exact-id", "tests/xsh/full-inference-stream-effects.xsh::test_full_inference_inferred_stream_effect_alias_rejects_empty_bound",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("effect inference case was not an exact native command")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["src/sema/check/infer_effects.rs"], [], gates.Change)?
  assert "test-sema" in [entry.id for entry in change.cases]
}

test test_frontend_retention_edit_selects_exact_measurement_contract {
  let ctx = fixtures.linux_context(p"/repo")?
  let id = "compiler/frontend-retention/correctness"
  let plan = gates.plan_paths(ctx, tests.Verification, ["src/frontend_stats.rs"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == [id]
  assert plan.products == []
  match plan.cases[0].execution {
    gates.RunCommand(spec) => assert spec.argv[5..] == [
      "-p", "xsh", "--lib", "frontend_stats::tests::indexed_execution_retained_columns_are_stable", "--", "--exact",
    ]
    gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("frontend retention case was not an exact Rust test")
  }
  let change = gates.plan_paths(ctx, tests.Verification, ["src/frontend_stats.rs"], [], gates.Change)?
  assert "test-frontend-memory" in [entry.id for entry in change.cases]
}

test test_constraint_solver_edit_selects_reference_continuations {
  let ctx = fixtures.linux_context(p"/repo")?
  let id = "compiler/constraint-solver/correctness"
  for source_path in ["src/sema/constraints.rs", "src/sema/constraints/operations.rs"] {
    let plan = gates.plan_paths(ctx, tests.Verification, [source_path], [], gates.Edit)?
    assert [entry.id for entry in plan.cases] == [id]
    assert plan.products == []
    match plan.cases[0].execution {
      gates.RunCommand(spec) => assert spec.argv[5..] == [
        "-p", "xsh", "--lib", "sema::constraints::reference_tests::production_trials_restore_generalization_and_row_continuations", "--", "--exact",
      ]
      gates.DocumentationCheck | .Alias | .ManualFull | .ManualPreparation(_) | .ManualCommand(_) | .ManualNative | .ManualDocumentation => test.fail("constraint solver case was not an exact Rust test")
    }
    let change = gates.plan_paths(ctx, tests.Verification, [source_path], [], gates.Change)?
    assert "test-sema" in [entry.id for entry in change.cases]
  }
}

test test_source_edit_cases_deduplicate_and_preserve_unresolved_paths {
  let ctx = fixtures.linux_context(p"/repo")?
  let plan = gates.plan_paths(ctx, tests.Verification,
    ["core/uniq.xsh", "core/find.xsh", "core/uniq.xsh", "unknown/example.xsh"], [], gates.Edit)?
  assert [entry.id for entry in plan.cases] == ["core/uniq/records", "core/find/traversal"]
  assert plan.products == [tests.Xsh, tests.Xsht]
  assert plan.unresolved == ["unknown verification owner: unknown/example.xsh"]
}

test test_gate_status_reports_current_stale_and_not_run_evidence_without_starting_work { |ctx|
  test.timeout(ctx, 120s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-status")?
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{root}/{name}".write("") }
  fp"{root}/dev".mkdir()
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl/verification".mkdir()
  for product in ["xsh", "xsht", "xshi"] {
    fp"{root}/target/x86_64-unknown-linux-musl/verification/{product}".write("fixture\n", mode: 0o755)
  }
  fp"{root}/tools".mkdir()
  fixtures.musl_host_compiler(fp"{root}/tools")
  fp"{root}/dev/gate_case.xsh".write(fp"{repository}/dev/gate_case.xsh".read_bytes()?)
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  let cargo_calls = fp"{root}/cargo-calls"
  let harness_calls = fp"{root}/harness-calls"
  let harness = fp"{root}/target/prepared-test"
  let harness_source = f"""#!{ctx.xsh_bin}
let name = args[0] + "::case"
if "--list" in args {{
  print json.encode({{type: "suite", event: "discovery"}})?
  print json.encode({{type: "test", event: "discovered", name: name, ignore: false}})?
  print json.encode({{type: "suite", event: "completed", tests: 1, benchmarks: 0, total: 1, ignored: 0}})?
}} else {{
  let output = p"{harness_calls}"
  let previous = if output.exists()? {{ output.read_text()? }} else {{ "" }}
  output.write(previous + args[0] + "\\n")?
  print json.encode({{type: "suite", event: "started", test_count: 1}})?
  print json.encode({{type: "test", event: "started", name: name}})?
  print json.encode({{type: "test", event: "ok", name: name}})?
  print json.encode({{type: "suite", event: "ok", passed: 1, failed: 0, ignored: 0}})?
}}
"""
  harness.write(harness_source, mode: 0o755)
  fp"{root}/tools/cargo".write(f"""#!{ctx.xsh_bin}
let output = p"{cargo_calls}"
let previous = if output.exists()? {{ output.read_text()? }} else {{ "" }}
output.write(previous + args.join(" ") + "\\n")?
if args[0] == "test" {{
  if "--no-run" not in args {{ exit 99 }}
  print json.encode({{reason: "compiler-artifact", profile: {{test: true}}, executable: "{harness}"}})?
  print json.encode({{reason: "build-finished", success: true}})?
}}
""", mode: 0o755)
  let docker_marker = fp"{root}/docker-started"
  fp"{root}/tools/docker".write(f"#!/bin/sh\ntouch '{docker_marker}'\nexit 1\n", mode: 0o755)
  init_gate_repository(root, repository)
  let inherited = env.get_or("PATH", "")?
  let environment = {PATH: f"{root}/tools:{inherited}", XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification"}
  let run_source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.lane(fixtures.linux_context(p"{root}")?, ["--case", "test-route-witness-unit"])?
}}
main()?
"""
  let status_source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.execute(fixtures.linux_context(p"{root}")?, ["--status", "--case", "test-route-witness-unit"])?
}}
main()?
"""
  let id = "test-route-witness-unit"
  let record = fp"{root}/.work/gate/cases/{id}.json"
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: not run", "Full: not run"], args: [], env: environment)?
  assert ! record.exists()?
  assert ! cargo_calls.exists()?
  test.expect(ctx, run_source, status: 0, args: [], env: environment)?
  assert record.exists()?
  let compile_calls = cargo_calls.read_lines()?.len()
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: current", "Full: not run"], args: [], env: environment)?
  harness.write("#!/bin/sh\nexit 0\n", mode: 0o755)
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: stale (product changed: {harness}", "Full: not run"], args: [], env: environment)?
  harness.write(harness_source, mode: 0o755)
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: current"], args: [], env: environment)?
  fp"{root}/Cargo.toml".write("edited\n")
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: stale (source changed)", "Full: not run"], args: [], env: environment)?
  fp"{root}/Cargo.toml".write("")
  record.write("{not json")
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: stale (unreadable record"], args: [], env: environment)?
  record.remove()
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: not run"], args: [], env: environment)?
  assert cargo_calls.read_lines()?.len() == compile_calls
  assert harness_calls.read_lines()?.len() == 1
  assert ! docker_marker.exists()?
}

test test_gate_status_tracks_laputa_scenario_evidence_after_the_external_run { |ctx|
  if ! p"/usr/local/bin/mold".exists() { test.skip("requires the host mold linker") }
  test.timeout(ctx, 120s)
  let repository = fs.cwd()?
  let root = test.temp_dir(ctx, name: "gate-status-laputa")?
  for name in ["Cargo.toml", "rust-toolchain.toml", "xsht-config.ini"] { fp"{root}/{name}".write("") }
  fp"{root}/dev".mkdir()
  fp"{root}/target".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl".mkdir()
  fp"{root}/target/x86_64-unknown-linux-musl/verification".mkdir()
  for product in ["xsh", "xsht", "xshi"] {
    fp"{root}/target/x86_64-unknown-linux-musl/verification/{product}".write("fixture\n", mode: 0o755)
  }
  fp"{root}/dev/gate_product.xsh".write(fp"{repository}/dev/gate_product.xsh".read_bytes()?)
  fp"{root}/dev/musl-linker.sh".write("#!/bin/sh\n", mode: 0o755)
  let laputa = test.temp_dir(ctx, name: "gate-status-laputa-root")?
  let _ = run.capture --text git -C $laputa init --quiet
  let cargo_home = test.temp_dir(ctx, name: "gate-status-cargo-home")?
  fp"{cargo_home}/bin".mkdir()
  fp"{cargo_home}/bin/kache".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{root}/tools".mkdir()
  fp"{root}/dev/performance".mkdir()
  fp"{root}/dev/performance/laputa_plan.xsh".write("""
exit 0 when "--xsh" in args
print "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
""")
  fp"{root}/tools/docker".write(f"""#!{ctx.xsh_bin}
if "cargo" in args and "build" in args {{ exit 0 }}
if args[0] == "image" {{
  if "--format" in args {{ print "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" }}
  exit 0
}}
exit 0
""", mode: 0o755)
  init_gate_repository(root, repository)
  let inherited = env.get_or("PATH", "")?
  let environment = {PATH: f"{root}/tools:{inherited}", CARGO_HOME: cargo_home,
    XSH_MODULE_PATH: f"{repository}/dev/tests:{repository}/dev", XSH_DEV_BUILD_PRELOAD: "", DIST_PROFILE: "verification",
    XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "fixture"}
  let id = "laputa/pm.make/plan"
  let request = f"""["--case", "{id}", "--laputa-root", "{laputa}"]"""
  let run_source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.execute(fixtures.linux_context(p"{root}")?, {request})?
}}
main()?
"""
  let status_source = f"""
use gates
use fixtures
proc main() [fs, process, env, time, error, io] {{
  gates.execute(fixtures.linux_context(p"{root}")?, ["--status", "--case", "{id}", "--laputa-root", "{laputa}"])?
}}
main()?
"""
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: not run"], args: [], env: environment)?
  test.expect(ctx, run_source, status: 0, args: [], env: environment)?
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: current"], args: [], env: environment)?
  fp"{root}/Cargo.toml".write("edited\n")
  test.expect(ctx, status_source, status: 0, stdout: [f"{id}: stale (source changed)"], args: [], env: environment)?
}

test test_container_ownership_repair_returns_container_written_outputs_to_the_host_user_and_is_verified { |ctx|
  let root = test.temp_dir(ctx, name: "ownership-repair")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  let log = fp"{root}/chown-args"
  fp"{tools}/chown".write("""#!/bin/sh
printf '%s\\n' "$@" > "$CHOWN_ARGS"
""", mode: 0o755)
  fp"{tools}/find".write("#!/bin/sh\nprintf '%s' \"$STRAY\"\n", mode: 0o755)
  let checkout = fp"{root}/checkout"
  fp"{checkout}/.work/gate/cases".mkdir()
  let gate_ctx = fixtures.linux_context(checkout, "verification")?
  env ({PATH: tools, HOST_UID: "1000", HOST_GID: "1000", CHOWN_ARGS: log, STRAY: ""}) {
    docker.repair_mounted_outputs(gate_ctx)
  }
  assert log.read_lines()? == ["-R", "1000:1000", gate_ctx.target_dir.display(), fp"{checkout}/.work/gate".display()]
  fp"{checkout}/.work/consolidation".mkdir()
  env ({PATH: tools, HOST_UID: "1000", HOST_GID: "1000", CHOWN_ARGS: log, STRAY: ""}) {
    docker.repair_mounted_outputs(gate_ctx)
  }
  assert log.read_lines()? == ["-R", "1000:1000", gate_ctx.target_dir.display(), fp"{checkout}/.work/gate".display(), fp"{checkout}/.work/consolidation".display()]
  env ({PATH: tools, HOST_UID: "1000", HOST_GID: "1000", CHOWN_ARGS: log, STRAY: "/work/target/x"}) {
    match docker.repair_mounted_outputs(gate_ctx) {
      Ok(_) => test.fail("a file still owned by root was reported repaired")
      Err(error) => assert error.message == "OwnershipError.Unrepaired"
    }
  }
}

