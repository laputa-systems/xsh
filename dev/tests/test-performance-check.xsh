use performance.check

# The Docker client stand-in. Its state lives in files under `$state`: `log`
# records each call, and the presence of a file changes what it does:
# `sticky` keeps the container after `rm`, `foreign` gives it another owner,
# `ps-fails` fails the label query, `no-container` writes no cidfile,
# `lock-scratch` leaves an undeletable directory in the run's scratch
# directory, and `run-stdout`, `run-stderr`, `run-sleep` and `run-status`
# shape the run.
const FAKE_DOCKER = r"""id=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
echo "$*" >> "$state/log"
command="$1"
shift
case "$command" in
run)
  while [ "$#" -gt 0 ]; do
    case "$1" in
    --cidfile) cidfile="$2"; shift 2 ;;
    --label) printf '%s\n' "$2" >> "$state/labels"; shift 2 ;;
    *) shift ;;
    esac
  done
  [ -e "$state/no-container" ] || : > "$state/present"
  [ -e "$state/no-container" ] || printf '%s' "$id" > "$cidfile"
  if [ -e "$state/lock-scratch" ]; then
    mkdir "$(dirname "$cidfile")/locked" && : > "$(dirname "$cidfile")/locked/file"
    chattr +i "$(dirname "$cidfile")/locked" 2>/dev/null || chmod 500 "$(dirname "$cidfile")/locked"
  fi
  [ -e "$state/run-stdout" ] && cat "$state/run-stdout"
  [ -e "$state/run-stderr" ] && cat "$state/run-stderr" >&2
  if [ -e "$state/run-sleep" ]; then
    trap 'echo terminated >> "$state/log"; exit 143' TERM
    sleep "$(cat "$state/run-sleep")" &
    : > "$state/run-ready"
    wait $!
  fi
  exit "$(cat "$state/run-status" 2>/dev/null || echo 0)"
  ;;
ps)
  [ -e "$state/ps-fails" ] && { echo "Cannot connect to the Docker daemon" >&2; exit 1; }
  [ -e "$state/present" ] && echo "$id"
  exit 0
  ;;
inspect)
  if [ -e "$state/present" ]; then
    owner=$(sed -n 's/^org.xsh.final-performance.owner=//p' "$state/labels" | head -n 1)
    [ -e "$state/foreign" ] && owner=someone-else
    stage=$(sed -n 's/^org.xsh.final-performance.stage=//p' "$state/labels" | head -n 1)
    printf '[{"Id": "%s", "Config": {"Labels": {"org.xsh.final-performance.owner": "%s", "org.xsh.final-performance.stage": "%s"}}}]\n' "$1" "$owner" "$stage"
    exit 0
  fi
  echo "Error: No such object: $1" >&2
  exit 1
  ;;
stop) echo "$3"; exit 0 ;;
rm)
  [ -e "$state/sticky" ] || rm -f "$state/present"
  echo "$2"
  exit 0
  ;;
esac
echo "unexpected docker command: $command" >&2
exit 2
"""

const ID = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"

# The calls that a verified cleanup of the run's container makes, after `run`.
const CLEANUP_CALLS = ["ps", "inspect", "stop", "rm", "inspect"]

type Fake = {docker: Str, state: Path, scratch: Path}

# A fake client with the state files `flags` and its own scratch directory.
proc fake_client(ctx: TestContext, flags: Map[Str] = {}) [fs, error] -> Result[Fake, Error] {
  let state = fp"{ctx.temp_root}/state"
  let scratch = fp"{ctx.temp_root}/scratch"
  state.mkdir()
  scratch.mkdir()
  for {key, value} in flags {
    fp"{state}/{key}".write(value)
  }

  let docker = fp"{ctx.temp_root}/bin/docker"
  docker.parent().mkdir()
  docker.write(f"#!/bin/sh\nstate='{state}'\n" + FAKE_DOCKER, mode: 0o755)
  Fake(docker: docker.display(), state:, scratch:)
}

# The first word of each call the client logged.
proc logged_calls(fake: Fake) [fs, error] -> Result[List[Str], Error] {
  let log = fp"{fake.state}/log"
  return Ok([]) unless log.exists()
  [line.split(" ")[0] for line in log.read_lines()?]
}

