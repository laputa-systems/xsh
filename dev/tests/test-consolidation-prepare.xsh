use performance.consolidation_prepare as prepare

# The suite directory, a fake `docker` and a fake interpreter for `fetch.xsh`
# of one test.
type Room = {base: Path, suite: Path, bin: Path, log: Path, fetch_log: Path, interpreter: Path, context: Path}

const DIGEST_A = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
const DIGEST_B = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
const DIGEST_C = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"

proc tool(file: Path, body: Str) [fs, error] {
  file.write(f"#!/bin/sh\n{body}\n", mode: 0o755)
}

# A docker whose `image inspect` of a reference fails until `docker pull` has
# run, answers an alias inspection with `alias_id` and logs every call.
proc stage(
  ctx: TestContext,
  name: Str,
  base: Str,
  base_id: Str,
  alias_id: Str,
  dockerfile: Str,
) [fs, error] -> Result[Room, Error] {
  let root = test.temp_dir(ctx, name:)?
  let suite = fp"{root}/suite"
  let bin = fp"{root}/bin"
  suite.mkdir()
  bin.mkdir()
  fp"{suite}/versions.lock.json".write(f"{{\"base_images\": {{\"amd64\": \"{base}\"}}}}")
  fp"{suite}/sources.lock.json".write("{\"schema_version\": 1, \"inputs\": []}")
  fp"{suite}/Dockerfile".write(dockerfile)
  let log = fp"{root}/docker-log"
  let pulled = fp"{root}/pulled"
  let published = if "@" in base { "yes" } else { "no" }
  let script = [
    f"echo \"$*\" >> {log}",
    "if [ \"$1\" = pull ]; then",
    f"  : > {pulled}",
    "  exit 0",
    "fi",
    "if [ \"$1 $2\" = \"image inspect\" ]; then",
    "  if [ \"$3\" = --format ]; then",
    f"    echo {alias_id}",
    "    exit 0",
    "  fi",
    f"  if [ {published} = yes ] && [ ! -e {pulled} ]; then exit 1; fi",
    f"  printf '%s' '[{{\"Architecture\": \"amd64\", \"Id\": \"{base_id}\"}}]'",
    "fi",
    "exit 0",
  ].join("\n")
  tool(fp"{bin}/docker", script)
  let fetch_log = fp"{root}/fetch-log"
  let interpreter = fp"{bin}/fake-xsh"
  tool(interpreter, f"echo \"$*\" >> {fetch_log}")
  Ok(Room(base: root, suite:, bin:, log:, fetch_log:, interpreter:, context: fp"{root}/context"))
}

# Prepares `request` with the fake docker first on PATH.
proc prepared_request(room: Room, request: prepare.Request) [fs, net, process, env, error] -> Result[Map[Any], Error] {
  let path = f"{room.bin}:/usr/bin:/bin"
  env ({PATH: path}) { prepare.prepare(request, room.suite, room.interpreter)? }
}

proc prepared(room: Room, build: Bool) [fs, net, process, env, error] -> Result[Map[Any], Error] {
  prepared_request(
    room,
    prepare.Request(destination: room.context, arch: "amd64", base_image: null, tag: "xsh-comparative:test", build:),
  )
}

# The message of the refusal that preparing `request` ends in.
proc refusal(room: Room, request: prepare.Request) [fs, net, process, env, error] -> Result[Str, Error] {
  match prepared_request(room, request) {
    Ok(_) => fail "the request was accepted"
    Err(failure) => Ok(failure.message)
  }
}

