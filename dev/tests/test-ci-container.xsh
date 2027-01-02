use ci_container as ci
use ci_image
use ci_native_program as gate
use ci_native_program_container as whole

pure inputs() -> ci.HostInputs {
  {
    root: p"/checkout",
    store: p"/runner/forge-store",
    forge: p"/runner/forge",
    kache: {bin: p"/runner/kache/bin/kache", engine: p"/runner/engine/bin/kache-engine", trusted: "forge:blake3-00,forge:llvm"},
    settings: ["FORGE_NO_LLVM_FALLBACK=1"],
    python: p"/runner/python",
    xsh: p"/runner/xsh-cache/digest",
    image: "pinned-image",
    test_part: "native",
    test_shard: "2/3",
  }
}

pure has_pair(argv: List[Str], flag: Str, value: Str) -> Bool {
  ! [index for index in range(argv.len() - 1) |> where argv[.] == flag and argv[. + 1] == value].is_empty()
}

proc fake_tool(file: Path, body: Str) [fs, error] {
  file.write(f"#!/bin/sh\n{body}\n", mode: 0o755)
}

test test_the_host_mounts_the_store_the_tools_and_this_runtime {
  let argv = ci.host_argv(ci.Test, inputs(), ci.Arm64)
  assert has_pair(argv, "-v", "/runner/forge:/opt/forge-install:ro")
  assert has_pair(argv, "-v", "/runner/forge-store:/forge-store")
  assert has_pair(argv, "-v", "/runner/python:/opt/cpython:ro")
  assert has_pair(argv, "-v", "/runner/xsh-cache/digest:/opt/xsh/xsh:ro")
  assert has_pair(argv, "-v", f"/checkout:{ci.CONTAINER_ROOT}")
  assert has_pair(argv, "-w", ci.CONTAINER_ROOT)
  for setting in [
    "XSH_CODEGEN=forge",
    "XSH_FORGE=/opt/forge/bin/forge",
    "FORGE_BACKEND=/opt/forge/lib/librustc_codegen_forge.so",
    "FORGE_NO_LLVM_FALLBACK=1",
  ] {
    assert has_pair(argv, "-e", setting), setting
  }
  assert "--privileged" in argv
  for setting in ["HOST_UID=1000", "HOST_GID=1000", "XSH_CI_TEST_PART=native", "XSH_CI_SHARD=2/3", "DIST_PROFILE=verification"] {
    assert has_pair(argv, "-e", setting), setting
  }

  assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", "--test-container"]
}

test test_kache_keeps_what_forge_compiles {
  let argv = ci.host_argv(ci.Lint, inputs(), ci.Arm64)
  assert has_pair(argv, "-v", "/runner/kache/bin/kache:/opt/kache/kache:ro")
  assert has_pair(argv, "-v", "/runner/engine/bin/kache-engine:/opt/kache/kache-engine:ro")
  for setting in [
    "FORGE_ARTIFACT_PROVIDER=/opt/kache/kache",
    "FORGE_STORE=/tmp/forge-store",
    "FORGE_STORE_INCREMENTAL=0",
    "KACHE_CACHE_DIR=/forge-store",
    "KACHE_TRUSTED_BACKENDS=forge:blake3-00,forge:llvm",
  ] {
    assert has_pair(argv, "-e", setting), setting
  }

  let own = ci.host_argv(ci.NativeProgram, {...inputs(), kache: null}, ci.X86_64)
  assert has_pair(own, "-e", "FORGE_STORE=/forge-store")
  assert [word for word in own |> where "kache" in .lower()].is_empty()
}

# Forge refuses to store a unit whose output holds the checkout path as a
# substring, so no tracked path may contain the container's root: with `/work`,
# `indexed_run/work_list.rs` kept the `xsh` library out of the store.
test test_no_tracked_path_contains_the_container_root { |_|
  let root = fs.cwd()?
  let listing = run.text git -C $root ls-files
  let hits = collect {
    for path in listing.split("\n") {
      yield path when ci.CONTAINER_ROOT in f"/{path}"
    }
  }
  assert hits.is_empty(), hits.join(", ")
}