# The names under the run's scratch directory, with the owner replaced by
# `ADAPTER`.
proc scratch_names(fake: Fake) [fs, error] -> Result[List[Str], Error] {
  let names = collect {
    for entry in fake.scratch.glob("*")? {
      yield rx"^adapter-[0-9a-f]{8}$".replace(entry.name(), with: "ADAPTER")
      for inner in entry.glob("*")? {
        yield f"ADAPTER/{inner.name()}"
      }
    }
  }
  names |> sort
}

# Records the verification in the client's log, and fails when the state
# holds `callback-fails`.
proc verified() [fs, process, env, time, error] {
  let state = env.get("FAKE_STATE")? as Path
  let log = fp"{state}/log"
  log.write((log.read_text() ?? "") + "verified\n")
  fail "cleanup quarantine removal failed" when fp"{state}/callback-fails".exists()
  Ok()
}

# Fails as a container inspection that raised would, for the adapter stage
# that `checked_docker` cleans up.
proc failing_cleaner(
  docker: Str,
  cidfile: Path,
  owner: Str,
  stage: Str,
) [fs, process, env, time, error] -> Result[check.ContainerCleanup, Error] {
  fail "container inspection failed" when stage == "adapter"
  check.cleanup_cidfile_container(docker, cidfile, owner, stage)
}

# Runs `docker run img` through `fake`, with the verification callback unless
# `callback` is false.
proc run_fake(
  fake: Fake,
  timeout_seconds = 30,
  callback: Bool = true,
) [fs, process, env, time, error, io] -> Result[Result[check.DockerRun, Error], Error] {
  let overlay: Map[Str] = {FAKE_STATE: fake.state.display()}
  if callback {
    env (overlay) {
      check.checked_docker(
        ["docker", "run", "img"],
        fake.scratch,
        timeout_seconds,
        on_cleanup_verified: verified,
        docker: fake.docker,
      )
    }
  } else {
    env (overlay) { check.checked_docker(["docker", "run", "img"], fake.scratch, timeout_seconds, docker: fake.docker) }
  }
}

# Whether a directory can be made undeletable here, as `lock-scratch` makes
# it: `chattr +i` needs root and an ext-like file system, and `chmod 500`
# stops only a user without root.
proc can_lock(ctx: TestContext) [fs, process, error] -> Result[Bool, Error] {
  let probe = fp"{ctx.temp_root}/probe/locked"
  fp"{probe}/file".parent().mkdir()
  fp"{probe}/file".write("")
  let script = "chattr +i \"$1\" 2>/dev/null || chmod 500 \"$1\""
  run.capture --text sh -c $script sh $probe
  let removed = fp"{probe}/file".remove()
  unlock(probe.parent())
  removed is Err(_)
}

# Makes every directory that `lock-scratch` locked deletable again.
proc unlock(root: Path) [process, error] {
  let script = "find \"$1\" -name locked -type d -exec chattr -i {} + 2>/dev/null; find \"$1\" -name locked -type d -exec chmod 700 {} +"
  run.capture --text sh -c $script sh $root
}

test test_ensure_and_fields_name_the_label_and_the_sorted_fields [error] {
  assert check.ensure(true, "unused") is Ok(_)
  if let Err(check.CheckError.Failed {message}) = check.ensure(false, "broken") {
    assert message == "broken"
  } else {
    test.fail("ensure must fail with CheckError")
  }

  assert check.fields({a: 1, b: 2}, ["b", "a"], "row") is Ok(_)
  let cases: List[Any] = [{a: 1}, [1], {x: 1}]
  let wanted = [["b", "a"], ["a"], ["it's", "q\"", "c"]]
  for index in range(cases.len()) {
    let value = cases[index]
    let expected = wanted[index]
    if let Err(failure) = check.fields(value, expected, "row") {
      assert failure.message == f"row: expected fields {check.names_repr(expected)}"
    } else {
      test.fail(f"fields accepted case {index}")
    }
  }

  assert check.names_repr(["b", "a"]) == "['a', 'b']"
  assert check.names_repr(["it's", "q\"", "c"]) == "['c', \"it's\", 'q\"']"
}

