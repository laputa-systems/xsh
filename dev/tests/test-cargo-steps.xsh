use cargo_steps
use ci_shards
use fixtures
use stage as stages
use test_workflows

const musl_host = "x86_64-unknown-linux-musl"

const context_source = """{
    root: root,
    target_dir: fp"{root}/target",
    coverage_dir: fp"{root}/target/cov",
    artifact_dir: fp"{root}/dist",
    host_os: target_policy.Linux,
    host_arch: target_policy.X86_64,
    target: target_policy.resolve("x86_64-unknown-linux-musl")?,
    profile: "dist",
    darwin_deployment_target: "26.0",
  }"""

test test_host_triple_is_read_from_the_compiler_report {
  let report = "rustc 1.90.0-nightly\nbinary: rustc\nhost: aarch64-unknown-linux-musl\nrelease: 1.90.0-nightly\n"
  assert cargo_steps.host_triple(report)? == "aarch64-unknown-linux-musl"
  match cargo_steps.host_triple("rustc 1.90.0\n") {
    Ok(_) => test.fail("a report without a host line was accepted")
    Err(error) => assert error.message == "ToolchainError.MissingHost"
  }
}

test test_musl_host_with_the_library_preloads_it { |ctx|
  let root = test.temp_dir(ctx, name: "preload-present")?
  let library = fp"{root}/libjemalloc.so.2"
  library.write("")
  assert cargo_steps.preload_for(musl_host, null, library)? == library
  assert cargo_steps.preload_for("aarch64-unknown-linux-musl", null, library)? == library
}

test test_musl_host_without_the_library_preloads_nothing { |ctx|
  let root = test.temp_dir(ctx, name: "preload-missing")?
  assert cargo_steps.preload_for(musl_host, null, fp"{root}/libjemalloc.so.2")? == null
}

test test_non_musl_host_preloads_nothing { |ctx|
  let root = test.temp_dir(ctx, name: "preload-other-host")?
  let library = fp"{root}/libjemalloc.so.2"
  library.write("")
  assert cargo_steps.preload_for("x86_64-unknown-linux-gnu", null, library)? == null
  assert cargo_steps.preload_for("aarch64-apple-darwin", null, library)? == null
  assert cargo_steps.preload_for("aarch64-apple-darwin", library.display(), library)? == null
}

test test_override_replaces_the_library_and_a_missing_one_preloads_nothing { |ctx|
  let root = test.temp_dir(ctx, name: "preload-override")?
  let library = fp"{root}/libjemalloc.so.2"
  let other = fp"{root}/libmimalloc.so"
  library.write("")
  other.write("")
  assert cargo_steps.preload_for(musl_host, other.display(), library)? == other
  assert cargo_steps.preload_for(musl_host, fp"{root}/absent.so".display(), library)? == null
}

test test_empty_override_disables_the_preload { |ctx|
  let root = test.temp_dir(ctx, name: "preload-disabled")?
  let library = fp"{root}/libjemalloc.so.2"
  library.write("")
  assert cargo_steps.preload_for(musl_host, "", library)? == null
}

test test_a_test_step_builds_under_the_preload_and_runs_without_it {
  let library = p"/usr/lib/libjemalloc.so.2"
  let spec = stages.command(
    "test-rust",
    musl_host,
    "cargo",
    ["cargo", "test", "--release", "--test", "integration", "syntax::", "--", "--test-threads=1"],
    p"/repo",
    {XSH_OS_STRESS_REPEAT: "25"},
  )
  assert cargo_steps.test_steps(spec, null, "") == [cargo_steps.Step(spec:, preload: null)]
  assert cargo_steps.build_step(spec, null, "") == cargo_steps.Step(spec:, preload: null)
  assert cargo_steps.build_step(spec, library, "").preload == "/usr/lib/libjemalloc.so.2"

  let steps = cargo_steps.test_steps(spec, library, "")
  assert steps.len() == 2
  assert steps[0].spec.stage == "test-rust-build"
  assert steps[0].spec.argv == ["cargo", "test", "--release", "--test", "integration", "syntax::", "--no-run"]
  assert steps[0].spec.environment == spec.environment
  assert steps[0].preload == "/usr/lib/libjemalloc.so.2"
  assert steps[1] == cargo_steps.Step(spec:, preload: null)

  assert cargo_steps.test_build_argv(["cargo", "test", "--lib"]) == ["cargo", "test", "--lib", "--no-run"]
  assert cargo_steps.preload_value(library, " /opt/libtrace.so ") == "/usr/lib/libjemalloc.so.2:/opt/libtrace.so"
}