test test_the_lint_container_is_unprivileged_and_has_no_test_settings {
  let argv = ci.host_argv(ci.Lint, inputs(), ci.Arm64)
  assert "--privileged" not in argv
  assert ! has_pair(argv, "-e", "HOST_UID=1000")
  assert ! has_pair(argv, "-e", "XSH_CI_TEST_PART=native")
  assert argv[-1] == "--lint-container"
}

test test_each_suite_copies_forge_then_builds_with_it {
  let copy = ["cp", "-RP", "/opt/forge-install", "/opt/forge"]
  let forge = "/opt/forge/bin/forge"
  let release = "target/aarch64-unknown-linux-musl/release"
  assert ci.container_commands(ci.Lint, ci.Arm64) == [
    copy,
    [forge, "build", "--release", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"],
    [f"{release}/xsht", "check"],
    [f"{release}/xsht", "lint"],
    [f"{release}/xsh", "dev/main.xsh", "--", "docs", "check"],
  ]
  assert ci.container_commands(ci.Test, ci.Arm64) == [
    copy,
    ["/opt/xsh/xsh", "dev/main.xsh", "--", "internal", "test-linux-ci"],
  ]
}

test test_native_runner_target_sets_platform_link_flags_and_binary_paths {
  let target = ci.native_target("x86_64-unknown-linux-musl")?
  let argv = ci.host_argv(ci.Test, inputs(), target)
  assert has_pair(argv, "--platform", "linux/amd64")
  assert has_pair(argv, "-e", "CARGO_BUILD_TARGET=x86_64-unknown-linux-musl")
  assert has_pair(argv, "-e", "TARGET=x86_64-unknown-linux-musl")
  assert [word for word in argv |> where .starts_with("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=")].len() == 1
  assert [word for word in argv |> where "AARCH64" in .].is_empty()

  let commands = ci.container_commands(ci.Test, target)
  assert commands[1] == ["/opt/xsh/xsh", "dev/main.xsh", "--", "internal", "test-linux-ci"]
  assert commands.len() == 2
}

test test_non_native_target_is_refused_before_tools_are_needed { |ctx|
  let root = test.temp_dir(ctx, name: "ci-container-target")?
  let script = fp"{fs.cwd()?}/dev/ci_container.xsh"
  let status = process.run(
    process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, script, "--", "test"],
      cwd: root,
      env: {XSH_CI_TARGET: "x86_64-unknown-linux-gnu"},
      stdout: fp"{root}/out",
      stderr: fp"{root}/err",
    ),
  )?
  assert status.shell_code()? == 2
  assert "unsupported native Linux target x86_64-unknown-linux-gnu" in fp"{root}/err".read_text()?
}

test test_native_lex_uses_the_pinned_unprivileged_container {
  let target = ci.native_target("x86_64-unknown-linux-musl")?
  assert ci.host_suite(["native-lex"])? == .NativeLex
  assert ci.container_suite(["--native-lex-container"])? == .NativeLex
  let argv = ci.host_argv(ci.NativeLex, inputs(), target)
  assert "--privileged" not in argv
  assert ! has_pair(argv, "-e", "HOST_UID=1000")
  assert has_pair(argv, "--platform", "linux/amd64")
  assert has_pair(argv, "-e", "FORGE_NO_LLVM_FALLBACK=1")
  assert has_pair(argv, "-e", "CARGO_BUILD_TARGET=x86_64-unknown-linux-musl")
  assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", "--native-lex-container"]
  assert ci.container_commands(ci.NativeLex, target) == [
    ["cp", "-RP", "/opt/forge-install", "/opt/forge"],
    ["/opt/xsh/xsh", "dev/ci_native_lex.xsh", "--", "build", "x86_64-unknown-linux-musl"],
  ]
}