test test_read_json_reports_a_repeated_field [fs, error] { |ctx|
  let plain = fp"{ctx.temp_root}/plain.json"
  plain.write("{\"b\": 1, \"a\": [1, 2]}")
  assert json.encode(check.read_json(plain)?)? == "{\"a\":[1,2],\"b\":1}"
  let repeated: Map[Str] = {
    a: "{\"a\": 1, \"a\": 2}",
    k: "{\"x\": {\"k\": 1, \"k\": 2}}",
    "we ird": "{\"we ird\": 1, \"we ird\": 2}",
  }
  for {key, value} in repeated {
    let document = value
    let file = fp"{ctx.temp_root}/repeated.json"
    file.write(document)
    if let Err(check.CheckError.Failed {message}) = check.read_json(file) {
      assert message == f"duplicate JSON field: {key}"
    } else {
      test.fail(f"read_json accepted {document}")
    }
  }
}

test test_read_json_keeps_python_numbers_and_error_text [fs, error] { |ctx|
  let file = fp"{ctx.temp_root}/numbers.json"
  # Integral floats stay floats; NaN and integers beyond 64 bits are accepted.
  file.write("[1.0, 1e2, 1.5]")
  let floats = check.read_json(file)?.require(List[Any])?
  assert floats[0] is Float and floats[1] is Float and floats[2] is Float
  file.write("[NaN]")
  assert check.read_json(file)?.require(List[Any])?[0] is Float
  file.write("12345678901234567890")
  # Python reads it as an arbitrary-precision int; it is not an error here either.
  let wide = check.read_json(file)?

  let texts = [
    ["{\"a\": 1,}", "Illegal trailing comma before end of object: line 1 column 8 (char 7)"],
    ["[1, 2", "Expecting ',' delimiter: line 1 column 6 (char 5)"],
    ["", "Expecting value: line 1 column 1 (char 0)"],
  ]
  for pair in texts {
    file.write(pair[0])
    match check.read_json(file) {
      Ok(_) => test.fail(f"read_json accepted {pair[0]}")
      Err(failure) => assert failure.message.ends_with(pair[1]), failure.message
    }
  }
}

test test_canonical_accepts_absolute_paths_without_parent_steps [error] {
  # As in Python, a path is shown as `PurePosixPath` normalizes it, which
  # agrees with `normpath` except for `..`.
  let accepted: Map[Str] = {
    "/a/b": "/a/b",
    "/": "/",
    "//a": "//a",
    "//": "//",
    "/a/.../b": "/a/.../b",
    "/a/./b": "/a/b",
    "/a//b": "/a/b",
    "/a/b/": "/a/b",
    "///a": "/a",
    "/.": "/",
  }
  for {key, value} in accepted {
    assert check.canonical(key)?.display() == value, key
  }

  if let Err(failure) = check.canonical("") {
    assert failure.message == "path must be explicit"
  } else {
    test.fail("an empty path was accepted")
  }

  let rejections: Map[Str] = {
    "/a/../b": "/a/../b",
    "/a/b/..": "/a/b/..",
    "/..": "/..",
    "a/b": "a/b",
    "./a": "a",
    "relative/../x": "relative/../x",
  }
  for {key, value} in rejections {
    if let Err(failure) = check.canonical(key) {
      assert failure.message == f"path must be absolute and contain no symlinks: {value}", key
    } else {
      test.fail(f"{key} was accepted")
    }
  }
}

test test_git_ignores_inherited_git_variables [fs, process, env, error] { |ctx|
  let repo = fp"{ctx.temp_root}/repo"
  repo.mkdir()
  run.capture --text git init -q $repo
  fp"{repo}/tracked".write("x")
  run.capture --text git -C $repo add tracked
  run.capture --text git -C $repo -c user.name=T -c "user.email=t@e.invalid" commit -qm m
  let head = check.git(repo, ["rev-parse", "HEAD"])?
  assert head.byte_len() == 40
  let polluted: Map[Str] = {
    GIT_DIR: fp"{ctx.temp_root}/missing".display(),
    GIT_INDEX_FILE: fp"{ctx.temp_root}/missing-index".display(),
    GIT_CONFIG_COUNT: "1",
    GIT_CONFIG_KEY_0: "core.abbrev",
    GIT_CONFIG_VALUE_0: "4",
  }
  env (polluted) {
    assert check.git(repo, ["rev-parse", "HEAD"])? == head
    assert check.git(repo, ["rev-parse", "--short", "HEAD"])?.byte_len() == 7
    assert check.git(repo, ["ls-files"])? == "tracked"
    assert check.git_output(repo, ["rev-parse", "HEAD"])?.utf8()? == head + "\n"
    let environment = check.git_environment()?
    assert "GIT_DIR" not in environment.keys()
    assert (environment.get("GIT_OPTIONAL_LOCKS") ?? b"") == b"0"
    assert (environment.get("GIT_NO_REPLACE_OBJECTS") ?? b"") == b"1"
    let arguments = check.git_env_arguments()?
    for name in polluted.keys() {
      assert name in arguments, name
    }
  }
  if let Err(check.GitError.Failed {message}) = check.git(repo, ["rev-parse", "no-such-revision"]) {
    assert "git rev-parse no-such-revision" in message, message
  } else {
    test.fail("a failing Git query must fail with GitError")
  }
}

