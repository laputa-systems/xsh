use leases
use util_linux

# A stand-in for `docker`: it logs each call's arguments to `calls` and answers
# with the first line of `responses`, which it then drops. A line is
# `STATUS|STDOUT|STDERR|DELAY`, with `\n` escapes in the two outputs; a DELAY
# makes the call sleep instead of exiting. With no line left it answers that
# the container does not exist.
const fake_docker = r"""#!/bin/sh
dir=$(dirname "$0")
printf '%s\n' "$*" >>"$dir/calls"
line=$(head -n 1 "$dir/responses" 2>/dev/null)
if [ -n "$line" ]; then tail -n +2 "$dir/responses" > "$dir/responses.next"; mv "$dir/responses.next" "$dir/responses"; else line='1||Error: No such container: x\n|'; fi
status=${line%%|*}; rest=${line#*|}
out=${rest%%|*}; rest=${rest#*|}
err=${rest%%|*}; delay=${rest#*|}
printf '%b' "$out"; printf '%b' "$err" >&2
if [ -n "$delay" ]; then exec sleep "$delay"; fi
exit "$status"
"""

const identity = ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid"]

const image = "registry.invalid/xsh/test@sha256:0000000000000000000000000000000000000000000000000000000000000000"

const wanted = "core/tests/test-lslocks.xsh::test_wanted"

# One second in nanoseconds.
const second = 1000000000

type Fixture = {root: Path, tools: Path, built: Path, rt: util_linux.Runtime}

proc git(root: Path, arguments: List[Str]) [process, error] {
  run git -C $root @identity @arguments
}

proc git_text(root: Path, arguments: List[Str]) [process, error] -> Result[Str, Error] {
  let output = run.text git -C $root @identity @arguments
  Ok(output.trim())
}

# A checkout with one Rust input commit and one later commit, plus three built
# runtime products beside it.
proc checkout(ctx: TestContext, name: Str) [fs, process, error] -> Result[Path, Error] {
  let base = test.temp_dir(ctx, name:)?
  let root = fp"{base}/checkout"
  fp"{root}/src".mkdir()
  fp"{root}/core".mkdir()
  run git init -q $root
  fp"{root}/src/lib.rs".write("fn a() {}\n")
  git(root, ["add", "-A"])
  git(root, ["commit", "-q", "-m", "rust"])
  fp"{root}/core/tool.xsh".write("print 1\n")
  git(root, ["add", "-A"])
  git(root, ["commit", "-q", "-m", "core"])
  let built = fp"{base}/built"
  built.mkdir()
  for product in util_linux.RUNTIME_PRODUCTS {
    fp"{built}/{product}".write(f"{product} product\n", mode: 0o755)
  }

  Ok(root)
}

proc rust_source(root: Path) [process, error] -> Result[Str, Error] {
  git_text(root, ["rev-parse", "HEAD~1"])
}

proc destination(root: Path) [process, error] -> Result[Path, Error] {
  Ok(fp"{root}/.work/protected-products/util-linux-runtime-{rust_source(root)?}")
}

# A qualified checkout, its native lease and a fake docker that gives
# `responses` in order.
proc make_fixture(
  ctx: TestContext,
  name: Str,
  responses: List[Str],
) [fs, process, env, error, io] -> Result[Fixture, Error] {
  let root = checkout(ctx, name)?
  let built = fp"{root.parent()}/built"
  let _ = util_linux.qualify_runtime(root, built)?
  let tools = fp"{root.parent()}/tools"
  tools.mkdir()
  fp"{tools}/docker".write(fake_docker, mode: 0o755)
  fp"{tools}/responses".write([f"{line}\n" for line in responses].join(""))
  fp"{root}/.work/tmp".mkdir()
  let lease = leases.native_lease(root)?
  let rt = util_linux.Runtime(root:, image:, docker: f"{tools}/docker", lease:, poll_ms: 0)
  Ok(Fixture(root:, tools:, built:, rt:))
}

proc calls(fixture: Fixture) [fs, error] -> Result[List[Str], Error] {
  let log = fp"{fixture.tools}/calls"
  guard log.exists() else { return Ok([]) }
  Ok(log.read_lines()?)
}

# The first two words of each call after the first.
proc later_verbs(fixture: Fixture) [fs, error] -> Result[List[Str], Error] {
  let all = calls(fixture)?
  Ok([[@line.split(" ")][0..2].join(" ") for line in all[1..]])
}

proc scratch_count(fixture: Fixture) [fs, error] -> Result[Int, Error] {
  Ok(fp"{fixture.root}/.work/tmp".glob("*")?.len())
}

proc fenced(fixture: Fixture) [fs, error] -> Result[Bool, Error] {
  let native = fp"{fixture.root}/{leases.LEASE_DIRECTORY}/native-suite.lock"
  let marker = leases.marker_path(native)
  Ok(marker.exists()? and native.read_text()?.starts_with(leases.UNRESOLVED_PREFIX))
}

proc passing(selector: Str) -> Str {
  f"0|running 1 tests\\n{selector} ... ok 1ms\\ntest result: ok. 1 passed; 0 failed; 0 skipped\\n||"
}

