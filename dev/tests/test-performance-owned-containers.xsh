use performance.owned_containers as owned

# Native tests for dev/performance/owned_containers.xsh. The Python module had
# no direct tests; test_check.py, test_focused.py and test_core_cases.py patch
# it. These tests run the real thing: Docker containers of the pinned test
# image (skipped when Docker or the image is unavailable), real process
# groups, and real signals in a child xsh.

proc pinned_image() [fs, process, error] -> Result[Str?, Error] {
  let lock = fp"{fs.cwd()?}/dev/images.lock"
  return Ok(null) unless lock.exists() and process.which("docker") is Ok(_)
  let image = lock.read_lines()?[0].trim()
  let found = try run.capture --text --timeout=10s docker image inspect --format "{{.Id}}" $image
  guard let inspected = found else { return Ok(null) }
  return Ok(null) unless (inspected.status.exit_code() ?? -1) == 0
  Ok(image)
}

proc docker_text(argv: List[Str]) [process, error] -> Result[Str, Error] {
  let done = run.capture --text --timeout=60s docker @argv
  Ok(done.stdout.trim())
}

proc start_owned(
  image: Str,
  cidfile: Path,
  owner: Str,
  stage: Str,
  extra: List[Str] = [],
) [process, error] -> Result[Str, Error] {
  let argv = owned.owned_docker_command(
    ["docker", "run", "--detach", @extra, image, "sleep", "300"],
    cidfile,
    owner,
    stage,
  )?
  docker_text(argv[1..])
}

proc is_gone(container_id: Str) [process, error] -> Bool {
  let inspected = run.capture --text --timeout=10s docker inspect $container_id
  (inspected.status.exit_code() ?? -1) != 0
}

pure codes(result: Map[Any]) -> List[Any] {
  let commands = if let Ok(found) = result["commands"].require(List[Map[Any]]) { found } else { [] }
  [entry["exit_code"] for entry in commands]
}

test test_owned_docker_command_adds_cidfile_and_both_labels {
  let argv = owned.owned_docker_command(["docker", "run", "--rm", "image", "true"], p"/tmp/x.cid", "owner-a", "stage-b")?
  assert argv == [
    "docker",
    "run",
    "--cidfile",
    "/tmp/x.cid",
    "--label",
    "org.xsh.final-performance.owner=owner-a",
    "--label",
    "org.xsh.final-performance.stage=stage-b",
    "--rm",
    "image",
    "true",
  ]
  for refused in [["docker", "build", "."], ["podman", "run", "image"], ["docker"]] {
    match owned.owned_docker_command(refused, p"/tmp/x.cid", "owner", "stage") {
      Ok(_) => test.fail(f"{refused.join(" ")} was accepted")
      Err(failure) => assert failure.message == "owned container command must start with docker run"
    }
  }

  assert owned.OWNER_LABEL == "org.xsh.final-performance.owner"
  assert owned.STAGE_LABEL == "org.xsh.final-performance.stage"
  assert owned.CLEANUP_TIMEOUT_SECONDS == 5 and owned.CLEANUP_STOP_GRACE_SECONDS == 3
  assert owned.BUILD_OUTPUT_STOP_GRACE_SECONDS == 60
}

test test_negative_stop_grace_is_refused { |ctx|
  match owned.cleanup_cidfile_container(fp"{ctx.temp_root}/none.cid", "owner", "stage", stop_grace_seconds: -1) {
    Ok(_) => test.fail("a negative grace was accepted")
    Err(failure) => assert "nonnegative" in failure.message
  }
}