test test_unknown_suites_are_refused {
  for arguments in [[], ["build"], ["lint", "test"], ["--lint"]] {
    match ci.host_suite(arguments) {
      Ok(_) => test.fail(f"host accepted {arguments.join(" ")}")
      Err(_) => {}
    }
  }

  match ci.container_suite(["lint"]) {
    Ok(_) => test.fail("container accepted a host suite name")
    Err(_) => {}
  }
}

test test_a_failed_check_stops_the_sequence { |ctx|
  let root = test.temp_dir(ctx, name: "ci-container-fail")?
  let bin = fp"{root}/bin"
  bin.mkdir()
  let log = fp"{root}/calls"
  fake_tool(fp"{bin}/cp", f"echo \"cp $*\" >> {log}\nexit 3")
  let script = fp"{fs.cwd()?}/dev/ci_container.xsh"
  let status = process.run(
    process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, script, "--", "--lint-container"],
      cwd: root,
      env: {PATH: f"{bin}:/usr/bin:/bin"},
      stdout: fp"{root}/out",
      stderr: fp"{root}/err",
    ),
  )?
  assert status.shell_code()? == 3
  assert log.read_lines()? == ["cp -RP /opt/forge-install /opt/forge"]
  assert "exited 3" in fp"{root}/err".read_text()?
}

test test_the_host_starts_docker_with_the_pinned_image { |ctx|
  let root = test.temp_dir(ctx, name: "ci-container-host")?
  let bin = fp"{root}/bin"
  bin.mkdir()
  let log = fp"{root}/docker-argv"
  fake_tool(fp"{bin}/docker", f"printf '%s\\n' \"$@\" > {log}")
  let install = fp"{root}/forge-install"
  fp"{install}/bin".mkdir()
  fake_tool(fp"{install}/bin/forge", "exit 0")
  fp"{bin}/forge".symlink(to: fp"{install}/bin/forge")
  fp"{install}/lib".mkdir()
  let backend = fp"{install}/lib/librustc_codegen_forge.so"
  backend.write("backend\n")
  for name in ["kache", "kache-engine"] {
    fake_tool(fp"{bin}/{name}", "exit 0")
  }
  fp"{root}/.github".mkdir()
  fp"{root}/.github/forge.env".write("# comment\n\nFORGE_NO_LLVM_FALLBACK=1\n")
  let python = fp"{root}/python"
  fp"{python}/bin".mkdir()
  fake_tool(fp"{python}/bin/python3", "exit 0")
  fp"{root}/dev".mkdir()
  fp"{root}/Dockerfile.test".write("fixture\n")
  let digest = hash.sha256(fp"{root}/Dockerfile.test")?.hex()
  fp"{root}/dev/images.lock".write(f"pinned-image\n{digest}\n")
  let script = fp"{fs.cwd()?}/dev/ci_container.xsh"
  let status = process.run(
    process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, script, "--", "test"],
      cwd: root,
      env: {PATH: f"{bin}:{python}/bin:/usr/bin:/bin", FORGE_STORE: f"{root}/store", XSH_CI_TEST_PART: "rust", XSH_CI_SHARD: "3/4"},
      stdout: fp"{root}/out",
      stderr: fp"{root}/err",
    ),
  )?
  assert status.ok, fp"{root}/err".read_text()?
  let argv = log.read_lines()?
  assert argv[0] == "run"
  assert has_pair(argv, "-v", f"{install}:/opt/forge-install:ro")
  assert has_pair(argv, "-v", f"{python}:/opt/cpython:ro")
  assert has_pair(argv, "-v", f"{root}/store:/forge-store")
  assert has_pair(argv, "-e", "FORGE_NO_LLVM_FALLBACK=1")
  assert has_pair(argv, "-v", f"{bin}/kache:/opt/kache/kache:ro")
  assert has_pair(argv, "-v", f"{bin}/kache-engine:/opt/kache/kache-engine:ro")
  assert has_pair(argv, "-e", f"KACHE_TRUSTED_BACKENDS=forge:blake3-{hash.digest_file(backend, "blake3")?.hex()},forge:llvm")
  assert has_pair(argv, "-e", "XSH_CI_TEST_PART=rust")
  assert has_pair(argv, "-e", "XSH_CI_SHARD=3/4")
  assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", "--test-container"]
  assert fp"{root}/store".is_dir()?

  let host = system.uname()?
  if host.sysname == "Linux" and host.machine == "x86_64" {
    let selected = process.run(
      process.command_argv(
        ctx.xsh_bin,
        [ctx.xsh_bin, script, "--", "test"],
        cwd: root,
        env: {PATH: f"{bin}:{python}/bin:/usr/bin:/bin", FORGE_STORE: f"{root}/store", XSH_CI_TARGET: "x86_64-unknown-linux-musl"},
        stdout: fp"{root}/out",
        stderr: fp"{root}/err",
      ),
    )?
    assert selected.ok, fp"{root}/err".read_text()?
    let native_argv = log.read_lines()?
    assert has_pair(native_argv, "--platform", "linux/amd64")
    assert has_pair(native_argv, "-e", "CARGO_BUILD_TARGET=x86_64-unknown-linux-musl")
    assert has_pair(native_argv, "-e", "FORGE_NO_LLVM_FALLBACK=1")

    let mismatched = process.run(
      process.command_argv(
        ctx.xsh_bin,
        [ctx.xsh_bin, script, "--", "test"],
        cwd: root,
        env: {XSH_CI_TARGET: "aarch64-unknown-linux-musl"},
        stdout: fp"{root}/out",
        stderr: fp"{root}/err",
      ),
    )?
    assert mismatched.shell_code()? == 2
    assert "cannot run natively on Linux/x86_64" in fp"{root}/err".read_text()?
    assert log.read_lines()? == native_argv
  }
}