proc single(selector: Str) -> Bytes {
  bytes.from_text(f"running 1 tests\n{selector} ... ok 1ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\n")
}

# A parity request with the given selectors.
proc parity(command: Str? = null, commands: Str? = null, all = false, case: Str? = null) -> util_linux.Request {
  util_linux.Request(
    mode: "parity",
    products: null,
    paths: [],
    command:,
    commands:,
    all:,
    case:,
    require_positive_boundaries: false,
    probe: [],
  )
}

proc refusal(outcome: Result[Any, Error]) -> Str {
  match outcome {
    Ok(_) => "accepted"
    Err(failure) => failure.message
  }
}

test test_container_uses_the_pinned_image_reference { |ctx|
  let fixture = make_fixture(ctx, "container-image", ["0|result||", "0|removed||"])?
  assert util_linux.container(fixture.rt, "printf result")? == b"result"
  let first = calls(fixture)?[0]
  assert first.ends_with(f"{image} sh -ec printf result"), first
  assert "--network=none --cpus=1 --memory=1g --memory-swap=1g --pids-limit=128 --user=0:0" in first
  assert scratch_count(fixture)? == 0
  assert ! fenced(fixture)?
}

test test_pinned_image_must_name_a_digest { |ctx|
  let root = test.temp_dir(ctx, name: "pinned-image")?
  let lock = fp"{root}/bench/consolidation/versions.lock.json"
  lock.parent().mkdir()
  lock.write(f"{{\"base_images\": {{\"amd64\": \"{image}\"}}}}")
  assert util_linux.pinned_image(root)? == image
  lock.write("{\"base_images\": {\"amd64\": \"registry.invalid/xsh/test:latest\"}}")
  assert refusal(util_linux.pinned_image(root)) == "versions.lock.json must pin the amd64 base image by registry reference and digest"
}

test test_cleanup_failure_cannot_qualify_success { |ctx|
  let fixture = make_fixture(ctx, "cleanup-failure", ["0|result||", "1||daemon failed|"])?
  let message = refusal(util_linux.container(fixture.rt, "true"))
  assert "cleanup failed" in message and "b'daemon failed'" in message, message
  assert fenced(fixture)?
  assert scratch_count(fixture)? == 1
}

test test_removal_already_in_progress_waits_for_the_container_to_vanish { |ctx|
  let fixture = make_fixture(
    ctx,
    "removal-in-progress",
    [
      "0|result||",
      "1||Error response from daemon: removal of container x is already in progress\\n|",
      "0|[{}]||",
      "1||Error: No such container: x\\n|",
    ],
  )?
  assert util_linux.container(fixture.rt, "true")? == b"result"
  assert ! fenced(fixture)?
  assert scratch_count(fixture)? == 0
}

test test_removal_in_progress_that_never_finishes_is_unresolved { |ctx|
  let fixture = make_fixture(
    ctx,
    "removal-never-finishes",
    [
      "0|result||",
      "1||removal of container x is already in progress|",
      @["0|[{}]||" for _ in range(200)],
    ],
  )?
  assert "cleanup failed" in refusal(util_linux.container(fixture.rt, "true"))
  assert fenced(fixture)?
  assert scratch_count(fixture)? == 1
}

test test_timeout_removes_a_container_the_daemon_creates_after_the_first_removal { |ctx|
  let fixture = make_fixture(
    ctx,
    "late-container",
    [
      "0|||5",
      "1||Error: No such container: x\\n|",
      "1||Error: No such container: x\\n|",
      "0|[{}]||",
      "0|x\\n||",
    ],
  )?
  let message = refusal(util_linux.container(fixture.rt, "true", timeout_ms: 200))
  assert message.starts_with("container xsh-util-linux-") and message.ends_with("timed out after 0 seconds"), message
  assert later_verbs(fixture)? == ["rm --force", "container inspect", "container inspect", "rm --force"]
  assert ! fenced(fixture)?
  assert scratch_count(fixture)? == 0
}

test test_timeout_without_a_late_container_still_cleans_up { |ctx|
  let fixture = make_fixture(ctx, "no-late-container", ["0|||5"])?
  assert "timed out" in refusal(util_linux.container(fixture.rt, "true", timeout_ms: 200))
  assert calls(fixture)?.len() == 152
  assert ! fenced(fixture)?
  assert scratch_count(fixture)? == 0
}

test test_primary_and_cleanup_failure_details_survive { |ctx|
  let fixture = make_fixture(ctx, "primary-and-cleanup", ["3|out|err|", "1||daemon failed|"])?
  let message = refusal(util_linux.container(fixture.rt, "true"))
  assert message.starts_with(
    "reference container exited 3: stdout=out stderr=err\ncleanup also failed for xsh-util-linux-",
  ), message
  assert fenced(fixture)?
}

test test_marker_failure_detail_survives { |ctx|
  let fixture = make_fixture(ctx, "marker-failure", ["0|result||", "1||daemon failed|"])?
  let native = fp"{fixture.root}/{leases.LEASE_DIRECTORY}/native-suite.lock"
  # A marker that is already there makes the marker write fail.
  leases.marker_path(native).write("earlier\n")
  let message = refusal(util_linux.container(fixture.rt, "true"))
  assert "cleanup failed" in message and "\ncannot retain unresolved cleanup: " in message, message
}