proc write_fake_toolchain(tools: Path, log: Path) [fs, error] {
  tools.mkdir()
  fixtures.musl_host_compiler(tools)
  fp"{tools}/rustc".write(
    r"""#!/bin/sh
printf '%s\n' 'host: x86_64-unknown-linux-musl'
""",
    mode: 0o755,
  )
  fp"{tools}/cargo".write(
    f"""#!/bin/sh
set -eu
release_flags=
case " $* " in
  *' --release '*|*' --profile dist '*)
    release_flags=" rustflags=${{CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS-<unset>}} linker=${{CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER-<unset>}}"
    ;;
esac
printf '%s%s preload=%s\\n' "$*" "$release_flags" "${{LD_PRELOAD-}}" >> "{log}"
case " $* " in
  *' test '* )
    case " $* " in
      *' --no-run '*) exit 0 ;;
    esac
    runner=${{CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUNNER-}}
    if [ -n "$runner" ]; then
      exec "$runner" "${{CARGO_TEST_HARNESS:-/bin/true}}" --cargo-runner-argument -- --test-threads=1
    fi
    ;;
esac
""",
    mode: 0o755,
  )
}

proc install_cargo_test_runner(root: Path, repository: Path) [fs, error] {
  let dev = fp"{root}/dev"
  dev.mkdir()
  fp"{dev}/cargo_test_runner.sh".write(
    fp"{repository}/dev/cargo_test_runner.sh".read_text()?,
    mode: 0o755,
  )
}

test test_cargo_steps_forward_aliases_for_the_mold_driver_only { |ctx|
  let root = test.temp_dir(ctx, name: "cargo-linker-flags")?
  let tools = fp"{root}/tools"
  let log = fp"{root}/cargo.log"
  write_fake_toolchain(tools, log)
  let repository = fs.cwd()?
  let inherited_path = env.get_or("PATH", "")?
  let script = f"""use cargo_steps
use stage as stages

cargo_steps.run_build(stages.command(
  "link", "x86_64-unknown-linux-musl", "cargo",
  ["cargo", "build", "--release", "--target", "x86_64-unknown-linux-musl"],
  p"{root}",
  {{CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: "-C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol"}},
))
"""
  for linker in ["/usr/local/bin/xsh-mold-linker", "rust-lld"] {
    log.write("")
    test.expect(ctx, script, status: 0, env: {
      PATH: f"{tools}:{inherited_path}",
      XSH_MODULE_PATH: fp"{repository}/dev",
      XSH_DEV_BUILD_PRELOAD: "",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: linker,
    })?
    let output = log.read_text()?
    if linker == "rust-lld" {
      assert "link-arg=--defsym=__isoc23_sscanf=sscanf" in output
      assert "link-arg=-Wl,--defsym=" not in output
    } else {
      assert "link-arg=-Wl,--defsym=__isoc23_sscanf=sscanf" in output
      assert "link-arg=-Wl,--defsym=__isoc23_strtol=strtol" in output
    }
  }
}

test test_native_dist_forwards_linker_args_to_every_cargo_build { |ctx|
  let root = test.temp_dir(ctx, name: "native-dist-linker")?
  let tools = fp"{root}/tools"
  let log = fp"{root}/cargo.log"
  write_fake_toolchain(tools, log)
  let repository = fs.cwd()?
  let inherited_path = env.get_or("PATH", "")?
  let script = f"""use dist
use stage as stages
use targets as target_policy

let root = p"{root}"
let policy = dist.parse_docker_policy("auto")?
match dist.build_distribution({context_source}, policy, false) {{
  Err(stages.StageError.Failed {{stage, detail, ..}}) => {{
    assert stage == "verify-binary"
    assert "missing artifact" in detail
  }}
  else => assert false, "fixture must reach artifact verification without built products"
}}
"""
  let triple = "x86_64-unknown-linux-musl"
  fp"{root}/target/{triple}/dist".mkdir()
  let build = f"build --locked --profile dist --target {triple}"
  for entry in [
    {linker: "/usr/local/bin/xsh-mold-linker", prefix: "-Wl,"},
    {linker: "clang", prefix: "-Wl,"},
    {linker: "/opt/llvm/bin/clang-23", prefix: "-Wl,"},
    {linker: "/custom/clang", prefix: ""},
    {linker: "rust-lld", prefix: ""},
    {linker: "", prefix: ""},
  ] {
    let {linker, prefix} = entry
    log.write("")
    test.expect(ctx, script, status: 0, env: {
      PATH: f"{tools}:{inherited_path}",
      XSH_MODULE_PATH: fp"{repository}/dev",
      XSH_CODEGEN: "llvm",
      XSH_LIBC: "musl",
      XSH_DEV_BUILD_PRELOAD: "",
      DIST_BUILD_STD_FLAGS: "",
      RUSTFLAGS: "-C debuginfo=1",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: linker,
    })?
    let lines = log.read_lines()?
    assert lines.len() == 3
    assert lines[0].starts_with(f"{build} -p xsh --no-default-features --features xsh/net xsh/ssh xsh/tools xsh/allocator-bun --bin xsh ")
    assert lines[1].starts_with(f"{build} -p xsht ")
    assert lines[2].starts_with(f"{build} -p xsh --no-default-features --features xsh/net xsh/ssh xsh/tools xsh/allocator-bun --bin xsh-test-helper ")
    for line in lines {
      assert f"linker={linker} " in line, line
      assert "-C debuginfo=1" in line, line
      assert "-C target-feature=+crt-static" in line, line
      for flag in ["--defsym=__isoc23_sscanf=sscanf", "--defsym=__isoc23_strtol=strtol", "--build-id=sha1", "--icf=safe"] {
        assert f"link-arg={prefix}{flag}" in line, line
      }
      let wrong = if prefix == "" { "-Wl," } else { "" }
      assert f"link-arg={wrong}--defsym=" not in line, line
      assert f"link-arg={wrong}--build-id=" not in line, line
    }
  }
}