# Runs the bootstrap with a preseeded asset and a private cache below `root`.
proc bootstrap(root: Path, target: Str, lock: Path, asset: Path) [fs, process, error] -> Result[Status, Error] {
  process.run(
    process.command_argv(
      "sh",
      ["sh", fp"{fs.cwd()?}/dev/bootstrap/xsh-run", target, lock, "ran"],
      env: {XSH_BOOTSTRAP_CACHE: f"{root}/cache", XSH_BOOTSTRAP_ASSET: asset},
      stdout: fp"{root}/out",
      stderr: fp"{root}/err",
    ),
  )
}

test test_the_bootstrap_runs_only_a_verified_runtime { |ctx|
  let root = test.temp_dir(ctx, name: "xsh-run")?
  let asset = fp"{root}/asset"
  asset.write("#!/bin/sh\n[ \"$1\" = --startup ] || printf '%s\\n' \"$1\"\n", mode: 0o700)
  let size = asset.read_bytes()?.len()
  let digest = hash.sha256(asset.read_bytes()?).hex()
  let revision = "0000000000000000000000000000000000000000"
  let lock = fp"{root}/lock"
  lock.write(f"x86_64-unknown-linux-musl https://example.com/xsh {size} {digest} {revision}\n")
  assert bootstrap(root, "x86_64-unknown-linux-musl", lock, asset)?.ok, fp"{root}/err".read_text()?
  assert fp"{root}/out".read_text()? == "ran\n"
  assert fp"{root}/cache/{digest}".is_file()?

  let unpinned = bootstrap(root, "aarch64-unknown-linux-musl", lock, asset)?
  assert ! unpinned.ok
  assert "no runtime pinned for aarch64-unknown-linux-musl" in fp"{root}/err".read_text()?

  let wrong = fp"{root}/wrong-lock"
  wrong.write(
    f"x86_64-unknown-linux-musl https://example.com/xsh {size} {"1111111111111111111111111111111111111111111111111111111111111111"} {revision}\n",
  )
  assert ! bootstrap(root, "x86_64-unknown-linux-musl", wrong, asset)?.ok
  assert "size or SHA-256 mismatch" in fp"{root}/err".read_text()?

  let insecure = fp"{root}/http-lock"
  insecure.write(f"x86_64-unknown-linux-musl http://example.com/xsh {size} {digest} {revision}\n")
  assert ! bootstrap(root, "x86_64-unknown-linux-musl", insecure, asset)?.ok
  assert "runtime URL must use HTTPS" in fp"{root}/err".read_text()?
}