test test_owned_digest_is_the_sha256_of_the_file [fs, error] { |ctx|
  let file = fp"{ctx.temp_root}/digest"
  file.write("abc")
  assert check.owned_digest(file)? == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
}

test test_owned_docker_command_labels_the_run_and_requires_docker_run [error] {
  let cidfile = p"/scratch/adapter-1/container.cid"
  assert check.owned_docker_command(["docker", "run", "--rm", "img"], cidfile, "adapter-1", "adapter")? == [
    "docker",
    "run",
    "--cidfile",
    "/scratch/adapter-1/container.cid",
    "--label",
    "org.xsh.final-performance.owner=adapter-1",
    "--label",
    "org.xsh.final-performance.stage=adapter",
    "--rm",
    "img",
  ]
  for command in [["docker"], ["docker", "build"], ["podman", "run"]] {
    if let Err(failure) = check.owned_docker_command(command, cidfile, "adapter-1", "adapter") {
      assert failure.message == "owned container command must start with docker run"
    } else {
      test.fail(f"{command.join(" ")} was accepted")
    }
  }
}

test test_operation_deadline_reaches_child_and_timeout_preserves_cleanup [fs, process, env, time, error, io] { |ctx|
  # Without a timeout the run returns the client's status and output, and a
  # verified cleanup removes the scratch directory before the callback.
  let done = fake_client(ctx, {"run-stdout": "output", "run-status": "17"})?
  let result = (run_fake(done)?)?
  assert result.status == 17
  assert result.stdout == b"output"
  assert result.stderr == b""
  assert logged_calls(done)? == ["run", @CLEANUP_CALLS, "verified"]
  assert scratch_names(done)? == []
  done.state.remove()
  done.scratch.remove()

  # A timeout stops the client's process group, cleans up and still runs the
  # callback, keeping the timeout as the failure.
  let late = fake_client(ctx, {"run-sleep": "30"})?
  if let Err(check.DockerRunError.Timeout {message, seconds, notes, cleanup_failure}) = run_fake(
    late,
    timeout_seconds: 1,
  )? {
    # Python's TimeoutExpired text: the client's whole argument list.
    assert message.starts_with("Command '['docker', 'run', '--cidfile', '"), message
    assert message.ends_with(
      "', '--label', 'org.xsh.final-performance.stage=adapter', 'img']' timed out after 1 seconds",
    ), message
    assert seconds == 1
    assert notes == []
    assert cleanup_failure == null
  } else {
    test.fail("the run must time out")
  }

  assert logged_calls(late)? == ["run", "terminated", @CLEANUP_CALLS, "verified"]
  assert scratch_names(late)? == []
  late.state.remove()
  late.scratch.remove()

  # With the container still present after the cleanup, the cidfile stays
  # and the timeout carries the unresolved cleanup.
  let stuck = fake_client(ctx, {"run-sleep": "30", sticky: ""})?
  if let Err(check.DockerRunError.Timeout {notes, cleanup_failure}) = run_fake(stuck, timeout_seconds: 1)? {
    assert notes.len() == 1
    assert notes[0].starts_with("cleanup unresolved; owned cidfile retained at "), notes[0]
    assert notes[0].ends_with("cleanup_error=None; resolution_error=None"), notes[0]
    guard let failure = cleanup_failure else { return test.fail("no cleanup failure") }
    assert failure.child_status == 143
    assert failure.stdout == null
    assert failure.stderr == null
    guard let cleanup = failure.cleanup else { return test.fail("no cleanup") }
    assert cleanup.resolved == false
    assert cleanup.process?.resolved == true
    assert cleanup.containers.container_ids == [ID]
    assert cleanup.containers.cleaned_container_ids == []
  } else {
    test.fail("the run must time out")
  }

  assert logged_calls(stuck)? == ["run", "terminated", @CLEANUP_CALLS]
  assert scratch_names(stuck)? == ["ADAPTER", "ADAPTER/container.cid"]
}