test test_container_requires_the_native_lease { |ctx|
  let fixture = make_fixture(ctx, "no-lease", [])?
  let rt = util_linux.Runtime(root: fixture.root, image:, docker: fixture.rt.docker, lease: null, poll_ms: 0)
  assert refusal(util_linux.container(rt, "true")) == "container execution requires the original native lease"
  assert calls(fixture)? == []
}

test test_standard_module_case_keeps_its_timeout_and_exact_identity { |ctx|
  let selector = "tests/xsh/stdlib/linux_ipc.xsh::test_linux_ipc_names_reject_nul"
  let fixture = make_fixture(ctx, "standard-case", [passing(selector), "0|||"])?
  assert util_linux.native_case(fixture.rt, selector, timeout_ms: 2500)? == single(selector)
  let launch = calls(fixture)?[0]
  assert f"/products/xsht test --exact {selector}" in launch
  assert "--cap-add" not in launch
}

test test_private_case_runs_in_fresh_namespaces { |ctx|
  let fixture = make_fixture(ctx, "private-case", [passing(wanted), "0|||"])?
  let _ = util_linux.native_case(fixture.rt, wanted, private: true)?
  let launch = calls(fixture)?[0]
  assert "--cap-add=SYS_ADMIN" in launch
  assert "unshare" in util_linux.PRIVATE_NAMESPACE and "identity_keeper.xsh" in util_linux.PRIVATE_NAMESPACE
}

test test_failed_native_child_still_verifies_products { |ctx|
  let fixture = make_fixture(ctx, "failed-child", ["1|native failure||", "0|||"])?
  let qualified = destination(fixture.root)?
  fp"{qualified}/xsh".write("changed\n")
  let message = refusal(util_linux.native_case(fixture.rt, wanted))
  assert message.starts_with("qualified product changed: xsh"), message
  fp"{qualified}/xsh".write("xsh product\n")
  let again = make_fixture(ctx, "failed-child-again", ["1|native failure||", "0|||"])?
  let primary = refusal(util_linux.native_case(again.rt, wanted))
  assert primary.starts_with("reference container exited 1: stdout=native failure"), primary
  assert "product verification also failed" not in primary
}

test test_product_failure_preserves_primary_native_failure { |ctx|
  let fixture = make_fixture(ctx, "product-after-failure", [])?
  let qualified = destination(fixture.root)?
  # The container changes a product while it runs, then fails.
  fp"{fixture.tools}/responses".write("")
  fp"{fixture.tools}/docker".write(
    f"#!/bin/sh\ncase \"$1\" in run) printf changed > {qualified}/xsh; echo 'native failure' >&2; exit 1;; esac\nexit 0\n",
    mode: 0o755,
  )
  let message = refusal(util_linux.native_case(fixture.rt, wanted))
  assert message.starts_with("reference container exited 1:"), message
  assert "\nproduct verification also failed: qualified product changed: xsh" in message, message
}

test test_passing_count_cannot_hide_wrong_exact_selector { |ctx|
  let fixture = make_fixture(ctx, "wrong-selector", [passing("core/tests/test-other.xsh::test_other"), "0|||"])?
  assert "exactly one passing behavior" in refusal(util_linux.native_case(fixture.rt, wanted))
}

test test_unbounded_or_traversing_dispatch_does_not_launch { |ctx|
  let fixture = make_fixture(ctx, "no-launch", [])?
  for timeout_ms in [0, -1, 30001] {
    assert "positive timeout" in refusal(util_linux.native_case(fixture.rt, wanted, timeout_ms:))
  }

  assert "invalid exact native selector" in refusal(
    util_linux.native_case(fixture.rt, "tests/xsh/../../core/lslocks.xsh::test_wanted"),
  )
  assert calls(fixture)? == []
}

test test_source_check_rejects_traversal_before_launch { |ctx|
  let fixture = make_fixture(ctx, "source-traversal", [])?
  assert refusal(util_linux.native_source(fixture.rt, [])) == "source checks require one to eight explicit XSH files"
  for named in ["core/../Cargo.toml.xsh", "/core/lsipc.xsh", "core/missing.xsh"] {
    assert refusal(util_linux.native_source(fixture.rt, [named])) == f"invalid source check path: {named}"
  }

  assert calls(fixture)? == []
}

test test_source_check_runs_xsht_check_on_the_named_files { |ctx|
  let fixture = make_fixture(ctx, "source-check", ["0|checked\\n||", "0|||"])?
  assert util_linux.native_source(fixture.rt, ["core/tool.xsh"])? == b"checked\n"
  assert calls(fixture)?[0].ends_with("cd /work; /products/xsht check core/tool.xsh")
}