test test_real_container_is_labelled_listed_refused_and_removed { |ctx|
  guard let image = pinned_image()? else { return }
  let owner = f"xsh-native-test-{process.current_pid()?}"
  let cidfile = fp"{ctx.temp_root}/owned.cid"
  let container_id = start_owned(image, cidfile, owner, "adapter")?
  defer {
    let _ = try run.capture --text --timeout=30s docker rm --force $container_id
  }

  assert cidfile.read_text()?.trim() == container_id
  let listed = docker_text(["ps", "--all", "--quiet", "--no-trunc", "--filter", f"label={owned.OWNER_LABEL}={owner}"])?
  assert listed == container_id
  let labels = json.decode(docker_text(["inspect", "--format", r"{{json .Config.Labels}}", container_id])?)?.require(Map[Any])?
  assert labels[owned.OWNER_LABEL] == owner and labels[owned.STAGE_LABEL] == "adapter"

  # The cidfile names the container, but its stage label does not match: it
  # is left running and the cleanup stays unresolved.
  let refused = owned.cleanup_cidfile_container(cidfile, owner, "other-stage", stop_grace_seconds: 0)?
  assert refused["resolved"] == false
  assert refused["container_ids"] == [container_id]
  assert refused["cleaned_container_ids"].require(List[Any])?.is_empty()
  assert ! is_gone(container_id)

  let cleaned = owned.cleanup_cidfile_container(cidfile, owner, "adapter", stop_grace_seconds: 0)?
  assert cleaned["resolved"] == true, json.encode(cleaned)?
  assert cleaned["container_ids"] == [container_id]
  assert cleaned["cleaned_container_ids"] == [container_id]
  assert cleaned["cidfile"] == cidfile.display()
  let commands = cleaned["commands"].require(List[Map[Any]])?
  assert [entry["command"].require(List[Str])?[1] for entry in commands] == ["ps", "inspect", "stop", "rm", "inspect"]
  assert commands[-1]["absent"] == true
  assert is_gone(container_id)

  # Nothing is left to clean: resolved, with nothing removed.
  let again = owned.cleanup_cidfile_container(cidfile, owner, "adapter")?
  assert again["resolved"] == true and again["cleaned_container_ids"].require(List[Any])?.is_empty()
}

test test_unreadable_or_invalid_cidfile_is_unresolved { |ctx|
  guard pinned_image()? != null else { return }
  let invalid = fp"{ctx.temp_root}/invalid.cid"
  invalid.write("not-a-container-id\n")
  let result = owned.cleanup_cidfile_container(invalid, "xsh-native-test-nobody", "none")?
  assert result["resolved"] == false
  assert result["container_ids"].require(List[Any])?.is_empty()
  let exits = codes(result)
  assert exits.len() == 1 and exits[0] == 0

  let missing = owned.cleanup_cidfile_container(fp"{ctx.temp_root}/missing.cid", "xsh-native-test-nobody", "none")?
  assert missing["resolved"] == true and missing["container_ids"].require(List[Any])?.is_empty()
}

test test_mount_cleanup_removes_only_the_owned_mounts { |ctx|
  guard let image = pinned_image()? else { return }
  let image_id = docker_text(["image", "inspect", "--format", r"{{.Id}}", image])?
  let scratch = fp"{ctx.temp_root}/scratch"
  let output = fp"{ctx.temp_root}/output"
  let elsewhere = fp"{ctx.temp_root}/elsewhere"
  for directory in [scratch, output, elsewhere] { directory.mkdir() }
  let owner = f"xsh-native-test-mount-{process.current_pid()?}"
  let mounts = ["--volume", f"{scratch}:/scratch", "--volume", f"{output}:/results"]
  let owned_id = start_owned(image, fp"{ctx.temp_root}/a.cid", owner, "mount", extra: mounts)?
  let other = ["--volume", f"{elsewhere}:/scratch", "--volume", f"{output}:/results"]
  let other_id = start_owned(image, fp"{ctx.temp_root}/b.cid", owner, "mount", extra: other)?
  defer {
    let _ = try run.capture --text --timeout=30s docker rm --force $owned_id $other_id
  }

  let result = owned.cleanup_mount_container(scratch, output, image_id)?
  assert result["resolved"] == true, json.encode(result)?
  assert result["container_ids"] == [owned_id[..12]]
  assert result["ownership_mounts"] == {scratch: scratch.display(), output: output.display()}
  assert is_gone(owned_id)
  assert ! is_gone(other_id)
}