test test_a_glibc_host_selects_the_musl_c_compiler_for_a_musl_target { |ctx|
  let root = test.temp_dir(ctx, name: "musl-c-compiler")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/x86_64-linux-musl-gcc".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  fp"{tools}/rust-lld".write("#!/bin/sh\nexit 0\n", mode: 0o755)
  let repository = fs.cwd()?
  let inherited_path = env.get_or("PATH", "")?
  for probe in [
    [
      "x86_64-linux-gnu",
      "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER,CC_x86_64_unknown_linux_musl",
      "-C target-feature=+crt-static",
      "",
    ],
    [
      "x86_64-alpine-linux-musl",
      "default",
      "-C target-feature=+crt-static",
      "",
    ],
    [
      "x86_64-linux-gnu",
      "CC_x86_64_unknown_linux_musl",
      "-C target-feature=+crt-static -C link-arg=-fuse-ld=mold",
      "",
    ],
    [
      "x86_64-linux-gnu",
      "CC_x86_64_unknown_linux_musl",
      "-C target-feature=+crt-static",
      "rust-lld",
    ],
  ] {
    let script = f"""use cargo_steps
use stage as stages

let spec = stages.command(
  "build", "x86_64-unknown-linux-musl", "cargo", ["cargo", "build"], p"{root}",
  {{CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: "{probe[2]}"}},
)
if let selected = cargo_steps.musl_c_compiler_overlay(spec)? {{
  print f"{{selected.keys().join(",")}}"
}} else {{
  print "default"
}}
"""
    fp"{tools}/cc".write(
      f"""#!/bin/sh
printf '%s\\n' '{probe[0]}'
""",
      mode: 0o755,
    )
    test.expect(
      ctx,
      script,
      status: 0,
      stdout: [probe[1]],
      args: [],
      env: {
        PATH: f"{tools}:{inherited_path}",
        XSH_MODULE_PATH: fp"{repository}/dev",
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: probe[3],
      },
    )?
  }
}

test test_mold_driver_preserves_other_command_environment { |_|
  let spec = stages.command(
    "link", musl_host, "cargo", ["cargo", "build"], p"/repo",
    {
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: "/usr/local/bin/xsh-mold-linker",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: "-C link-arg=--defsym=__isoc23_sscanf=sscanf",
      XSH_OS_STRESS_REPEAT: "25",
    },
  )
  let adapted = cargo_steps.mold_driver_spec(spec)?
  assert adapted.environment.get("XSH_OS_STRESS_REPEAT")?.require(Str)? == "25"
  assert adapted.environment.get("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS")?.require(Str)? == "-C link-arg=-Wl,--defsym=__isoc23_sscanf=sscanf"
}

test test_linux_test_requires_one_harness_and_matching_target { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires Linux cargo target selection")
    return
  }

  let root = test.temp_dir(ctx, name: "cargo-test-targets")?
  let repository = fs.cwd()?
  let source = f"""
use cargo_steps
use stage as stages

let root = p"{root}"
for argv in [
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "--doc"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "--all-targets"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--no-run", "--test", "integration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--lib", "--test", "integration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration", "--test", "ambient_fs_policy"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "-p", "xsht", "--test", "integration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--test", "integration"],
  ["cargo", "test", "--target", "aarch64-unknown-linux-musl", "-p", "xsh", "--test", "integration"],
  ["cargo", "test", "-p", "xsh", "--test", "integration", "--target"],
  ["cargo", "test", "--target=x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--package=xsh-fuzz", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "-pxsh-fuzz", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration", "--test=ambient_fs_policy"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "--target=aarch64-unknown-linux-musl", "-p", "xsh", "--test", "integration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh*", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh?", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "[x]sh", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh]", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration*"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration?"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "[i]ntegration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration]"],
] {{
  let spec = stages.command("test-rust", "x86_64-unknown-linux-musl", "cargo", argv, root, {{}})
  match cargo_steps.run_test(spec) {{
    Err(error) => assert error.message == "StageError.Failed"
    Ok(_) => test.fail(f"invalid target selection was accepted: {{argv.join(" ")}}")
  }}
}}

for argv in [
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "--package", "xsh", "--test", "integration"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--lib"],
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration", "--", "--target", "x86_64-unknown-linux-musl"],
] {{
  let spec = stages.command("test-rust", "x86_64-unknown-linux-musl", "cargo", argv, root, {{}})
  match cargo_steps.run_test(spec) {{
    Err(error) => assert error.message == "StageError.MissingTool"
    Ok(_) => test.fail("a valid target selection passed without the Cargo test runner")
  }}
}}

let reserved = stages.command(
  "test-rust",
  "x86_64-unknown-linux-musl",
  "cargo",
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration"],
  root,
  {{CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUNNER: "/custom/runner"}},
)
match cargo_steps.run_test(reserved) {{
  Err(error) => assert error.message == "StageError.Failed"
  Ok(_) => test.fail("a caller-provided Cargo runner was silently overwritten")
}}
"""
  test.expect(
    ctx,
    source,
    status: 0,
    env: {
      XSH_MODULE_PATH: fp"{repository}/dev",
      XSH_DEV_BUILD_PRELOAD: "",
    },
  )?
}