test test_prepare_pulls_a_missing_published_digest_and_records_the_local_id { |ctx|
  let base = f"registry.example/test@{DIGEST_A}"
  let found = stage(ctx, "prepare-pull", base, DIGEST_B, DIGEST_C, "FROM scratch\n")?
  let receipt = prepared(found, false)?
  let calls = found.log.read_text()?.split("\n")
  assert calls[1] == f"pull --platform linux/amd64 {base}"
  let written = json.decode(fp"{found.context}/preparation.json".read_text()?)?.require(Map[Any])?
  assert written.get("base_image")? == base
  assert written.get("base_image_id")? == DIGEST_B
  assert written == receipt
  assert "build_resources" not in written
  assert fp"{found.context}/Dockerfile".read_text()? == "FROM scratch\n"
  assert found.fetch_log.read_text()?.trim() == f"{found.suite}/fetch.xsh -- {found.suite}/sources.lock.json {found.context} amd64"
}

test test_the_receipt_holds_the_checksums_of_the_inputs { |ctx|
  let found = stage(ctx, "prepare-sums", DIGEST_A, DIGEST_A, DIGEST_C, "FROM scratch\n")?
  let receipt = prepared(found, false)?
  assert receipt.get("architecture")? == "amd64"
  assert receipt.get("dockerfile_sha256")? == hash.sha256(fp"{found.suite}/Dockerfile")?.hex()
  assert receipt.get("lock_sha256")? == hash.sha256(fp"{found.suite}/versions.lock.json")?.hex()
  assert receipt.get("sources_lock_sha256")? == hash.sha256(fp"{found.suite}/sources.lock.json")?.hex()
}

test test_the_overlay_does_not_build_if_the_base_alias_resolves_to_another_image { |ctx|
  let found = stage(ctx, "prepare-alias", DIGEST_A, DIGEST_A, DIGEST_B, "FROM scratch\n")?
  let request = prepare.Request(destination: found.context, arch: "amd64", base_image: null, tag: "t", build: true)
  assert "base alias differs" in refusal(found, request)?

  let calls = found.log.read_text()?
  assert ! (" build " in f" {calls}")
  assert "image tag " in calls
}

test test_the_overlay_build_uses_an_alias_and_records_the_immutable_parent { |ctx|
  let found = stage(ctx, "prepare-build", DIGEST_A, DIGEST_A, DIGEST_A, "FROM scratch\n")?
  let receipt = prepared(found, true)?
  let calls = found.log.read_text()?.split("\n")
  let builds = [line for line in calls if line.starts_with("build ")]
  assert builds.len() == 1
  let alias = "xsh-comparative-base:amd64-" + DIGEST_A.replace("sha256:", with: "")
  assert f"BASE_REFERENCE={alias}" in builds[0]
  assert f"BASE_IMAGE={DIGEST_A}" in builds[0]
  assert "cpu-quota=400000" in builds[0]
  assert "memory=8g" in builds[0]
  assert builds[0].ends_with(f"--tag xsh-comparative:test {found.context}")
  let written = json.decode(fp"{found.context}/preparation.json".read_text()?)?.require(Map[Any])?
  assert written.get("base_image")? == DIGEST_A
  assert written.get("image_id")? == DIGEST_A
  assert written.get("build_resources")? == {cpu_quota: 400000, memory_bytes: 8589934592}
  assert written == receipt
}

test test_a_base_image_that_is_not_the_committed_pin_is_refused { |ctx|
  let found = stage(ctx, "prepare-pin", DIGEST_A, DIGEST_A, DIGEST_A, "FROM scratch\n")?
  let request = prepare.Request(destination: found.context, arch: "amd64", base_image: DIGEST_B, tag: "t", build: false)
  assert "differs from the committed architecture pin" in refusal(found, request)?

  assert ! found.context.exists()?
}

test test_a_mutable_image_name_is_refused { |ctx|
  let found = stage(ctx, "prepare-mutable", DIGEST_A, DIGEST_A, DIGEST_A, "FROM scratch\n")?
  let request = prepare.Request(
    destination: found.context,
    arch: "amd64",
    base_image: "ubuntu:24.04",
    tag: "t",
    build: false,
  )
  assert "immutable Dockerfile.test image" in refusal(found, request)?
}