test test_quarantine_resolution_error_is_reported_without_replacing_primary_failure [fs, process, env, time, error, io] { |ctx|
  let fake = fake_client(ctx, {"run-sleep": "30", "callback-fails": ""})?
  if let Err(check.DockerRunError.Timeout {notes, cleanup_failure}) = run_fake(fake, timeout_seconds: 1)? {
    assert notes.len() == 1
    assert notes[0].starts_with(
      "failed to resolve cleanup quarantine after verified container cleanup; child_status=143 ",
    ), notes[0]
    assert "resolution_error='cleanup quarantine removal failed'" in notes[0], notes[0]
    guard let failure = cleanup_failure else { return test.fail("no cleanup failure") }
    assert failure.cleanup?.resolved == true
    assert failure.cleanup_error == null
    assert failure.resolution_error == "cleanup quarantine removal failed"
  } else {
    test.fail("the run must time out")
  }

  assert logged_calls(fake)? == ["run", "terminated", @CLEANUP_CALLS, "verified"]
  assert scratch_names(fake)? == []
}

test test_resolution_error_without_primary_is_a_cleanup_error [fs, process, env, time, error, io] { |ctx|
  let fake = fake_client(ctx, {"callback-fails": ""})?
  if let Err(check.DockerCleanupError.Failed {message, failure}) = run_fake(fake)? {
    assert message.starts_with(
      "container cleanup verified but cleanup quarantine resolution failed; child_status=0 stdout=b'' stderr=b''; ",
    ), message
    assert failure.child_status == 0
    assert failure.stdout == b""
    assert failure.resolution_error == "cleanup quarantine removal failed"
  } else {
    test.fail("the run must fail with DockerCleanupError")
  }

  assert scratch_names(fake)? == []
}

test test_unresolved_cleanup_errors_carry_observed_child_output [fs, process, env, time, error, io] { |ctx|
  let fake = fake_client(ctx, {"run-stdout": "child stdout", "run-stderr": "child stderr", "run-status": "7"})?
  let overlay: Map[Str] = {FAKE_STATE: fake.state.display()}
  let result = env (overlay) {
    check.checked_docker(
      ["docker", "run", "img"],
      fake.scratch,
      30,
      on_cleanup_verified: verified,
      docker: fake.docker,
      cleaner: failing_cleaner,
    )
  }?
  if let Err(check.DockerCleanupError.Failed {message, failure}) = result {
    assert message.starts_with(
      "owned container cleanup failed; child_status=7 stdout=b'child stdout' stderr=b'child stderr'; cleanup=None; ",
    ), message
    assert failure.child_status == 7
    assert failure.stdout == b"child stdout"
    assert failure.stderr == b"child stderr"
    assert failure.cleanup == null
    assert failure.cleanup_error == "container inspection failed"
    assert failure.resolution_error == null
  } else {
    test.fail("the run must fail with DockerCleanupError")
  }

  assert logged_calls(fake)? == ["run"]
  assert scratch_names(fake)? == ["ADAPTER", "ADAPTER/container.cid"]
}

test test_cleanup_error_after_a_timeout_keeps_the_timeout [fs, process, env, time, error, io] { |ctx|
  let fake = fake_client(ctx, {"run-sleep": "30"})?
  let result = check.checked_docker(
    ["docker", "run", "img"],
    fake.scratch,
    1,
    docker: fake.docker,
    cleaner: failing_cleaner,
  )
  if let Err(check.DockerRunError.Timeout {notes, cleanup_failure}) = result {
    assert notes.len() == 1
    assert notes[0].starts_with(
      "owned container cleanup failed; child_status=143 stdout=None stderr=None; cleanup=None; ",
    ), notes[0]
    assert cleanup_failure?.cleanup_error == "container inspection failed"
  } else {
    test.fail("the run must time out")
  }

  assert logged_calls(fake)? == ["run", "terminated"]
  assert scratch_names(fake)? == ["ADAPTER", "ADAPTER/container.cid"]
}