test test_cargo_test_runner_hands_off_lock_and_preserves_cargo_environment { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires Linux /proc and flock")
    return
  }

  let root = test.temp_dir(ctx, name: "cargo-test-runner")?
  let repository = fs.cwd()?
  let runner = fp"{repository}/dev/cargo_test_runner.sh"
  let lock_file = fp"{root}/cargo.lock"
  let harness = fp"{root}/harness.sh"
  let log = fp"{root}/harness.log"
  let error_output = fp"{root}/runner.stderr"
  lock_file.write("")
  harness.write(
    r"""#!/bin/sh
set -eu
case " $* " in
  *' --list '*) printf '%s\n' 'tests::preserves_argv: test' '1 test, 0 benchmarks'; exit 0 ;;
esac
printf '%s\n' "${LD_PRELOAD-<unset>}" "${CARGO_MANIFEST_DIR-<unset>}" "${CARGO_PKG_NAME-<unset>}" "${CARGO_BIN_EXE_xsh-<unset>}" "$#" "$@" "${XSH_CARGO_TEST_LOCK_FILE-<unset>}" "${CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUNNER-<unset>}" "${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUNNER-<unset>}" > "$CARGO_TEST_RUNNER_LOG"
""",
    mode: 0o755,
  )
  let command = process.command_argv(
    "/usr/bin/flock",
    [
      "/usr/bin/flock", "-x", lock_file, runner, harness,
      "--exact", "tests::preserves_argv", "--test-threads=1",
    ],
    env: {
      XSH_CARGO_TEST_LOCK_FILE: lock_file,
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUNNER: runner,
      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUNNER: runner,
      CARGO_MANIFEST_DIR: "/workspace/xsh",
      CARGO_PKG_NAME: "xsh",
      CARGO_BIN_EXE_xsh: "/workspace/xsh/target/xsh",
      CARGO_TEST_RUNNER_LOG: log,
      LD_PRELOAD: "/compiler-preload.so:/inherited-runtime-preload.so",
    },
    stderr: error_output,
  )
  assert process.run(command)?.exited_with(0)
  assert log.read_lines()? == [
    "/compiler-preload.so:/inherited-runtime-preload.so", "/workspace/xsh", "xsh", "/workspace/xsh/target/xsh", "3",
    "--exact", "tests::preserves_argv", "--test-threads=1", "<unset>", "<unset>", "<unset>",
  ]

  let missing_lock = process.command_argv(
    runner,
    [runner, harness],
    env: {
      XSH_CARGO_TEST_LOCK_FILE: lock_file,
      CARGO_TEST_RUNNER_LOG: log,
    },
    stderr: error_output,
  )
  assert process.run(missing_lock)?.exited_with(125)
  assert "expected one inherited Cargo lock descriptor, found 0" in error_output.read_text()?

  let ambiguous_lock = process.command_argv(
    "/bin/sh",
    [
      "/bin/sh", "-c", "exec 3<\"$1\"; exec 4<\"$1\"; shift; exec \"$@\"",
      "sh", lock_file, runner, harness,
    ],
    env: {
      XSH_CARGO_TEST_LOCK_FILE: lock_file,
      CARGO_TEST_RUNNER_LOG: log,
    },
    stderr: error_output,
  )
  assert process.run(ambiguous_lock)?.exited_with(125)
  assert "expected one inherited Cargo lock descriptor, found 2" in error_output.read_text()?
}