test test_qualified_products_bind_the_last_rust_input_commit_and_their_hashes { |ctx|
  let root = checkout(ctx, "qualify")?
  let built = fp"{root.parent()}/built"
  let source = rust_source(root)?
  assert util_linux.runtime_source(root)? == source
  let qualified = destination(root)?
  assert util_linux.qualify_runtime(root, built)? == qualified
  let receipt = fp"{qualified}/receipt.json".read_text()?
  assert receipt.starts_with("{\"products\": {\"xsh\": \"") and receipt.ends_with(
    f"\"schema\": 1, \"source\": \"{source}\"}}\n",
  ), receipt
  assert util_linux.runtime_receipt(qualified, source)?.keys() == ["xsh", "xsh-test-helper", "xsht"]
  assert fs.stat(qualified)?.mode % 512 == 0o755
  assert util_linux.protected_products(root)? == qualified
  assert util_linux.qualify_runtime(root, built)? == qualified
}

test test_changed_or_untracked_rust_inputs_refuse_qualified_products { |ctx|
  let root = checkout(ctx, "rust-changed")?
  let built = fp"{root.parent()}/built"
  let _ = util_linux.qualify_runtime(root, built)?
  fp"{root}/src/lib.rs".write("fn b() {}\n")
  assert "changed Rust inputs" in refusal(util_linux.protected_products(root))
  assert "changed Rust inputs" in refusal(util_linux.qualify_runtime(root, built))
  git(root, ["checkout", "--", "src/lib.rs"])
  fp"{root}/src/new.rs".write("fn c() {}\n")
  assert "changed Rust inputs" in refusal(util_linux.protected_products(root))
}

test test_a_new_rust_commit_requires_new_products { |ctx|
  let root = checkout(ctx, "rust-commit")?
  let _ = util_linux.qualify_runtime(root, fp"{root.parent()}/built")?
  fp"{root}/src/lib.rs".write("fn b() {}\n")
  git(root, ["add", "-A"])
  git(root, ["commit", "-q", "-m", "rust again"])
  assert "no qualified runtime products" in refusal(util_linux.protected_products(root))
}

test test_changed_product_or_receipt_cannot_qualify { |ctx|
  let root = checkout(ctx, "receipt-changed")?
  let _ = util_linux.qualify_runtime(root, fp"{root.parent()}/built")?
  let qualified = destination(root)?
  let receipt_path = fp"{qualified}/receipt.json"
  let receipt = receipt_path.read_text()?
  let source = rust_source(root)?
  fp"{qualified}/xsh".write("changed\n")
  assert refusal(util_linux.protected_products(root)) == "qualified product changed: xsh"
  let digest = util_linux.runtime_receipt(qualified, source)?.get("xsh") ?? ""
  for changed in [
    receipt.replace(source, with: "0000000000000000000000000000000000000000"),
    f"{{\"products\": {{\"xsh\": \"{digest}\"}}, \"schema\": 1, \"source\": \"{source}\"}}",
    receipt.replace("\"schema\": 1", with: "\"schema\": true"),
    receipt.replace("\"schema\": 1", with: "\"schema\": 1, \"extra\": 1"),
    "[]",
  ] {
    receipt_path.write(changed)
    assert "does not qualify" in refusal(util_linux.protected_products(root)), changed
  }

  receipt_path.remove()
  assert "no qualified runtime products" in refusal(util_linux.protected_products(root))
}

test test_qualification_refuses_unsafe_products_and_replacement { |ctx|
  let root = checkout(ctx, "unsafe-products")?
  let built = fp"{root.parent()}/built"
  let qualified = destination(root)?
  fp"{built}/xsht".remove()
  fp"{built}/xsht".symlink(to: fp"{built}/xsh")
  assert "regular executable" in refusal(util_linux.qualify_runtime(root, built))
  assert ! qualified.exists()?
  fp"{built}/xsht".remove()
  fp"{built}/xsht".write("xsht product\n", mode: 0o644)
  assert "regular executable" in refusal(util_linux.qualify_runtime(root, built))
  fp"{built}/xsht".chmod(0o755)
  let _ = util_linux.qualify_runtime(root, built)?
  fp"{built}/xsh".write("rebuilt\n")
  assert "already qualifies other products" in refusal(util_linux.qualify_runtime(root, built))
  assert "must be a non-symlink directory" in refusal(util_linux.qualify_runtime(root, fp"{built}/missing"))
}

test test_an_existing_product_directory_is_qualified_in_place { |ctx|
  let root = checkout(ctx, "in-place")?
  let built = fp"{root.parent()}/built"
  let qualified = destination(root)?
  qualified.parent().mkdir()
  qualified.mkdir()
  for product in util_linux.RUNTIME_PRODUCTS {
    fp"{qualified}/{product}".write(fp"{built}/{product}".read_bytes()?, mode: 0o755)
  }

  assert "exists without a receipt" in refusal(util_linux.qualify_runtime(root, built))
  assert util_linux.qualify_runtime(root, qualified)? == qualified
  assert util_linux.protected_products(root)? == qualified
}

test test_unknown_command_is_rejected {
  let unknown = parity(commands: "lslocks,missing")
  assert refusal(util_linux.selected_commands(unknown)) == "commands are outside the cohort: missing"
}

test test_empty_and_repeated_commands_are_rejected {
  for listed in ["", "lslocks,", ",lslocks"] {
    let empty = parity(commands: listed)
    assert refusal(util_linux.selected_commands(empty)) == "commands must name a nonempty subset of the cohort", listed
  }

  let repeated = parity(commands: "lslocks,lslocks")
  assert refusal(util_linux.selected_commands(repeated)) == "commands must be distinct"
  let all = parity(all: true)
  assert util_linux.selected_commands(all)? == util_linux.COHORT
}