test test_unresolved_cleanup_result_carries_observed_child_output [fs, process, env, time, error, io] { |ctx|
  let fake = fake_client(
    ctx,
    {"run-stdout": "partial output", "run-stderr": "partial diagnostic", "run-status": "3", sticky: ""},
  )?
  if let Err(check.DockerCleanupError.Failed {message, failure}) = run_fake(fake)? {
    guard let cleanup = failure.cleanup else { return test.fail("no cleanup") }
    let cidfile = cleanup.containers.cidfile
    assert message.starts_with(f"cleanup unresolved; owned cidfile retained at {cidfile}; child_status=3 "), message
    assert failure.child_status == 3
    assert failure.stdout == b"partial output"
    assert failure.stderr == b"partial diagnostic"
    assert cleanup.resolved == false
    assert failure.cleanup_error == null
    assert failure.resolution_error == null
    assert (cidfile as Path).read_text()? == ID
  } else {
    test.fail("the run must fail with DockerCleanupError")
  }

  assert logged_calls(fake)? == ["run", @CLEANUP_CALLS]
  assert scratch_names(fake)? == ["ADAPTER", "ADAPTER/container.cid"]
}

test test_foreign_or_unlisted_containers_leave_the_cleanup_unresolved [fs, process, env, time, error, io] { |ctx|
  let flags: List[Map[Str]] = [{foreign: ""}, {"ps-fails": ""}]
  let expectations = [["run", "ps", "inspect"], ["run", @CLEANUP_CALLS]]
  for index in range(flags.len()) {
    let flag = flags[index].keys()[0]
    let expected = expectations[index]
    let fake = fake_client(ctx, flags[index])?
    if let Err(check.DockerCleanupError.Failed {failure}) = run_fake(fake)? {
      assert failure.cleanup?.resolved == false, flag
    } else {
      test.fail(f"{flag}: the cleanup must stay unresolved")
    }

    assert logged_calls(fake)? == expected, flag
    assert scratch_names(fake)? == ["ADAPTER", "ADAPTER/container.cid"], flag
    fake.state.remove()
    fake.scratch.remove()
  }

  # A run that wrote no cidfile and left no labelled container is verified.
  let empty = fake_client(ctx, {"no-container": ""})?
  assert (run_fake(empty)?)?.status == 0
  assert logged_calls(empty)? == ["run", "ps", "verified"]
}

test test_a_client_that_cannot_start_leaves_the_scratch_directory [fs, process, env, time, error, io] { |ctx|
  let scratch = fp"{ctx.temp_root}/scratch"
  scratch.mkdir()
  let result = check.checked_docker(
    ["docker", "run", "img"],
    scratch,
    30,
    docker: fp"{ctx.temp_root}/absent-docker".display(),
  )
  if let Err(check.DockerRunError.Failed {notes, cleanup_failure}) = result {
    assert notes.len() == 1
    assert notes[0].starts_with("cleanup unresolved"), notes[0]
    assert cleanup_failure?.child_status == null
    assert cleanup_failure?.cleanup?.process == null
  } else {
    test.fail("the run must fail to start")
  }

  assert scratch.glob("*")?.len() == 1
}

test test_scratch_removal_failure_never_replaces_the_primary_failure [fs, process, env, time, error, io] { |ctx|
  if ! can_lock(ctx) {
    test.skip("no directory can be made undeletable here")
  }

  let fake = fake_client(ctx, {"run-sleep": "30", "lock-scratch": ""})?
  defer { unlock(fake.scratch) }
  if let Err(check.DockerRunError.Timeout {notes, cleanup_failure}) = run_fake(
    fake,
    timeout_seconds: 1,
    callback: false,
  )? {
    assert notes.len() == 1
    assert notes[0].starts_with("owned scratch removal failed at "), notes[0]
    assert cleanup_failure == null
  } else {
    test.fail("the run must time out")
  }

  assert scratch_names(fake)? == ["ADAPTER", "ADAPTER/locked"]
}