test test_the_runtime_lock_pins_every_ci_target_to_one_release {
  let rows = [line.split(" ") for line in p"dev/bootstrap/xsh-runtime.lock".read_lines()?]
  assert [row[0] for row in rows] == ["aarch64-apple-darwin", "aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"]
  for row in rows {
    assert row.len() == 5
    assert row[1].starts_with(
      f"https://github.com/laputa-systems/xsh/releases/download/release-{row[4]}/xsh-release-{row[4]}-",
    ), row[1]
    assert row[4] == rows[0][4]
  }
}

test test_image_checksum_fails_closed { |ctx|
  let root = test.temp_dir(ctx, name: "ci-image-lock")?
  fp"{root}/dev".mkdir()
  let dockerfile = fp"{root}/Dockerfile.test"
  let lock = fp"{root}/dev/images.lock"
  assert ci_image.pinned_image(root) is Err(_)
  dockerfile.write("fixture\n")
  let digest = hash.sha256(dockerfile)?.hex()
  lock.write(f"pinned-image\n{digest}\n")
  assert ci_image.pinned_image(root)? == "pinned-image"
  dockerfile.write("changed\n")
  match ci_image.pinned_image(root) {
    Ok(_) => assert false
    Err(error) => assert error.message == "stale image lock: run cargo dev image build, publish the layout, and repin dev/images.lock"
  }
  lock.write("pinned-image\n")
  assert ci_image.pinned_image(root) is Err(_)
}

test test_whole_program_suites_keep_the_pins_without_privileges {
  let target = ci.native_target("x86_64-unknown-linux-musl")?
  for suite in [ci.NativeProgram, ci.NativeRatchets] {
    let argv = ci.host_argv(suite, inputs(), target)
    assert "--privileged" not in argv
    assert has_pair(argv, "--platform", "linux/amd64")
    assert has_pair(argv, "-e", "XSH_SOURCE_REVISION")
    assert has_pair(argv, "-e", "GIT_CONFIG_COUNT=2")
    assert has_pair(argv, "-e", "GIT_CONFIG_KEY_0=safe.directory")
    assert has_pair(argv, "-e", f"GIT_CONFIG_VALUE_0={ci.CONTAINER_ROOT}")
    assert has_pair(argv, "-e", "GIT_CONFIG_KEY_1=safe.directory")
    assert has_pair(argv, "-e", f"GIT_CONFIG_VALUE_1={ci.CONTAINER_ROOT}/.work/native-program/xts")
    assert has_pair(argv, "-e", "FORGE_NO_LLVM_FALLBACK=1")
    assert !has_pair(argv, "-e", "HOST_UID=1000")
    let name = if suite == .NativeProgram { "native-program" } else { "native-ratchets" }
    let action = if suite == .NativeProgram { "correctness" } else { "ratchets" }
    assert ci.host_suite([name])? == suite
    assert ci.container_suite([f"--{name}-container"])? == suite
    assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", f"--{name}-container"]
    assert ci.container_commands(suite, target) == [
      ["cp", "-RP", "/opt/forge-install", "/opt/forge"],
      ["/opt/xsh/xsh", "dev/ci_native_program_container.xsh", "--", action, "x86_64-unknown-linux-musl"],
    ]
  }
  let old = ci.host_argv(ci.NativeLex, inputs(), target)
  assert !has_pair(old, "-e", "XSH_SOURCE_REVISION")
  assert !has_pair(old, "-e", "GIT_CONFIG_COUNT=2")
}