test test_case_cannot_select_multiple_commands {
  let two = parity(commands: "lslocks,namei", case: "test_x")
  assert refusal(util_linux.selected_commands(two)) == "a case selector requires one command"
  let all = parity(all: true, case: "test_x")
  assert refusal(util_linux.selected_commands(all)) == "a case selector requires one command"
}

test test_positive_boundaries_are_real_declared_selectors { |ctx|
  for command in util_linux.COHORT {
    let names = util_linux.case_names(ctx.core_dir.parent(), command)?
    let boundary = util_linux.POSITIVE_BOUNDARIES.get(command) ?? ""
    assert boundary in names, command
  }
}

test test_unknown_and_empty_cases_are_rejected {
  let names = ["test_a", "test_b"]
  let unknown = parity(command: "lslocks", case: "test_missing")
  assert refusal(util_linux.selected_case(unknown, "lslocks", names)) == "selector matched no behavior: lslocks::test_missing"
  let empty = parity(command: "lslocks", case: "")
  assert refusal(util_linux.selected_case(empty, "lslocks", names)) == "selector matched no behavior: lslocks::"
  let prefixed = parity(command: "lslocks", case: "core/tests/test-lslocks.xsh::test_b")
  assert util_linux.selected_case(prefixed, "lslocks", names)? == "test_b"
  assert util_linux.selected_case(parity(), "lslocks", names)? == null
}

test test_declared_tests_follow_file_order {
  let text = "test test_b { |ctx|\n}\n# test test_comment {\ntest test_a {\n}\n  test test_indented {\n"
  assert util_linux.declared_tests(text) == ["test_b", "test_a"]
}

test test_matching_count_and_actual_selector_are_required {
  let selector = util_linux.case_selector("lslocks", "test_a")
  assert util_linux.parse_native_group("lslocks", ["test_a"], single(selector))? == ["test_a"]
  let other = single(util_linux.case_selector("lslocks", "test_b"))
  assert "unselected behavior" in refusal(util_linux.parse_native_group("lslocks", ["test_a"], other))
}

test test_summary_count_is_anchored_not_a_substring {
  let selector = util_linux.case_selector("lslocks", "test_a")
  let output = bytes.from_text(
    f"running 11 tests\n{selector} ... ok 1ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\n",
  )
  assert "unexpected test count" in refusal(util_linux.parse_native_group("lslocks", ["test_a"], output))
}

test test_zero_selected_tests_cannot_pass {
  let output = b"running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 skipped\n"
  assert refusal(util_linux.parse_native_suite("lslocks", [], output)) == "selector matched no behavior: lslocks"
  assert "unexpected test count" in refusal(util_linux.parse_native_group("lslocks", ["test_a"], output))
}

test test_overselected_native_count_cannot_pass {
  let a = util_linux.case_selector("lslocks", "test_a")
  let output = bytes.from_text(
    f"running 2 tests\n{a} ... ok 1ms\n{a} ... ok 1ms\ntest result: ok. 2 passed; 0 failed; 0 skipped\n",
  )
  assert "unexpected test count" in refusal(util_linux.parse_native_group("lslocks", ["test_a"], output))
}

test test_unaccounted_skip_cannot_pass {
  let a = util_linux.case_selector("lslocks", "test_a")
  let output = bytes.from_text(
    f"running 1 tests\n{a} ... skipped: no device 1ms\ntest result: ok. 0 passed; 0 failed; 1 skipped\n",
  )
  assert refusal(util_linux.parse_native_group("lslocks", ["test_a"], output)) == f"native runner skipped a mandatory behavior for lslocks: (('{a}', 'no device'),)"
  let silent = bytes.from_text(
    f"running 1 tests\n{a} ... skipped:   1ms\ntest result: ok. 0 passed; 0 failed; 1 skipped\n",
  )
  assert "omitted its reason" in refusal(util_linux.parse_native_group("lslocks", ["test_a"], silent))
}

test test_missing_or_duplicated_selector_output_cannot_pass {
  let a = util_linux.case_selector("lslocks", "test_a")
  let b = util_linux.case_selector("lslocks", "test_b")
  let missing = bytes.from_text(f"running 2 tests\n{a} ... ok 1ms\ntest result: ok. 2 passed; 0 failed; 0 skipped\n")
  assert "exactly once" in refusal(util_linux.parse_native_group("lslocks", ["test_a", "test_b"], missing))
  let duplicated = bytes.from_text(
    f"running 2 tests\n{a} ... ok 1ms\n{a} ... ok 1ms\ntest result: ok. 2 passed; 0 failed; 0 skipped\n",
  )
  assert "exactly once" in refusal(util_linux.parse_native_group("lslocks", ["test_a", "test_b"], duplicated))
  let both = bytes.from_text(
    f"running 2 tests\n{b} ... ok 1ms\n{a} ... ok 1ms\ntest result: ok. 2 passed; 0 failed; 0 skipped\n",
  )
  assert util_linux.parse_native_group("lslocks", ["test_a", "test_b"], both)? == ["test_b", "test_a"]
  assert "duplicated" in refusal(util_linux.parse_native_group("lslocks", ["test_a", "test_a"], both))
}