test test_cargo_test_runner_rejects_a_filter_with_no_matching_tests { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires Linux flock")
    return
  }

  let root = test.temp_dir(ctx, name: "cargo-test-filter")?
  let repository = fs.cwd()?
  let runner = fp"{repository}/dev/cargo_test_runner.sh"
  let lock_file = fp"{root}/cargo.lock"
  let harness = fp"{root}/harness.sh"
  let error_output = fp"{root}/runner.stderr"
  let invocation_log = fp"{root}/invocations.log"
  let ran_marker = fp"{root}/test-body-ran"
  lock_file.write("")
  harness.write(
    f"""#!/bin/sh
set -eu
printf '%s\\n' "$*" >> "{invocation_log}"
selected=0
filter_seen=0
listing=0
help=0
for argument in "$@"; do
  case "$argument" in
    chosen) selected=1; filter_seen=1 ;;
    typo) filter_seen=1 ;;
    --list) listing=1 ;;
    --help) help=1 ;;
  esac
done
if [ "$help" -eq 1 ]; then
  printf '%s\\n' 'Usage: test-harness [OPTIONS] [FILTER]'
  exit 0
fi
if [ "$filter_seen" -eq 0 ] && [ "${{EMPTY_HARNESS-0}}" -ne 1 ]; then
  selected=1
fi
if [ "$listing" -eq 1 ]; then
  if [ "$selected" -eq 1 ]; then
    printf '%s\\n' 'tests::chosen: test' '1 test, 0 benchmarks'
  else
    printf '%s\\n' '0 tests, 0 benchmarks'
  fi
  exit 0
fi
if [ "$selected" -eq 0 ]; then
  printf '%s\\n' '0 tests, 0 benchmarks'
  exit 0
fi
: > "{ran_marker}"
""",
    mode: 0o755,
  )

  let unfiltered = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(unfiltered)?.exited_with(0)
  assert invocation_log.read_text()? == "\n"
  assert ran_marker.exists()?

  ran_marker.remove(missing_ok: false)
  invocation_log.write("")
  let unfiltered_zero = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file, EMPTY_HARNESS: "1"},
    stderr: error_output,
  )
  assert process.run(unfiltered_zero)?.exited_with(0)
  assert invocation_log.read_text()? == "\n"
  assert ! ran_marker.exists()?

  invocation_log.write("")
  let option_value_only = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--test-threads", "1"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file, EMPTY_HARNESS: "1"},
    stderr: error_output,
  )
  assert process.run(option_value_only)?.exited_with(0)
  assert invocation_log.read_text()? == "--test-threads 1\n"
  assert ! ran_marker.exists()?

  invocation_log.write("")
  let runner_arguments = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--cargo-runner-argument", "--", "--test-threads=1"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(runner_arguments)?.exited_with(0)
  assert invocation_log.read_text()? == "--cargo-runner-argument -- --test-threads=1\n"
  assert ran_marker.exists()?

  ran_marker.remove(missing_ok: false)
  invocation_log.write("")
  let metadata_list = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--list"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(metadata_list)?.exited_with(0)
  assert invocation_log.read_text()? == "--list\n"
  assert ! ran_marker.exists()?

  invocation_log.write("")
  let metadata_help = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--help"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(metadata_help)?.exited_with(0)
  assert invocation_log.read_text()? == "--help\n"
  assert ! ran_marker.exists()?

  invocation_log.write("")
  let benchmark = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--bench", "chosen"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(benchmark)?.exited_with(0)
  assert invocation_log.read_text()? == "--bench chosen\n"
  assert ran_marker.exists()?

  ran_marker.remove(missing_ok: false)
  invocation_log.write("")
  let report_time = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--report-time"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(report_time)?.exited_with(0)
  assert invocation_log.read_text()? == "--report-time\n"
  assert ran_marker.exists()?

  ran_marker.remove(missing_ok: false)
  invocation_log.write("")
  let matching = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--test-threads", "1", "--report-time", "chosen"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(matching)?.exited_with(0)
  assert invocation_log.read_text()? == "--list --test-threads 1 --report-time chosen\n--test-threads 1 --report-time chosen\n"
  assert ran_marker.exists()?

  ran_marker.remove(missing_ok: false)
  invocation_log.write("")
  let unmatched = process.command_argv(
    "/usr/bin/flock",
    ["/usr/bin/flock", "-x", lock_file, runner, harness, "--test-threads", "1", "--ensure-time", "typo"],
    env: {XSH_CARGO_TEST_LOCK_FILE: lock_file},
    stderr: error_output,
  )
  assert process.run(unmatched)?.exited_with(125)
  assert invocation_log.read_text()? == "--list --test-threads 1 --ensure-time typo\n"
  assert ! ran_marker.exists()?
  assert "no tests selected" in error_output.read_text()?
}