test test_native_xld_gate_keeps_the_pins_without_privileges {
  let target = ci.native_target("x86_64-unknown-linux-musl")?
  let argv = ci.host_argv(ci.NativeXld, inputs(), target)
  assert "--privileged" not in argv
  assert has_pair(argv, "--platform", "linux/amd64")
  assert has_pair(argv, "-e", "XSH_SOURCE_REVISION")
  assert has_pair(argv, "-e", "XLD_SOURCE_REVISION")
  assert has_pair(argv, "-e", f"GIT_CONFIG_VALUE_1={ci.CONTAINER_ROOT}/.work/native-xld/xld")
  assert has_pair(argv, "-e", "FORGE_NO_LLVM_FALLBACK=1")
  assert has_pair(argv, "-e", "HOST_UID=1000") == false
  assert ci.host_suite(["native-xld"])? == .NativeXld
  assert ci.container_suite(["--native-xld-container"])? == .NativeXld
  assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", "--native-xld-container"]
  assert ci.container_commands(ci.NativeXld, target) == [
    ["cp", "-RP", "/opt/forge-install", "/opt/forge"],
    ["/opt/xsh/xsh", "dev/ci_native_xld.xsh", "--", "gate", "x86_64-unknown-linux-musl"],
  ]
}

proc refuse_after_evidence(root: Path) [fs, error] {
  defer { whole.publish_evidence(root) }
  fail "ordinary regeneration refusal"
}

test test_native_program_publication_keeps_private_work_and_only_copies_evidence { |ctx|
  let root = test.temp_dir(ctx, name: "native-program-evidence")?
  let generated = fp"{root}/regenerated"
  let scope = fp"{root}/qualify-interruptions"
  let entry = fp"{scope}/TERM-native"
  let cache = fp"{entry}/cache"
  let target = fp"{root}/target"
  for dir in [generated, scope, entry, cache, target] {
    dir.mkdir()
    dir.chmod(0o700)
  }
  fp"{generated}/generated.rs".write("generated bytes", mode: 0o600)
  fp"{generated}/generated.rs.stderr".write("diagnostic", mode: 0o600)
  fp"{scope}/interrupt-program.package.json".write("receipt", mode: 0o600)
  fp"{scope}/interrupt-program".write("not an evidence file", mode: 0o600)
  fp"{entry}/stdout".write("outer", mode: 0o600)
  fp"{cache}/secret.json".write("not evidence", mode: 0o600)
  fp"{target}/runtime.txt".write("not evidence", mode: 0o600)
  fp"{root}/native-cargo.jsonl".write("manifest", mode: 0o600)
  fp"{entry}/linked.json".symlink(to: fp"{cache}/secret.json")
  match refuse_after_evidence(root) {
    Ok(_) => test.fail("expected refusal"),
    Err(failure) => { assert failure.message == "ordinary regeneration refusal" }
  }
  let published = fp"{root}/evidence"
  let saved = fp"{published}/qualify-interruptions/TERM-native"
  assert fp"{published}/regenerated/generated.rs".read_text()? == "generated bytes"
  assert fp"{published}/regenerated/generated.rs.stderr".read_text()? == "diagnostic"
  assert fp"{published}/qualify-interruptions/interrupt-program.package.json".read_text()? == "receipt"
  assert fp"{published}/native-cargo.jsonl".read_text()? == "manifest"
  assert fp"{saved}/stdout".read_text()? == "outer"
  assert fs.stat(fp"{saved}/stdout")?.mode % 512 == 0o644
  assert fs.stat(saved)?.mode % 512 == 0o755
  for dir in [generated, scope, entry, cache, target] {
    assert fs.stat(dir)?.mode % 512 == 0o700
  }
  assert !fp"{published}/target".exists()?
  assert !fp"{published}/qualify-interruptions/interrupt-program".exists()?
  assert !fp"{saved}/cache".exists()?
  assert !fp"{saved}/linked.json".exists(follow_symlinks: false)?
}