test test_trailing_output_invalidates_final_summary {
  let a = util_linux.case_selector("lslocks", "test_a")
  let trailing = bytes.from_text(
    f"running 1 tests\n{a} ... ok 1ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\nlate\n",
  )
  assert "final result summary" in refusal(util_linux.parse_native_group("lslocks", ["test_a"], trailing))
}

test test_mutated_behavior_output_cannot_report_success {
  let a = util_linux.case_selector("lslocks", "test_a")
  for output in [
    f"running 1 tests\n{a} ... FAILED 1ms\ntest result: FAILED. 0 passed; 1 failed; 0 skipped\n",
    f"running 1 tests\n{a} ... FAILED 1ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\n",
    f"running 1 tests\n{a} ... ok 1ms\ntest result: ok. 0 passed; 1 failed; 0 skipped\n",
    f"running 1 tests\n{a} ... maybe\ntest result: ok. 1 passed; 0 failed; 0 skipped\n",
  ] {
    let message = refusal(util_linux.parse_native_group("lslocks", ["test_a"], bytes.from_text(output)))
    assert "did not pass every" in message or "malformed behavior result" in message, output
  }
}

test test_single_case_output_requires_one_exact_pass {
  assert util_linux.require_single_pass(wanted, single(wanted)) is Ok(_)
  let failed = bytes.from_text(
    f"running 1 tests\n{wanted} ... FAILED 1ms\ntest result: FAILED. 0 passed; 1 failed; 0 skipped\n",
  )
  assert util_linux.require_single_pass(wanted, failed) is Err(_)
  let doubled = bytes.from_text(
    f"running 1 tests\n{wanted} ... ok 1ms\n{wanted} ... ok 1ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\n",
  )
  assert util_linux.require_single_pass(wanted, doubled) is Err(_)
}

test test_group_budget_grows_with_its_case_count {
  assert util_linux.group_budget_seconds(1) == 120
  assert util_linux.group_budget_seconds(24) == 120
  assert util_linux.group_budget_seconds(25) == 125
  assert util_linux.group_budget_seconds(40) == 200
}

# The fake clock gives the nanosecond readings in the file that
# `UTIL_LINUX_TEST_CLOCK` names, one a call. The fake dispatch logs each
# selector and limit to the file `UTIL_LINUX_TEST_DISPATCH` names, and passes.
proc fake_clock() [fs, env, time, error] -> Result[Int, Error] {
  let clock = fp"{env.get("UTIL_LINUX_TEST_CLOCK") ?? ""}"
  let readings = clock.read_lines()?
  clock.write([f"{line}\n" for line in readings[1..]].join(""))
  Ok(readings[0] as Int)
}

proc fake_dispatch(
  rt: util_linux.Runtime,
  selector: Str,
  timeout_ms: Int,
) [fs, process, env, time, error, io] -> Result[Bytes, Error] {
  # The group passes its runtime through to each case.
  assert rt.image == image
  let log = fp"{env.get("UTIL_LINUX_TEST_DISPATCH") ?? ""}"
  let earlier = if log.exists() { log.read_text()? } else { "" }
  log.write(f"{earlier}{selector} {timeout_ms}\n")
  Ok(single(selector))
}

proc fake_group(
  ctx: TestContext,
  name: Str,
  names: List[Str],
  readings: List[Int],
) [fs, process, env, time, error, io] -> Result[Str, Error] {
  let base = test.temp_dir(ctx, name:)?
  let clock = fp"{base}/clock"
  let log = fp"{base}/dispatch"
  clock.write([f"{reading}\n" for reading in readings].join(""))
  let rt = util_linux.Runtime(root: base, image:, docker: "docker", lease: null, poll_ms: 0)
  var outcome = "accepted"
  env ({UTIL_LINUX_TEST_CLOCK: f"{clock}", UTIL_LINUX_TEST_DISPATCH: f"{log}"}) {
    match util_linux.run_group(rt, "lslocks", names, clock: fake_clock, dispatch: fake_dispatch) {
      Ok(passed) => assert passed == names
      Err(failure) => outcome = failure.message
    }
  }
  let dispatched = if log.exists() { log.read_text()? } else { "" }
  Ok(f"{outcome}\n{dispatched}")
}

test test_group_dispatches_each_actual_case_in_a_fresh_private_context { |ctx|
  let result = fake_group(ctx, "group-each", ["test_a", "test_b"], [0, 0, second, 2 * second])?
  assert result == "accepted\ncore/tests/test-lslocks.xsh::test_a 30000\ncore/tests/test-lslocks.xsh::test_b 30000\n", result
}

test test_group_limits_a_case_to_the_remaining_budget { |ctx|
  let result = fake_group(ctx, "group-remaining", ["test_a", "test_b"], [0, 0, 110 * second, 111 * second])?
  assert result == "accepted\ncore/tests/test-lslocks.xsh::test_a 30000\ncore/tests/test-lslocks.xsh::test_b 10000\n", result
}

