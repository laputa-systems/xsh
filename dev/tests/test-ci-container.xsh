use ci_container as ci

pure inputs() -> ci.HostInputs {
  {
    root: p"/checkout",
    cache: p"/runner/cache",
    kache: p"/runner/kache",
    python: p"/runner/python",
    xsh: p"/runner/xsh-cache/digest",
    image: "pinned-image",
    test_part: "native",
  }
}

pure has_pair(argv: List[Str], flag: Str, value: Str) -> Bool {
  ! [index for index in range(argv.len() - 1) |> where argv[.] == flag and argv[. + 1] == value].is_empty()
}

proc fake_tool(file: Path, body: Str) [fs, error] {
  file.write(f"#!/bin/sh\n{body}\n", mode: 0o755)
}

test test_the_host_mounts_the_store_the_tools_and_this_runtime {
  let argv = ci.host_argv(ci.Test, inputs())
  assert has_pair(argv, "-v", "/runner/kache:/opt/kache:ro")
  assert has_pair(argv, "-v", "/runner/cache:/kache")
  assert has_pair(argv, "-v", "/runner/python:/opt/cpython:ro")
  assert has_pair(argv, "-v", "/runner/xsh-cache/digest:/opt/xsh/xsh:ro")
  assert has_pair(argv, "-v", "/checkout:/work")
  assert has_pair(argv, "-e", "RUSTC_WRAPPER=/opt/kache/kache")
  assert "--privileged" in argv
  for setting in ["HOST_UID=1000", "HOST_GID=1000", "XSH_CI_TEST_PART=native", "DIST_PROFILE=verification"] {
    assert has_pair(argv, "-e", setting), setting
  }

  assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", "--test-container"]
}

test test_the_lint_container_is_unprivileged_and_has_no_test_settings {
  let argv = ci.host_argv(ci.Lint, inputs())
  assert "--privileged" not in argv
  assert ! has_pair(argv, "-e", "HOST_UID=1000")
  assert ! has_pair(argv, "-e", "XSH_CI_TEST_PART=native")
  assert argv[-1] == "--lint-container"
}

test test_each_suite_runs_its_checks_before_stopping_the_daemon {
  assert ci.container_commands(ci.Lint) == [
    [
      "cargo",
      "build",
      "--release",
      "--target",
      "aarch64-unknown-linux-musl",
      "-p",
      "xsh",
      "--bin",
      "xsh",
      "-p",
      "xsht",
      "--bin",
      "xsht",
    ],
    [
      "target/aarch64-unknown-linux-musl/release/xsht",
      "check",
    ],
    [
      "target/aarch64-unknown-linux-musl/release/xsht",
      "lint",
    ],
    [
      "cargo",
      "dev",
      "docs",
      "check",
    ],
    [
      "/opt/kache/kache",
      "daemon",
      "stop",
    ],
  ]
  assert ci.container_commands(ci.Test) == [
    ["cargo", "dev", "internal", "test-linux-ci"],
    ["/opt/kache/kache", "daemon", "stop"],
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
  fake_tool(fp"{bin}/cargo", f"echo \"cargo $*\" >> {log}")
  let release = fp"{root}/target/aarch64-unknown-linux-musl/release"
  release.mkdir()
  fake_tool(fp"{release}/xsht", f"echo \"xsht $*\" >> {log}\nexit 2")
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
  assert ! status.ok
  assert log.read_lines()? == [
    "cargo build --release --target aarch64-unknown-linux-musl -p xsh --bin xsh -p xsht --bin xsht",
    "xsht check",
  ]
}

test test_the_host_starts_docker_with_the_pinned_image { |ctx|
  let root = test.temp_dir(ctx, name: "ci-container-host")?
  let bin = fp"{root}/bin"
  bin.mkdir()
  let log = fp"{root}/docker-argv"
  fake_tool(fp"{bin}/docker", f"printf '%s\\n' \"$@\" > {log}")
  fake_tool(fp"{bin}/kache", "exit 0")
  let python = fp"{root}/python"
  fp"{python}/bin".mkdir()
  fake_tool(fp"{python}/bin/python3", "exit 0")
  fp"{root}/dev".mkdir()
  fp"{root}/dev/images.lock".write("pinned-image\nlayout-digest\n")
  let script = fp"{fs.cwd()?}/dev/ci_container.xsh"
  let status = process.run(
    process.command_argv(
      ctx.xsh_bin,
      [ctx.xsh_bin, script, "--", "test"],
      cwd: root,
      env: {PATH: f"{bin}:{python}/bin:/usr/bin:/bin", KACHE_CACHE_DIR: f"{root}/cache", XSH_CI_TEST_PART: "rust"},
      stdout: fp"{root}/out",
      stderr: fp"{root}/err",
    ),
  )?
  assert status.ok, fp"{root}/err".read_text()?
  let argv = log.read_lines()?
  assert argv[0] == "run"
  assert has_pair(argv, "-v", f"{bin}:/opt/kache:ro")
  assert has_pair(argv, "-v", f"{python}:/opt/cpython:ro")
  assert has_pair(argv, "-v", f"{root}/cache:/kache")
  assert has_pair(argv, "-e", "XSH_CI_TEST_PART=rust")
  assert argv[-5..] == ["pinned-image", "/opt/xsh/xsh", "dev/ci_container.xsh", "--", "--test-container"]
  assert fp"{root}/cache".is_dir()?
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