test test_process_group_termination_records_its_signals {
  let child = spawn run sleep 30 ?
  let result = owned.terminate_process_group(child)?
  assert result["resolved"] == true
  let terminated: List[Map[Any]] = [{signal: "SIGTERM", process_group: child.pid}]
  assert result["commands"] == terminated

  # A group that ignores TERM is killed after the cleanup timeout.
  let stubborn = spawn run sh -c "trap '' TERM; sleep 30 & wait" ?
  time.sleep(200ms)
  let killed = owned.terminate_process_group(stubborn)?
  assert killed["resolved"] == true
  let leader = stubborn.pid
  let both: List[Map[Any]] = [{signal: "SIGTERM", process_group: leader}, {signal: "SIGKILL", process_group: leader}]
  assert killed["commands"] == both
}

proc never_cleanup() [fs, process, time, error] -> Result[Map[Any], Error] {
  fail "cleanup must not run"
}

test test_ordinary_end_returns_the_child_status {
  let child = spawn run sh -c "exit 3" ?
  let status = owned.wait_for_owned_process(child, never_cleanup)?
  assert status.shell_code()? == 3
}

# Signals are captured once per process and the capture cannot be removed,
# so each signal case runs in its own xsh.
proc expect_signal(ctx: TestContext, body: Str, stdout: List[Str]) [fs, process, env, time, error, io] {
  let source = r"""use performance.owned_containers as owned
proc cleanup() [fs, process, time, error] -> Result[Map[Any], Error] {
  print "cleanup ran"
  Ok({resolved: true})
}
""" + body
  let _ = test.expect(ctx, source, status: 0, stdout:, env: {XSH_MODULE_PATH: fp"{fs.cwd()?}/dev"})?
}

test test_signal_while_waiting_cleans_up_and_interrupts { |ctx|
  let body = r"""assert owned.install_signal_handlers()? == []
let child = spawn run sleep 30 ?
process.kill(process.current_pid()?, signal: "TERM")?
match owned.wait_for_owned_process(child, cleanup) {
  Ok(_) => print "finished"
  Err(failure) => {
    match failure {
      owned.OwnedError.InterruptedRun {message: message, signum: signum, cleanup: result} => {
        let process_result = result["process"].require(Map[Any])?
        print f"{message} {signum} {result["resolved"].require(Bool)?} {process_result["resolved"].require(Bool)?}"
      }
      else => print f"other {failure.message}"
    }
  }
}
assert owned.pending_signal()? == null
"""
  expect_signal(ctx, body, ["cleanup ran", "SIGTERM 15 true true"])
}

test test_pending_signal_is_reported_before_anything_runs { |ctx|
  let body = r"""assert owned.pending_signal()? == null
process.kill(process.current_pid()?, signal: "INT")?
time.sleep(50ms)
if let pending = owned.pending_signal()? {
  match pending {
    owned.OwnedError.SignalReceived {message: message, signum: signum} => print f"{message} {signum}"
    else => print "other"
  }
}
assert owned.pending_signal()? == null
"""
  expect_signal(ctx, body, ["SIGINT 2"])
}

test test_signal_during_cleanup_is_discarded { |ctx|
  let body = r"""proc noisy() [fs, process, time, error] -> Result[Map[Any], Error] {
  process.kill(process.current_pid()?, signal: "TERM")?
  time.sleep(50ms)
  Ok({resolved: false})
}
let _ = owned.install_signal_handlers()?
let child = spawn run sleep 30 ?
let result = owned.cleanup_container_process(child, noisy)?
print f"{result["resolved"].require(Bool)?} {json.encode(result["containers"])?}"
assert owned.pending_signal()? == null
"""
  expect_signal(ctx, body, ["false {\"resolved\":false}"])
}