test test_the_artifacts_cannot_live_under_tmp { |ctx|
  let found = stage(ctx, "prepare-tmp", DIGEST_A, DIGEST_A, DIGEST_A, "FROM scratch\n")?
  let target = p"/tmp/xsh-consolidation-prepare-refused/context"
  let request = prepare.Request(destination: target, arch: "amd64", base_image: null, tag: "t", build: false)
  assert "outside /tmp" in refusal(found, request)?

  assert ! p"/tmp/xsh-consolidation-prepare-refused".exists()?
}

test test_the_command_line_names_the_destination_anywhere { |_|
  let before = prepare.parse_request(["--arch", "arm64", "out", "--build"])?
  assert before.destination == p"out"
  assert before.arch == "arm64"
  assert before.build
  assert before.tag == "xsh-comparative:consolidation"
  assert before.base_image == null
  let after = prepare.parse_request(["--base-image=" + DIGEST_A, "--tag", "t:1", "dest/"])?
  assert after.destination == p"dest"
  assert after.base_image == DIGEST_A
  assert after.tag == "t:1"
  assert after.arch == "amd64"
  assert ! after.build
}

proc usage_of(argv: List[Str]) -> Result[Str, Error] {
  match prepare.parse_request(argv) {
    Ok(_) => fail "the command line was accepted"
    Err(prepare.CommandLine.Usage {message}) => Ok(message)
    Err(prepare.CommandLine.Help {message}) => Ok(f"help {message}")
    Err(failure) => Err(failure)
  }
}

test test_the_command_line_refusals_are_the_argparse_ones { |_|
  let usage = prepare.USAGE
  assert usage_of([])? == f"{usage}consolidation-prepare.xsh: error: the following arguments are required: destination\n"
  assert usage_of(["a", "b"])? == f"{usage}consolidation-prepare.xsh: error: unrecognized arguments: b\n"
  assert usage_of(["--arch", "s390x", "a"])? == f"{usage}consolidation-prepare.xsh: error: argument --arch: invalid choice: 's390x' (choose from 'amd64', 'arm64')\n"
  assert usage_of(["a", "--tag"])? == f"{usage}consolidation-prepare.xsh: error: argument --tag: expected one argument\n"
  assert usage_of(["a", "--nope"])? == f"{usage}consolidation-prepare.xsh: error: unrecognized arguments: --nope\n"
  assert usage_of(["-h"])? == f"help {prepare.HELP}"
}

test test_prepare_resolves_an_existing_link_before_creating_its_missing_destination { |ctx|
  let found = stage(ctx, "prepare-link", DIGEST_A, DIGEST_A, DIGEST_C, "FROM scratch\n")?
  let real = fp"{found.base}/real"
  real.mkdir()
  let alias = fp"{found.base}/alias"
  alias.symlink(to: p"real")
  let destination = fp"{alias}/context"
  let request = prepare.Request(destination:, arch: "amd64", base_image: null, tag: "t", build: false)
  let _ = prepared_request(found, request)?
  assert fp"{real}/context/preparation.json".exists()?
  assert found.fetch_log.read_text()?.trim().ends_with(f" {real}/context amd64")
}

test test_prepare_refuses_unresolvable_destination_prefixes_without_writing { |ctx|
  let found = stage(ctx, "prepare-unresolvable", DIGEST_A, DIGEST_A, DIGEST_C, "FROM scratch\n")?
  let dangling = fp"{found.base}/dangling"
  dangling.symlink(to: p"missing")
  fp"{found.base}/file".write("unchanged")
  for prefix in [dangling, fp"{found.base}/file"] {
    let request = prepare.Request(destination: fp"{prefix}/context", arch: "amd64", base_image: null, tag: "t", build: false)
    let _ = refusal(found, request)?
  }
  assert ! fp"{found.base}/missing".exists()?
  assert fp"{found.base}/file".read_text()? == "unchanged"
  assert ! found.fetch_log.exists()?
}