test test_native_program_cold_reset_preserves_runtime_units { |ctx|
  let profile = test.temp_dir(ctx, name: "native-program-cold")?
  let package = fp"{profile}/build/xsh"
  let generated = fp"{package}/1234567890abcdef"
  let runtime = fp"{package}/2222222222222222"
  let translator = fp"{package}/3333333333333333"
  for unit in [generated, runtime, translator] {
    fp"{unit}/fingerprint".mkdir()
    fp"{unit}/out".mkdir()
  }
  fp"{runtime}/fingerprint/lib-xsh".write("runtime")
  fp"{runtime}/out/libxsh.rlib".write("runtime")
  fp"{translator}/fingerprint/bin-native-lex".write("translator")
  fp"{translator}/out/native_lex".write("translator")
  fp"{generated}/fingerprint/bin-native-program".write("generated")
  fp"{generated}/fingerprint/bin-native-program.json".write("{}")
  fp"{generated}/out/native_program".write("generated")
  fp"{profile}/native-program".write("generated")
  fp"{profile}/native-program.d".write("generated depfile")
  assert gate.reset_generated(profile) is Err(_)
  let ids = fp"{generated}/out/.forge-ids"
  let stamp = fp"{ids}/native_program"
  ids.symlink(to: fp"{runtime}/out")
  assert gate.reset_generated(profile) is Err(_)
  ids.remove()
  ids.mkdir()
  assert gate.reset_generated(profile) is Err(_)
  stamp.symlink(to: fp"{runtime}/out/libxsh.rlib")
  assert gate.reset_generated(profile) is Err(_)
  stamp.remove()
  stamp.write("generated identity")
  # A mixed fingerprint is a hard refusal before any target deletion.
  let mixed = fp"{generated}/fingerprint/lib-xsh"
  mixed.write("unexpected runtime")
  assert gate.reset_generated(profile) is Err(_)
  assert fp"{profile}/native-program".exists()?
  assert generated.exists()?
  mixed.remove()
  let foreign = fp"{ids}/libxsh.rlib"
  foreign.write("runtime identity")
  assert gate.reset_generated(profile) is Err(_)
  assert foreign.read_text()? == "runtime identity"
  assert fp"{profile}/native-program".exists()?
  assert generated.exists()?
  foreign.remove()
  assert gate.reset_generated(profile)? == ["1234567890abcdef"]
  assert !generated.exists()?
  assert !fp"{profile}/native-program".exists()?
  assert !fp"{profile}/native-program.d".exists()?
  assert fp"{runtime}/out/libxsh.rlib".read_text()? == "runtime"
  assert fp"{translator}/out/native_lex".read_text()? == "translator"
}

test test_native_program_cold_gate_requires_actual_forge_compile {
  let miss = "unit\tnative_program\tx86_64-unknown-linux-musl\tbin\t100\t150\tmiss\tforge\tstored\t42\n"
  let hit = "unit\tnative_program\tx86_64-unknown-linux-musl\tbin\t100\t150\thit\tstore\tcopy\t42\n"
  let wrong = miss.replace("\tmiss\tforge\t", with: "\tmiss\tllvm\t")
  let runtime = miss.replace("native_program", with: "xsh")
  assert gate.generated_route(gate.forge_units(miss)?, true)? == "forge-compiled"
  assert gate.generated_route(gate.forge_units(hit)?, true) is Err(_)
  assert gate.generated_route(gate.forge_units(wrong)?, true) is Err(_)
  assert gate.generated_route(gate.forge_units(runtime + miss)?, true) is Err(_)
  assert gate.generated_route(gate.forge_units("")?, true) is Err(_)
  assert gate.generated_route(gate.forge_units(hit)?, false)? == "forge-store-hit"
  assert gate.generated_route(gate.forge_units("")?, false)? == "no-wrapper-observed"
  assert gate.forge_units("unit\tbad") is Err(_)
}