test test_build_steps_run_cargo_under_the_preload_and_test_runs_do_not { |ctx|
  let root = test.temp_dir(ctx, name: "preload-steps")?
  let tools = fp"{root}/tools"
  let log = fp"{root}/cargo.log"
  let library = fp"{root}/libjemalloc.so.2"
  let linker = "xsh-test-linker"
  let inherited_path = env.get_or("PATH", "")?
  library.write("")
  write_fake_toolchain(tools, log)
  let repository = fs.cwd()?
  install_cargo_test_runner(root, repository)
  let script = f"""
use context
use docs
use targets as target_policy
use test_workflows

let root = p"{root}"
let ctx: context.Context = {context_source}
docs.build_release(ctx)?
test_workflows.run_commands(test_workflows.rust_plan(ctx, test_workflows.Verification)?)?
"""
  let docs_script = f"""
use context
use docs
use targets as target_policy

let root = p"{root}"
let ctx: context.Context = {context_source}
docs.build_release(ctx)?
"""
  var expected_stdout = [
    "[docs-build target=x86_64-unknown-linux-musl] cargo build --release",
  ]
  for target in ["integration", "ambient_fs_policy", "symbol_plateau", "core_compat_boundaries", "core_compat_extra", "fs_transfer"] {
    expected_stdout += [
      f"[test-rust-{target}-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
      f"[test-rust-{target} target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    ]
  }
  expected_stdout += [
    "[test-soundness-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-soundness target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-lib-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-lib target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-xsht-unit-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-xsht-unit target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-unit-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-unit target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-raw-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-raw target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-fork-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-fork target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-global-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-allocator-global target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
  ]
  for unit in ci_shards.lint_slice_units() {
    expected_stdout += [
      f"[{unit}-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
      f"[{unit} target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    ]
  }
  expected_stdout += [
    "[test-xsht-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-xsht target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
  ]
  expected_stdout += [
    "[test-ssh-unit-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    "[test-ssh-unit target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
  ]
  for harness in test_workflows.ssh_offline_harnesses {
    expected_stdout += [
      f"[test-ssh-{harness}-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
      f"[test-ssh-{harness} target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    ]
  }
  for unit in ["test-xshi-unit", "test-xshi-cli", "test-xshi-parity", "test-xshi-preparation", @[step.stage for step in test_workflows.library_tests()]] {
    expected_stdout += [
      f"[{unit}-build target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
      f"[{unit} target=x86_64-unknown-linux-musl] cargo test --locked --profile verification",
    ]
  }
  test.expect(
    ctx,
    script,
    status: 0,
    stdout: expected_stdout,
    args: [],
    env: {
      PATH: f"{tools}:{inherited_path}",
      XSH_MODULE_PATH: fp"{repository}/dev",
      XSH_DEV_BUILD_PRELOAD: library,
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: "",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: linker,
    },
  )?
  let preloaded = f"preload={library}"
  var expected_log = [
    f"build --release --target x86_64-unknown-linux-musl -p xsh --bin xsh -p xsht --bin xsht rustflags=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol linker={linker} {preloaded}",
    f"build --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --bins -p xsht --bin xsht {preloaded}",
  ]
  for target in ["integration", "ambient_fs_policy", "symbol_plateau", "core_compat_boundaries", "core_compat_extra", "fs_transfer"] {
    expected_log += [
      f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test {target} --no-run {preloaded}",
      f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test {target} -- --skip split:: --skip runtime::coverage:: preload=",
    ]
  }
  expected_log += [
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-fuzz --test soundness --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-fuzz --test soundness preload=",
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --lib --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --lib preload=",
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --lib --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --lib preload=",
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --lib --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --lib preload=",
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test allocator --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test allocator preload=",
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test fork --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test fork preload=",
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test global --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test global preload=",
  ]
  for _ in range(ci_shards.LINT_SLICES) {
    expected_log += [
      f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --test integration {ci_shards.SPLIT_FILTER} --no-run {preloaded}",
      f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --test integration {ci_shards.SPLIT_FILTER} -- --skip syntax::formatter_is_idempotent_on_laputa_corpus --skip lint_format_invariance::formatting_preserves_lints_on_laputa_corpus --skip lint_performance::repository_lint_is_clean_within_wall_budget preload=",
    ]
  }
  expected_log += [
    f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --test integration --no-run {preloaded}",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --test integration -- --skip lint_format_invariance::layout_perturbation_preserves_lints_on_the_repository_corpus --skip syntax::formatter_is_idempotent_on_laputa_corpus --skip lint_format_invariance::formatting_preserves_lints_on_laputa_corpus --skip lint_performance::repository_lint_is_clean_within_wall_budget preload=",
  ]
  for selection in ["--lib", @[f"--test {harness}" for harness in test_workflows.ssh_offline_harnesses]] {
    expected_log += [
      f"test --locked --profile verification --target x86_64-unknown-linux-musl -p oxish-client {selection} --no-run {preloaded}",
      f"test --locked --profile verification --target x86_64-unknown-linux-musl -p oxish-client {selection} preload=",
    ]
  }
  for selection in ["-p xshi --lib", "-p xsh --test xshi_cli", "-p xsh --test xshi_parity", "-p xshi --test stdlib_preparation"] {
    let arguments = if selection == "-p xsh --test xshi_parity" { "-- --test-threads=4 " } else { "" }
    expected_log += [
      f"test --locked --profile verification --target x86_64-unknown-linux-musl {selection} --no-run {preloaded}",
      f"test --locked --profile verification --target x86_64-unknown-linux-musl {selection} {arguments}preload=",
    ]
  }
  for step in test_workflows.library_tests() {
    let selection = step.selection.join(" ")
    expected_log += [
      f"test --locked --profile verification --target x86_64-unknown-linux-musl {selection} --no-run {preloaded}",
      f"test --locked --profile verification --target x86_64-unknown-linux-musl {selection} preload=",
    ]
  }
  assert log.read_lines()? == expected_log

  # An override replaces repository defaults, so retain static musl linking and
  # both C23 aliases while selecting the Clang/mold wrapper.
  let rustflags = [
    "-Zlocation-detail=none",
    "-Zunstable-options",
    "-Cpanic=immediate-abort",
    "-C target-cpu=x86-64-v3",
    "-C target-feature=+crt-static",
    "-C linker=clang",
    "-C link-arg=-fuse-ld=mold",
    "-C link-arg=-Wl,--defsym=__isoc23_sscanf=sscanf",
    "-C link-arg=-Wl,--defsym=__isoc23_strtol=strtol",
  ].join(" ")
  log.remove(missing_ok: false)
  test.expect(
    ctx,
    docs_script,
    status: 0,
    stdout: ["[docs-build target=x86_64-unknown-linux-musl] cargo build --release"],
    args: [],
    env: {
      PATH: f"{tools}:{inherited_path}",
      XSH_MODULE_PATH: fp"{repository}/dev",
      XSH_DEV_BUILD_PRELOAD: "",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: rustflags,
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: "clang",
    },
  )?
  assert log.read_lines()? == [
    f"build --release --target x86_64-unknown-linux-musl -p xsh --bin xsh -p xsht --bin xsht rustflags={rustflags} linker=clang preload=",
  ]

  log.remove(missing_ok: false)
  test.expect(
    ctx,
    docs_script,
    status: 0,
    stdout: ["[docs-build target=x86_64-unknown-linux-musl] cargo build --release"],
    args: [],
    env: {
      PATH: f"{tools}:{inherited_path}",
      XSH_MODULE_PATH: fp"{repository}/dev",
      XSH_DEV_BUILD_PRELOAD: "",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: "",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: "",
    },
  )?
  assert log.read_lines()? == [
    "build --release --target x86_64-unknown-linux-musl -p xsh --bin xsh -p xsht --bin xsht rustflags=-C target-feature=+crt-static -C link-arg=-fuse-ld=mold -C link-arg=-Wl,--defsym=__isoc23_sscanf=sscanf -C link-arg=-Wl,--defsym=__isoc23_strtol=strtol linker= preload=",
  ]

  log.remove(missing_ok: false)
  test.expect(
    ctx,
    script,
    status: 0,
    args: [],
    env: {
      PATH: f"{tools}:{inherited_path}",
      XSH_MODULE_PATH: fp"{repository}/dev",
      XSH_DEV_BUILD_PRELOAD: "",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: "",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: linker,
    },
  )?
  assert log.read_lines()? == [
    f"build --release --target x86_64-unknown-linux-musl -p xsh --bin xsh -p xsht --bin xsht rustflags=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol linker={linker} preload=",
    "build --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --bins -p xsht --bin xsht preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test integration -- --skip split:: --skip runtime::coverage:: preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test ambient_fs_policy -- --skip split:: --skip runtime::coverage:: preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test symbol_plateau -- --skip split:: --skip runtime::coverage:: preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test core_compat_boundaries -- --skip split:: --skip runtime::coverage:: preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test core_compat_extra -- --skip split:: --skip runtime::coverage:: preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test fs_transfer -- --skip split:: --skip runtime::coverage:: preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-fuzz --test soundness preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --lib preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --lib preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --lib preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test allocator preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test fork preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh-allocator --test global preload=",
    @[
      f"test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --test integration {ci_shards.SPLIT_FILTER} -- --skip syntax::formatter_is_idempotent_on_laputa_corpus --skip lint_format_invariance::formatting_preserves_lints_on_laputa_corpus --skip lint_performance::repository_lint_is_clean_within_wall_budget preload="
      for _ in range(ci_shards.LINT_SLICES)
    ],
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsht --test integration -- --skip lint_format_invariance::layout_perturbation_preserves_lints_on_the_repository_corpus --skip syntax::formatter_is_idempotent_on_laputa_corpus --skip lint_format_invariance::formatting_preserves_lints_on_laputa_corpus --skip lint_performance::repository_lint_is_clean_within_wall_budget preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p oxish-client --lib preload=",
    @[f"test --locked --profile verification --target x86_64-unknown-linux-musl -p oxish-client --test {harness} preload=" for harness in test_workflows.ssh_offline_harnesses],
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xshi --lib preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test xshi_cli preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xsh --test xshi_parity -- --test-threads=4 preload=",
    "test --locked --profile verification --target x86_64-unknown-linux-musl -p xshi --test stdlib_preparation preload=",
    @[f"test --locked --profile verification --target x86_64-unknown-linux-musl {step.selection.join(" ")} preload=" for step in test_workflows.library_tests()],
  ]
}

test test_cargo_test_unlocks_only_when_the_harness_starts { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires Linux flock")
    return
  }

  let root = test.temp_dir(ctx, name: "cargo-shared-lock")?
  let tools = fp"{root}/tools"
  let library = fp"{root}/libjemalloc.so.2"
  let repository = fs.cwd()?
  let lock_file = fp"{root}/.work/consolidation/infra/cargo.lock"
  let first_script = fp"{root}/first.xsh"
  let second_script = fp"{root}/second.xsh"
  let xsh = ctx.xsh_bin

  tools.mkdir()
  library.write("")
  fp"{tools}/rustc".write(
    "#!/bin/sh\nprintf '%s\\n' 'host: x86_64-unknown-linux-musl'\n",
    mode: 0o755,
  )
  install_cargo_test_runner(root, repository)
  fp"{tools}/flock".write(
    """#!/bin/sh
if [ "$1" = "-u" ]; then
  exec /usr/bin/flock "$@"
fi
: > "$LOCK_TEST_DIR/$LOCK_TEST_ROLE.flock"
if [ "$LOCK_TEST_ROLE" = "second" ]; then
  if /usr/bin/flock -n "$LOCK_TEST_LOCK" /bin/true; then
    : > "$LOCK_TEST_DIR/second-unlocked"
  else
    : > "$LOCK_TEST_DIR/second-locked"
  fi
fi
exec /usr/bin/flock "$@"
""",
    mode: 0o755,
  )
  fp"{tools}/cargo".write(
    """#!/bin/sh
set -eu
case " $* " in
  *' --no-run '*)
    : > "$LOCK_TEST_DIR/first-build-cargo"
    if /usr/bin/flock -n "$LOCK_TEST_LOCK" /bin/true; then
      : > "$LOCK_TEST_DIR/first-build-unlocked"
    else
      : > "$LOCK_TEST_DIR/first-build-locked"
    fi
    ;;
  *' test '*)
    : > "$LOCK_TEST_DIR/first-runtime-cargo"
    if /usr/bin/flock -n "$LOCK_TEST_LOCK" /bin/true; then
      : > "$LOCK_TEST_DIR/first-runtime-unlocked"
    else
      : > "$LOCK_TEST_DIR/first-runtime-locked"
    fi
    exec "$CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUNNER" "$LOCK_TEST_HARNESS"
    ;;
  *)
    : > "$LOCK_TEST_DIR/second.cargo"
    ;;
esac
""",
    mode: 0o755,
  )
  let harness = fp"{root}/harness.sh"
  harness.write(
    r"""#!/bin/sh
set -eu
: > "$LOCK_TEST_DIR/harness-entered"
while [ ! -e "$LOCK_TEST_DIR/first.gate" ]; do sleep 0.01; done
""",
    mode: 0o755,
  )

  let first_source = f"""
use cargo_steps
use stage as stages

let root = p"{root}"
let spec = stages.command("lock-first", "x86_64-unknown-linux-musl", "cargo",
  ["cargo", "test", "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--test", "integration", "--target-dir", "target-a"], root,
  {{LOCK_TEST_DIR: "{root}", LOCK_TEST_LOCK: "{lock_file}", LOCK_TEST_ROLE: "first", LOCK_TEST_HARNESS: "{harness}"}})
cargo_steps.run_test(spec)?
"""
  let second_source = f"""
use cargo_steps
use stage as stages

let root = p"{root}"
let spec = stages.command("lock-second", "x86_64-unknown-linux-musl", "cargo", ["cargo", "build", "--target", "x86_64-unknown-linux-musl", "--target-dir", "target-b"], root,
  {{LOCK_TEST_DIR: "{root}", LOCK_TEST_LOCK: "{lock_file}", LOCK_TEST_ROLE: "second"}})
cargo_steps.run_build(spec)?
"""
  first_script.write(f"#!{xsh}\n{first_source}", mode: 0o755)
  second_script.write(f"#!{xsh}\n{second_source}", mode: 0o755)
  let orchestration = fp"{root}/run-concurrent.sh"
  orchestration.write(
    f"""#!/bin/sh
set -eu
export PATH="{tools}:$PATH"
export XSH_MODULE_PATH="{repository}/dev"
export XSH_DEV_BUILD_PRELOAD="{library}"
"{first_script}" &
first_pid=$!
attempt=0
while [ ! -f "{root}/harness-entered" ]; do
  attempt=$((attempt + 1))
  if [ "$attempt" -ge 3000 ]; then
    : > "{root}/first.gate"
    wait "$first_pid" || true
    exit 1
  fi
  sleep 0.01
done
"{second_script}" &
second_pid=$!
attempt=0
while [ ! -f "{root}/second-locked" ] && [ ! -f "{root}/second-unlocked" ]; do
  attempt=$((attempt + 1))
  if [ "$attempt" -ge 3000 ]; then
    : > "{root}/first.gate"
    wait "$first_pid" || true
    wait "$second_pid" || true
    exit 1
  fi
  sleep 0.01
done
if [ ! -f "{root}/second-unlocked" ] || [ -f "{root}/second-locked" ]; then
  : > "{root}/first.gate"
  wait "$first_pid" || true
  wait "$second_pid" || true
  exit 1
fi
attempt=0
while [ ! -f "{root}/second.cargo" ]; do
  attempt=$((attempt + 1))
  if [ "$attempt" -ge 3000 ]; then
    : > "{root}/first.gate"
    wait "$first_pid" || true
    wait "$second_pid" || true
    exit 1
  fi
  sleep 0.01
done
: > "{root}/second-entered-while-harness-held"
: > "{root}/first.gate"
wait "$first_pid"
wait "$second_pid"
""",
    mode: 0o755,
  )

  run /bin/sh $orchestration
  assert fp"{root}/first-build-cargo".exists()?
  assert fp"{root}/first-build-locked".exists()?
  assert ! fp"{root}/first-build-unlocked".exists()?
  assert fp"{root}/first-runtime-cargo".exists()?
  assert fp"{root}/first-runtime-locked".exists()?
  assert ! fp"{root}/first-runtime-unlocked".exists()?
  assert fp"{root}/harness-entered".exists()?
  assert fp"{root}/second.cargo".exists()?
  assert fp"{root}/second-unlocked".exists()?
  assert ! fp"{root}/second-locked".exists()?
  assert fp"{root}/second-entered-while-harness-held".exists()?
}