test test_large_group_rejects_time_past_its_scaled_budget { |ctx|
  let names = [f"test_{index}" for index in range(25)]
  let readings = [0, @[0 for _ in range(25)], 126 * second]
  let result = fake_group(ctx, "group-scaled", names, readings)?
  assert result.starts_with("private native acceptance exceeded 125s: lslocks\n"), result
}

test test_group_rejects_a_case_that_finishes_past_the_budget { |ctx|
  let result = fake_group(ctx, "group-late", ["test_a"], [0, 0, 121 * second])?
  assert result == "private native acceptance exceeded 120s: lslocks\ncore/tests/test-lslocks.xsh::test_a 30000\n", result
}

test test_group_stops_dispatching_at_the_aggregate_budget { |ctx|
  let result = fake_group(ctx, "group-stop", ["test_a", "test_b"], [0, 0, 120 * second])?
  assert result == "private native acceptance exceeded 120s: lslocks\ncore/tests/test-lslocks.xsh::test_a 30000\n", result
}

test test_command_line_follows_the_python_adapter {
  let parsed = util_linux.parse_request(
    ["parity", "--command=lslocks", "--case", "test_a", "--require-positive-boundaries"],
  )?
  assert parsed.command == "lslocks" and parsed.case == "test_a" and parsed.require_positive_boundaries
  let source = util_linux.parse_request(["source", "core/a.xsh", "--check", "dev/b.xsh"])?
  assert source.paths == ["core/a.xsh", "dev/b.xsh"]
  let cases = [
    {
      argv: [
        "parity",
        "--all",
        "--command",
        "lslocks",
      ],
      report: f"{util_linux.usage("parity")}\ncheck.xsh parity: error: argument --command: not allowed with argument --all\n",
    },
    {
      argv: [
        "parity",
      ],
      report: f"{util_linux.usage("parity")}\ncheck.xsh parity: error: one of the arguments --command --commands --all is required\n",
    },
    {
      argv: [
        "parity",
        "--command",
        "ls",
      ],
      report: f"{util_linux.usage("parity")}\ncheck.xsh parity: error: argument --command: invalid choice: 'ls' (choose from 'lslocks', 'lsipc', 'lsmem', 'mountpoint', 'namei')\n",
    },
    {
      argv: [
        "inventory",
      ],
      report: "usage: check.xsh inventory [-h] --check\ncheck.xsh inventory: error: the following arguments are required: --check\n",
    },
    {
      argv: [
        "source",
        "--check",
      ],
      report: "usage: check.xsh source [-h] --check paths [paths ...]\ncheck.xsh source: error: the following arguments are required: paths\n",
    },
    {
      argv: [
        "qualify-runtime",
        "--products",
      ],
      report: "usage: check.xsh qualify-runtime [-h] --products PRODUCTS\ncheck.xsh qualify-runtime: error: argument --products: expected one argument\n",
    },
    {
      argv: [
        "harness",
        "--self-test",
        "--extra",
      ],
      report: "usage: check.xsh [-h] {inventory,harness,qualify-runtime,source,parity} ...\ncheck.xsh: error: unrecognized arguments: --extra\n",
    },
    {
      argv: [
        "close",
        "--check",
      ],
      report: "usage: check.xsh [-h] {inventory,harness,qualify-runtime,source,parity} ...\ncheck.xsh: error: argument mode: invalid choice: 'close' (choose from 'inventory', 'harness', 'qualify-runtime', 'source', 'parity')\n",
    },
  ]
  for case in cases {
    match util_linux.parse_request(case.argv) {
      Ok(_) => test.fail(f"accepted {case.argv.join(" ")}")
      Err(refused) => assert util_linux.usage_report(refused) == case.report, util_linux.usage_report(refused)
    }
  }
}

test test_check_entry_reports_usage_errors_with_status_two { |ctx|
  let entry = fp"{ctx.core_dir.parent()}/dev/util-linux/check.xsh"
  let done = run.capture --bytes $ctx.xsh_bin $entry -- parity --all --commands lslocks
  assert done.status.shell_code()? == 2
  assert done.stderr.utf8()?.ends_with(
    "check.xsh parity: error: argument --commands: not allowed with argument --all\n",
  )
}

# A checkout that holds its own `.git` directory.
proc lease_root(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/.git".mkdir()
  Ok(root)
}

proc lease_refusal(root: Path) [fs, error] -> Str {
  match leases.native_lease(root) {
    Ok(_) => "granted"
    Err(leases.LeaseError.Busy {message}) => f"busy: {message}"
    Err(failure) => failure.message
  }
}

test test_fresh_root_creates_lease_files { |ctx|
  let root = lease_root(ctx, "lease-fresh")?
  let held = leases.native_lease(root)?
  assert held.native == fp"{root}/{leases.LEASE_DIRECTORY}/native-suite.lock"
  for name in leases.LEASE_NAMES {
    let info = fs.stat(fp"{root}/{leases.LEASE_DIRECTORY}/{name}")?
    assert info.kind == "file" and info.size == 0 and info.mode % 512 == 0o600, name
  }
}