test test_scratch_removal_failure_is_raised_when_nothing_else_failed [fs, process, env, time, error, io] { |ctx|
  if ! can_lock(ctx) {
    test.skip("no directory can be made undeletable here")
  }

  let fake = fake_client(ctx, {"lock-scratch": ""})?
  defer { unlock(fake.scratch) }
  match run_fake(fake, callback: false)? {
    Err(check.DockerRunError.Timeout {}) => test.fail("the run must not time out")
    Err(check.DockerCleanupError.Failed {}) => test.fail("the cleanup was verified")
    Err(failure) => assert failure.message.starts_with(f"{fake.scratch}/adapter-"), failure.message
    Ok(_) => test.fail("the scratch removal failure must be raised")
  }

  assert logged_calls(fake)? == ["run", @CLEANUP_CALLS]
}

test test_cleanup_cidfile_container_rejects_a_malformed_cidfile [fs, process, env, time, error] { |ctx|
  let fake = fake_client(ctx)?
  let cidfile = fp"{fake.scratch}/container.cid"
  cidfile.write("not-a-container-id")
  let cleanup = check.cleanup_cidfile_container(fake.docker, cidfile, "adapter-1", "adapter")?
  assert cleanup.resolved == false
  assert cleanup.container_ids == []
  assert logged_calls(fake)? == ["ps"]
  cidfile.write(f" {ID}\n")
  let listed = check.cleanup_cidfile_container(fake.docker, cidfile, "adapter-1", "adapter")?
  assert listed.resolved == true
  assert listed.container_ids == [ID]
  assert logged_calls(fake)? == ["ps", "ps", "inspect"]
}

# A script that runs one owned container until it is stopped, and exits 143
# on SIGTERM as Python's signal handlers made it.
proc cancellable(ctx: TestContext, fake: Fake) [fs, error] -> Result[Path, Error] {
  let script = fp"{ctx.temp_root}/cancel.xsh"
  script.write(
    f"""use performance.check

on TERM [io] {{
  exit 143
}}

proc verified() [fs, error] -> Result[Unit, Error] {{
  let log = fp"{fake.state}/log"
  log.write((log.read_text() ?? "") + "verified\\n")
}}

let result = check.checked_docker(["docker", "run", "img"], p"{fake.scratch}", 60, on_cleanup_verified: verified, docker: "{fake.docker}")
print "finished"
""",
  )
  script
}

test test_interrupted_operation_cleans_up_and_keeps_an_unverified_quarantine [fs, process, env, time, error, io] { |ctx|
  for sticky in [true, false] {
    let flags: Map[Str] = if sticky { {"run-sleep": "30", sticky: ""} } else { {"run-sleep": "30"} }
    let fake = fake_client(ctx, flags)?
    let script = cancellable(ctx, fake)?
    let output = fp"{ctx.temp_root}/output"
    # The script imports `performance.check` from this checkout's `dev`.
    let environment: Map[Bytes] = {XSH_MODULE_PATH: ctx.file.parent().parent().bytes()}
    let plan = process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, script],
      env: environment,
      stdout: output,
      stderr: fp"{ctx.temp_root}/errors",
    )
    let child = spawn plan?
    for _ in range(100) {
      break when fp"{fake.state}/run-ready".exists()
      time.sleep(100 * 1ms)
    }

    assert fp"{fake.state}/run-ready".exists()?, "client did not start"
    process.kill(child.pid, signal: "TERM")
    guard let done = process.wait_timeout([child], 30 * 1s)? else { return test.fail("the run did not stop") }
    assert done.status.exit_code()? == 143, fp"{ctx.temp_root}/errors".read_text()?
    assert output.read_text()? == ""
    let errors = fp"{ctx.temp_root}/errors".read_text()?
    if sticky {
      assert errors.starts_with("cleanup unresolved; owned cidfile retained at "), errors
      assert logged_calls(fake)? == ["run", "terminated", @CLEANUP_CALLS]
      assert scratch_names(fake)? == ["ADAPTER", "ADAPTER/container.cid"]
    } else {
      assert errors == "", errors
      assert logged_calls(fake)? == ["run", "terminated", @CLEANUP_CALLS, "verified"]
      assert scratch_names(fake)? == []
    }

    for entry in ctx.temp_root.glob("*")? {
      entry.remove()
    }
  }
}