test test_second_native_holder_is_busy { |ctx|
  let root = lease_root(ctx, "lease-busy")?
  let held = leases.native_lease(root)?
  assert lease_refusal(root) == "busy: lease busy: native-suite.lock"
  assert held.performance.shared and ! held.suite.shared
}

test test_ordinary_worker_cannot_enter_exclusive_measurement { |ctx|
  let root = lease_root(ctx, "lease-measurement")?
  let infra = leases.ensure_lease_files(root)?
  let measurement = leases.acquire(fp"{infra}/final-performance.lock", false)?
  assert lease_refusal(root) == "busy: lease busy: final-performance.lock"
  match leases.acquire(fp"{infra}/final-performance.lock", false) {
    Ok(_) => test.fail("a second measurement entered")
    Err(failure) => assert failure.message == "lease busy: final-performance.lock"
  }

  assert [measurement].len() == 1
}

test test_measurement_cannot_enter_ordinary_worker { |ctx|
  let root = lease_root(ctx, "lease-ordinary")?
  let held = leases.native_lease(root)?
  let infra = fp"{root}/{leases.LEASE_DIRECTORY}"
  match leases.acquire(fp"{infra}/final-performance.lock", false) {
    Ok(_) => test.fail("measurement entered during an ordinary worker")
    Err(failure) => assert failure.message == "lease busy: final-performance.lock"
  }

  assert held.performance.shared and ! held.suite.shared
}

test test_symlinked_lease_file_is_rejected { |ctx|
  let root = lease_root(ctx, "lease-symlink")?
  let infra = leases.ensure_lease_files(root)?
  let native = fp"{infra}/native-suite.lock"
  native.remove()
  native.symlink(to: fp"{infra}/cargo.lock")
  assert lease_refusal(root) == f"shared lease file is unreachable: {native}: not a regular file"
  match leases.acquire(native, false) {
    Ok(_) => test.fail("a symlinked lease was granted")
    Err(failure) => assert failure.message == f"unsafe lease path: {native}"
  }
}

test test_unreachable_lease_directory_fails_loudly { |ctx|
  let root = lease_root(ctx, "lease-unreachable")?
  fp"{root}/.work".mkdir()
  fp"{root}/.work/consolidation".write("not a directory\n")
  let message = lease_refusal(root)
  assert message.starts_with(f"shared lease directory is unreachable: {root}/{leases.LEASE_DIRECTORY}"), message
}

test test_unresolved_cleanup_prevents_dispatch { |ctx|
  let root = lease_root(ctx, "lease-unresolved")?
  let infra = leases.ensure_lease_files(root)?
  fp"{infra}/native-suite.lock".write("cleanup-unresolved: util-linux earlier\n")
  assert lease_refusal(root) == f"owned cleanup remains unresolved: {infra}/native-suite.lock"
}

test test_dangling_cleanup_marker_prevents_dispatch { |ctx|
  let root = lease_root(ctx, "lease-dangling")?
  let infra = leases.ensure_lease_files(root)?
  fp"{infra}/final-performance.cleanup-unresolved".symlink(to: fp"{infra}/missing")
  assert lease_refusal(root) == f"owned cleanup marker exists: {infra}/final-performance.lock"
}

test test_quarantine_preserves_lease_inode_and_blocks_next_worker { |ctx|
  let root = lease_root(ctx, "lease-quarantine")?
  let native = fp"{root}/{leases.LEASE_DIRECTORY}/native-suite.lock"
  let before = {
    let held = leases.native_lease(root)?
    let inode = fs.stat(native)?.ino
    assert fs.lock_identity(held.suite)?.ino == inode
    leases.mark_cleanup_unresolved(held, "container=x")
    assert fs.lock_identity(held.suite)?.ino == inode
    assert fs.lock(native, nonblocking: true) is Err(is WouldBlock)
    assert fs.lock(held.performance.path, nonblocking: true) is Err(is WouldBlock)
    inode
  }
  assert fs.stat(native)?.ino == before
  assert native.read_text()? == "cleanup-unresolved: util-linux container=x\n"
  let marker = leases.marker_path(native)
  assert marker.read_text()? == "cleanup-unresolved: util-linux container=x\n"
  assert fs.stat(marker)?.mode % 512 == 0o600
  assert lease_refusal(root) == f"owned cleanup remains unresolved: {native}"
  native.write("")
  assert lease_refusal(root) == f"owned cleanup marker exists: {native}"
  marker.remove()
  assert lease_refusal(root) == "granted"
}

test test_worktree_resolves_original_repository { |ctx|
  let base = test.temp_dir(ctx, name: "lease-worktree")?
  let main = fp"{base}/main"
  run git init -q $main
  fp"{main}/file".write("x\n")
  git(main, ["add", "file"])
  git(main, ["commit", "-q", "-m", "fixture"])
  let linked = fp"{base}/linked"
  git(main, ["worktree", "add", "-q", f"{linked}"])
  assert leases.original_root(linked)? == main.resolve()?
  assert leases.original_root(main)? == main.resolve()?
  let held = leases.native_lease(linked)?
  assert held.native == fp"{main.resolve()?}/{leases.LEASE_DIRECTORY}/native-suite.lock"
}
