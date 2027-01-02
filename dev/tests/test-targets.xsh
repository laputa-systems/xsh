use context as lifecycle
use coverage as coverage_workflow
use docker as docker_workflows
use env
use fixtures
use release as releases
use stage as stages
use targets as target_policy
use test_workflows as workflows
use unix

proc install_split_wrapper(root: Path) [fs, error] {
  fp"{root}/dev/tests".mkdir()
  fp"{root}/dev/tests/split-docker.sh".write("#!/bin/sh\nshift 2\nexec \"$@\"\n", mode: 0o755)
}

test test_linux_docker_workflows_prepare_host_writable_scratch { |ctx|
  let root = test.temp_dir(ctx, name: "linux-docker-scratch")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  for operation in ["test-linux", "test-linux-ci", "test-linux-split", "test-linux-ci-split"] {
    let checkout = fp"{root}/{operation}"
    checkout.mkdir()
    install_split_wrapper(checkout)
    let probe = fp"{checkout}/.work/tmp/probe"
    fp"{tools}/docker".write(f"""#!{ctx.xsh_bin}
if args[0] == "run" {{
  p"{probe}".write("writable")?
}}
""", mode: 0o755)
    env ({PATH: tools, XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "fixture", XSH_CODEGEN: "llvm"}) {
      docker_workflows.run_internal({...fixtures.linux_context(checkout)?, host_arch: target_policy.Aarch64}, operation, false, [])
    }
    assert probe.read_text()? == "writable"
    assert fs.stat(probe.parent())?.uid == unix.id()?.euid
  }
}

test test_distribution_selects_allocator_without_sharing_native_test_features {
  assert target_policy.distribution_features == "xsh/net xsh/ssh xsh/tools xsh/allocator-bun"
  assert target_policy.distribution_test_features == "xsht/native-tests,xsht/allocator-bun"
}

test test_supported_target_records_and_default {
  assert target_policy.default_triple == "x86_64-unknown-linux-musl"
  assert target_policy.host_default_triple(target_policy.Linux, target_policy.X86_64)? == "x86_64-unknown-linux-musl"
  assert target_policy.host_default_triple(target_policy.Linux, target_policy.Aarch64)? == "aarch64-unknown-linux-musl"
  assert target_policy.host_default_triple(target_policy.Darwin, target_policy.Aarch64)? == "aarch64-apple-darwin"
  match target_policy.host_default_triple(target_policy.Darwin, target_policy.X86_64) {
    Ok(_) => test.fail("unsupported host default resolved")
    Err(error) => assert error.message == "TargetError.Unsupported"
  }

  let x86 = target_policy.resolve("x86_64-unknown-linux-musl")?
  let arm = target_policy.resolve("aarch64-unknown-linux-musl")?
  let darwin = target_policy.resolve("aarch64-apple-darwin")?
  assert x86.docker_platform == "linux/amd64"
  assert x86.elf_machine == "Advanced Micro Devices X86-64"
  assert arm.docker_platform == "linux/arm64"
  assert arm.elf_machine == "AArch64"
  assert darwin.executable_format == "Mach-O"
  assert "target-cpu=apple-m1" in darwin.cpu_rustflags
}

test test_host_classification {
  assert target_policy.host_os("Linux")? == "linux"
  assert target_policy.host_os("Darwin")? == "darwin"
  assert target_policy.host_arch("amd64")? == "x86_64"
  assert target_policy.host_arch("arm64")? == "aarch64"
  match target_policy.host_arch("mips64") {
    Ok(_) => test.fail("unsupported host architecture resolved")
    Err(error) => assert error.message == "TargetError.Unsupported"
  }
}

test test_target_flags_native_selection_and_coverage_backend_policy {
  let x86_env = target_policy.distribution_env(
    target_policy.resolve("x86_64-unknown-linux-musl")?,
    "-C debuginfo=1",
    "-O2",
    "26.0",
  )?
  let arm_env = target_policy.distribution_env(target_policy.resolve("aarch64-unknown-linux-musl")?, "", "", "26.0")?
  let darwin_env = target_policy.distribution_env(
    target_policy.resolve("aarch64-apple-darwin")?,
    "-C debuginfo=1",
    "",
    "27.0",
  )?
  let x86_target = target_policy.resolve("x86_64-unknown-linux-musl")?
  let darwin_target = target_policy.resolve("aarch64-apple-darwin")?
  assert "-C debuginfo=1" in x86_env.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "target-cpu=x86-64-v3" in x86_env.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-march=x86-64-v3" in x86_env.CFLAGS_x86_64_unknown_linux_musl.require(Str)?
  assert "target-cpu=generic -C target-feature=+aes,+sha2" in arm_env.CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-C link-arg=--build-id=sha1" in x86_env.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-C link-arg=--build-id=sha1" in arm_env.CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-C link-arg=--icf=safe" in x86_env.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-C link-arg=--icf=safe" in arm_env.CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-Cforce-unwind-tables=no" in x86_env.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-fno-unwind-tables" in x86_env.CFLAGS_x86_64_unknown_linux_musl.require(Str)?
  assert "-Cforce-unwind-tables=no" in arm_env.CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require(Str)?
  assert "-fno-unwind-tables" in arm_env.CFLAGS_aarch64_unknown_linux_musl.require(Str)?
  assert "unwind" not in darwin_env.CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS.require(Str)?
  assert "icf" not in darwin_env.CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS.require(Str)?
  assert "build-id" not in darwin_env.CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS.require(Str)?
  let driver_flags = target_policy.mold_driver_rustflags(x86_env.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS.require()?)
  assert "-C link-arg=-Wl,--build-id=sha1" in driver_flags and "-C link-arg=-Wl,--icf=safe" in driver_flags and "link-arg=--" not in driver_flags, driver_flags
  assert darwin_env.MACOSX_DEPLOYMENT_TARGET == "27.0"
  assert darwin_env.XSH_DEV_LINKER == "lld"
  assert "linker=rust-lld" not in darwin_env.CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS.require(Str)?
  assert target_policy.native_execution(x86_target, target_policy.Linux, target_policy.X86_64)
  assert ! target_policy.native_execution(x86_target, target_policy.Darwin, target_policy.X86_64)
  assert ! target_policy.native_execution(darwin_target, target_policy.Linux, target_policy.Aarch64)
  assert coverage_workflow.backend_name(coverage_workflow.automatic_backend()) == "docker"
  assert coverage_workflow.docker_target_triple(target_policy.Aarch64, "") == "aarch64-unknown-linux-musl"
  assert coverage_workflow.docker_target_triple(target_policy.X86_64, "") == "x86_64-unknown-linux-musl"
  assert coverage_workflow.docker_target_triple(target_policy.Aarch64, "x86_64-unknown-linux-musl") == "x86_64-unknown-linux-musl"
}

test test_portable_build_changes_only_the_processor_flags_and_the_cargo_target_directory {
  let standard = target_policy.resolve("x86_64-unknown-linux-musl")?
  let portable = target_policy.portable(standard)?
  assert {...portable, cpu_rustflags: standard.cpu_rustflags, cpu_cflags: standard.cpu_cflags} == standard
  let standard_env = target_policy.distribution_env(standard, "", "", "")?.require(Map[Str])?
  let portable_env = target_policy.distribution_env(portable, "", "", "")?.require(Map[Str])?
  assert portable_env == {
    CFLAGS_x86_64_unknown_linux_musl: standard_env["CFLAGS_x86_64_unknown_linux_musl"]
      .replace("-march=x86-64-v3", with: "-march=x86-64"),
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: standard_env["CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"]
      .replace("target-cpu=x86-64-v3", with: "target-cpu=x86-64"),
  }.require(Map[Str])?
  match target_policy.portable(target_policy.resolve("aarch64-unknown-linux-musl")?) {
    Ok(_) => test.fail("an ARM target has a portable x86-64 build")
    Err(cause) => assert cause.message == "TargetError.Unsupported"
  }

  let root = fs.cwd()?
  env ({TARGET: standard.triple, CARGO_TARGET_DIR: "", XSH_PORTABLE: ""}) {
    let selected = lifecycle.create()?
    assert selected.target == standard and selected.target_dir == fp"{root}/target"
    let argv = docker_workflows.internal_argv(selected, "xsh-test", "linux/amd64", "dist", false, 501, 20, "", [])?
    assert [word for word in argv if "XSH_PORTABLE" in word] == []
  }
  env ({TARGET: standard.triple, CARGO_TARGET_DIR: "", XSH_PORTABLE: "1"}) {
    let selected = lifecycle.create()?
    assert selected.target == portable and selected.target_dir == fp"{root}/target/portable"
    let argv = docker_workflows.internal_argv(selected, "xsh-test", "linux/amd64", "dist", false, 501, 20, "", [])?
    assert "XSH_PORTABLE=1" in argv and f"{root}/target/portable:/work/target" in argv
  }
}

test test_musl_c_compiler_selection_covers_the_native_linux_targets {
  if let x86 = target_policy.musl_c_compiler("x86_64-unknown-linux-musl") {
    assert x86.tool == "x86_64-linux-musl-gcc"
    assert x86.variable == "CC_x86_64_unknown_linux_musl"
    assert x86.linker_variable == "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER"
    assert x86.rustflags_variable == "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"
  } else {
    test.fail("x86-64 musl target has no C compiler")
  }

  if let arm = target_policy.musl_c_compiler("aarch64-unknown-linux-musl") {
    assert arm.tool == "aarch64-linux-musl-gcc"
    assert arm.variable == "CC_aarch64_unknown_linux_musl"
    assert arm.linker_variable == "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER"
    assert arm.rustflags_variable == "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"
  } else {
    test.fail("aarch64 musl target has no C compiler")
  }

  assert target_policy.musl_c_compiler("aarch64-apple-darwin") == null
  assert target_policy.musl_c_compiler("x86_64-unknown-linux-gnu") == null
}

test test_profiling_build_argv_and_environment_are_isolated {
  let target_dir = "/repo/.work/tmp/profiling-target"
  assert target_policy.profiling_argv("x86_64-unknown-linux-musl")? == [
    "cargo",
    "build",
    "--locked",
    "--profile",
    "profiling",
    "--target",
    "x86_64-unknown-linux-musl",
    "-p",
    "xsh",
    "--bin",
    "xsh",
    "-p",
    "xsht",
    "--bin",
    "xsht",
  ]
  let x86 = target_policy.profiling_environment("x86_64-unknown-linux-musl", target_dir)?
  assert x86.CARGO_TARGET_DIR == target_dir
  assert (x86.keys() |> sort()) == ["CARGO_TARGET_DIR", "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"]
  assert x86.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS == f"{target_policy.host_driver_rustflags} -C force-frame-pointers=yes"

  let arm = target_policy.profiling_environment("aarch64-unknown-linux-musl", target_dir)?
  assert arm.CARGO_TARGET_DIR == target_dir
  assert (arm.keys() |> sort()) == ["CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS", "CARGO_TARGET_DIR"]
  assert arm.CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS == f"{target_policy.host_driver_rustflags} -C force-frame-pointers=yes"
}

test test_docker_argv_is_direct_and_carries_mount_environment_policy {
  let ctx = fixtures.linux_aarch64_context(p"/repo", "dev")?
  let argv = docker_workflows.internal_argv(
    ctx,
    "xsh-test",
    "linux/arm64",
    "test-linux",
    true,
    501,
    20,
    "25",
    [],
  )?
  assert argv[0] == "docker"
  assert "--init" in argv
  assert "--privileged" in argv
  assert "/tmp:rw,nodev,exec,mode=1777" in argv
  assert "/repo:/work" in argv
  assert "/repo/target/linux-test:/work/target" in argv
  assert "TARGET=aarch64-unknown-linux-musl" in argv
  assert "DIST_PROFILE=dev" in argv
  assert "XSH_OS_STRESS_REPEAT=25" in argv
  assert "dev/main.xsh" in argv
  assert "sh" not in argv
  assert "-c" not in argv
  assert "--cpus=0.01" not in argv
  assert "--memory=1g" not in argv
  assert "--memory-swap=1g" not in argv
}

test test_docker_argv_passes_the_dist_source_identity_into_the_container {
  let ctx = fixtures.linux_aarch64_context(p"/repo", "dist")?
  let revision = "0123456789abcdef0123456789abcdef01234567"
  let with_identity = docker_workflows.internal_argv(ctx, "xsh-test", "linux/arm64", "dist", false, 501, 20, "", [],
    assignments: [f"XSH_SOURCE_REVISION={revision}", "XSH_SOURCE_DIRTY=1"])?
  assert f"XSH_SOURCE_REVISION={revision}" in with_identity
  assert "XSH_SOURCE_DIRTY=1" in with_identity
  let without = docker_workflows.internal_argv(ctx, "xsh-test", "linux/arm64", "dist", false, 501, 20, "", [])?
  assert [word for word in without if word.starts_with("XSH_SOURCE_")] == []
}

test test_dist_source_identity_is_read_from_the_environment_only {
  env ({XSH_SOURCE_REVISION: "0123456789abcdef0123456789abcdef01234567", XSH_SOURCE_DIRTY: ""}) {
    assert docker_workflows.dist_source_identity()? == ["XSH_SOURCE_REVISION=0123456789abcdef0123456789abcdef01234567"]
  }
  env ({XSH_SOURCE_REVISION: "", XSH_SOURCE_DIRTY: ""}) {
    assert docker_workflows.dist_source_identity()? == []
  }
}

test test_docker_argv_applies_split_resource_limits_before_the_image { |ctx|
  for profile in ["verification", "release"] {
    let linux_ctx = fixtures.linux_aarch64_context(p"/repo", profile)?
    for operation in ["test-linux-split", "test-linux-ci-split"] {
      let argv = docker_workflows.internal_argv(
        linux_ctx,
        "xsh-test",
        "linux/arm64",
        operation,
        true,
        501,
        20,
        "",
        [],
      )?
      var image_seen = false
      let docker_options_before_image = collect {
        for argument in argv {
          if argument == "xsh-test" {
            image_seen = true
            break
          }
          yield argument
        }
      }
      assert image_seen
      assert "--cpus=0.01" not in docker_options_before_image
      assert "PATH=/work/dev/tests/split-bin:/usr/local/bin:/root/.cargo/bin:/usr/local/sbin:/usr/sbin:/usr/bin:/sbin:/bin:/opt/laputa/bin" in docker_options_before_image
      assert "--memory=1g" in docker_options_before_image
      assert "--memory-swap=1g" in docker_options_before_image
      assert "/tmp:rw,nodev,exec,mode=1777" in docker_options_before_image
      assert argv[-5] == f"/work/target/{linux_ctx.target.triple}/{profile}/xsh"
      assert argv[-4..] == ["dev/main.xsh", "--", "internal", operation]
    }
  }
  let root = test.temp_dir(ctx, name: "split-quota-handshake")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  let log = fp"{root}/docker-log"
  fp"{tools}/docker".write("#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$DOCKER_LOG\"\n", mode: 0o755)
  let container = fp"{root}/container"
  container.write("#!/bin/sh\nprintf '%s' fake-id > \"$1/id\"\n: > \"$1/ready\"\nwhile [ ! -e \"$1/go\" ]; do /bin/sleep 0.01; done\n", mode: 0o755)
  let wrapper = fp"{fs.cwd()?}/dev/tests/split-docker.sh"
  let status = process.run(process.command_argv(wrapper,
    [wrapper, fp"{root}/id", root, container, root],
    env: {PATH: f"{tools}:/bin:/usr/bin", DOCKER_LOG: log}))?
  assert status.ok
  assert log.read_lines()? == ["update", "--cpus=0.01", "fake-id"]
  assert fp"{root}/go".exists()?
}

test test_dist_native_tests_run_the_shipped_xsh_from_the_host_target_mount {
  let ctx = fixtures.linux_context(p"/repo", "dist")?
  let argv = docker_workflows.internal_argv(ctx, "xsh-test", "linux/amd64", "test-linux-ci", true, 1000, 1000, "", [])?
  assert "/repo/target:/work/target" in argv
  assert "/repo/target/linux-test:/work/target" not in argv
  assert "DIST_PROFILE=dist" in argv
  assert argv[argv.len() - 5..] == [
    "/work/target/x86_64-unknown-linux-musl/dist/xsh",
    "dev/main.xsh",
    "--",
    "internal",
    "test-linux-ci",
  ]
  assert "cargo" not in argv
  let split = fixtures.linux_context(p"/repo", "verification")?
  let split_argv = docker_workflows.internal_argv(split, "xsh-test", "linux/amd64", "test-linux-ci-split", true, 1000, 1000, "", [])?
  assert "/repo/target/linux-test:/work/target" in split_argv
  assert split_argv[split_argv.len() - 5..] == [
    "/work/target/x86_64-unknown-linux-musl/verification/xsh",
    "dev/main.xsh",
    "--",
    "internal",
    "test-linux-ci-split",
  ]
  let prepare_argv = docker_workflows.internal_argv(split, "xsh-test", "linux/amd64", "test-linux-ci-split-build", false, 1000, 1000, "", [])?
  assert "/repo/target:/work/dist-target:ro" in prepare_argv
  assert "/repo/target/linux-test:/work/target" in prepare_argv
  assert prepare_argv[prepare_argv.len() - 5..] == [
    "/work/dist-target/x86_64-unknown-linux-musl/dist/xsh",
    "dev/main.xsh",
    "--",
    "internal",
    "test-linux-ci-split-build",
  ]
}

test test_linux_dist_tests_run_shipped_products_and_prepare_only_split { |ctx|
  let root = test.temp_dir(ctx, name: "dist-linux-sequence")?
  install_split_wrapper(root)
  fp"{root}/dev/musl-linker.sh".write(fp"{fs.cwd()?}/dev/musl-linker.sh".read_bytes()?, mode: 0o755)
  let tools = fp"{root}/tools"
  tools.mkdir()
  let log = fp"{root}/docker.log"
  fp"{tools}/docker".write(
    f"""#!{ctx.xsh_bin}
let previous = if p"{log}".exists()? {{ p"{log}".read_text()? }} else {{ "" }}
p"{log}".write(previous + args.join("|") + "\\n")?
""",
    mode: 0o755,
  )
  let workflow = {...fixtures.linux_context(root, "dist")?, target_dir: fp"{root}/target"}
  let inherited_path = env.get_or("PATH", "")?
  env ({
    PATH: f"{tools}:{inherited_path}",
    XSH_TEST_IMAGE_BUILD: "0",
    XSH_TEST_IMAGE: "fixture",
    XSH_CODEGEN: "llvm",
    DIST_PROFILE: "dist",
  }) {
    workflows.linux_test(workflow, true)
  }
  let runs = [line.split("|") for line in log.read_lines()? if line.starts_with("run|")]
  assert runs.len() == 3
  let target = workflow.target_dir.display()
  assert "DIST_PROFILE=verification" in runs[0]
  assert f"{target}/linux-test:/work/target" in runs[0]
  assert f"{target}:/work/dist-target:ro" in runs[0]
  assert runs[0][-1] == "test-linux-ci-split-build"
  assert "DIST_PROFILE=dist" in runs[1]
  assert f"{target}:/work/target" in runs[1]
  assert runs[1][-1] == "test-linux-ci"
  assert runs[1][-5] == "/work/target/x86_64-unknown-linux-musl/dist/xsh"
  assert "DIST_PROFILE=verification" in runs[2]
  assert f"{target}/linux-test:/work/target" in runs[2]
  assert runs[2][-1] == "test-linux-ci-split"
}

test test_linux_test_docker_argv_isolates_products_and_keeps_registry_cache {
  let ctx = {
    ...fixtures.linux_context(p"/repo", "verification")?,
    target_dir: p"/repo/custom-target",
  }
  for operation in ["test-linux", "test-linux-ci", "test-linux-split", "test-linux-ci-split"] {
    let argv = docker_workflows.internal_argv(
      ctx,
      "xsh-test",
      "linux/amd64",
      operation,
      true,
      1000,
      1000,
      "",
      [],
    )?
    assert "/repo/custom-target/linux-test:/work/target" in argv
    assert "CARGO_TARGET_DIR=/work/target" in argv
    assert "xsh-cargo-registry:/root/.cargo/registry" in argv
    assert argv[-1] == operation
  }

  let gate = docker_workflows.internal_argv(
    ctx, "xsh-test", "linux/amd64", "gate-lane", false, 1000, 1000, "", [],
  )?
  assert "/repo/custom-target:/work/target" in gate
  assert "/repo/custom-target/linux-test:/work/target" not in gate
}

test test_linux_ci_maps_requested_architecture_and_isolates_host_products { |ctx|
  let root = test.temp_dir(ctx, name: "linux-test-product-isolation")?
  install_split_wrapper(root)
  let tools = fp"{root}/tools"
  tools.mkdir()
  let log = fp"{root}/docker.log"
  fp"{tools}/docker".write(
    f"""#!{ctx.xsh_bin}
let log = p"{log}"
let previous = if log.exists()? {{ log.read_text()? }} else {{ "" }}
log.write(previous + args.join("|") + "\\n")?
""",
    mode: 0o755,
  )
  let mac_arm = {
    ...fixtures.darwin_context(root, "dist")?,
    target_dir: fp"{root}/host-target-mac",
  }
  let arm_target = target_policy.resolve("aarch64-unknown-linux-musl")?
  let linux_arm_override = {
    ...fixtures.linux_context(root, "dist")?,
    host_arch: target_policy.X86_64,
    target: arm_target,
    target_dir: fp"{root}/host-target-arm",
  }
  let x86_target = target_policy.resolve("x86_64-unknown-linux-musl")?
  let mac_x86_override = {
    ...fixtures.darwin_context(root, "dist")?,
    target: x86_target,
    target_dir: fp"{root}/host-target-x86",
  }
  let inherited_path = env.get_or("PATH", "")?
  env ({PATH: f"{tools}:{inherited_path}", XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "xsh-test:linux-isolation", DIST_PROFILE: "release", XSH_CODEGEN: "llvm"}) {
    workflows.linux_test(mac_arm, true)
    workflows.linux_test(linux_arm_override, true)
    workflows.linux_test(mac_x86_override, true)
  }

  let commands = log.read_lines()?.collect()
  assert commands.len() == 12
  let cases = [
    {
      run: commands[1].split("|"),
      target: "aarch64-unknown-linux-musl",
      platform: "linux/arm64",
      host_target: mac_arm.target_dir,
    },
    {
      run: commands[5].split("|"),
      target: "aarch64-unknown-linux-musl",
      platform: "linux/arm64",
      host_target: linux_arm_override.target_dir,
    },
    {
      run: commands[9].split("|"),
      target: "x86_64-unknown-linux-musl",
      platform: "linux/amd64",
      host_target: mac_x86_override.target_dir,
    },
  ]
  for case in cases {
    assert case.run[0..5] == ["run", "--rm", "--init", "--platform", case.platform]
    assert f"{case.host_target}/linux-test:/work/target" in case.run
    assert "CARGO_TARGET_DIR=/work/target" in case.run
    assert "xsh-cargo-registry:/root/.cargo/registry" in case.run
    assert f"TARGET={case.target}" in case.run
    assert "DIST_PROFILE=release" in case.run
    assert "--target" in case.run
    assert case.target in case.run
    assert case.run[-1] == "test-linux-ci"
  }
  assert commands[3].split("|")[-1] == "test-linux-ci-split"
  assert commands[7].split("|")[-1] == "test-linux-ci-split"
  assert commands[11].split("|")[-1] == "test-linux-ci-split"
  assert fp"{mac_arm.target_dir}/linux-test".exists()?
  assert fp"{linux_arm_override.target_dir}/linux-test".exists()?
  assert fp"{mac_x86_override.target_dir}/linux-test".exists()?
  let uid = unix.id()?.uid
  let gid = unix.id()?.gid
  for directory in [
    fp"{mac_arm.target_dir}/linux-test",
    fp"{linux_arm_override.target_dir}/linux-test",
    fp"{mac_x86_override.target_dir}/linux-test",
  ] {
    assert directory.metadata()?.uid == uid
    assert directory.metadata()?.gid == gid
  }
}

test test_release_names_and_core_paths_are_deterministic {
  assert target_policy.release_suffix("x86_64-unknown-linux-musl")? == "x86_64-linux-musl"
  assert target_policy.release_suffix("aarch64-unknown-linux-musl")? == "aarch64-linux-musl"
  assert target_policy.release_suffix("aarch64-apple-darwin")? == "aarch64-apple-darwin"
  assert releases.core_install_path(p"bin/hello.xsh") == "core/bin/hello"
  assert releases.core_install_path(p"top.xsh") == "core/top"
  assert releases.core_install_path(p"system-report.xsh") == "core/system-report"
  assert releases.core_install_path(p"bin/report.xsh-helper.xsh") == "core/bin/report.xsh-helper"
  assert releases.core_install_path(p"lib/auth.xsh") == "core/lib/auth.xsh"
}

test test_core_archive_stages_command_and_library_paths { |ctx|
  let root = test.temp_dir(ctx, name: "core-archive")?
  fp"{root}/core".mkdir()
  fp"{root}/core/bin".mkdir()
  fp"{root}/core/lib".mkdir()
  fp"{root}/core/tests".mkdir()
  fp"{root}/core/bin/report.xsh-helper.xsh".write("""print "command"
""")
  fp"{root}/core/lib/report.xsh-helper.xsh".write("""print "library"
""")
  fp"{root}/core/tests/ignored.xsh".write("""print "test"
""")
  let release_ctx = fixtures.linux_context(root, "dev")?
  releases.package_core(release_ctx, "fixture")
  let archive_path = fp"{root}/dist/core-fixture.tar.xz"
  let entries = archive.list(archive_path, .Tar)?.collect()
  let members = entries |> map .path.display()
  assert members.len() == 4
  assert "core/bin/report.xsh-helper" in members
  assert "core/lib/report.xsh-helper.xsh" in members
  assert "core/applets.json" in members
  assert "core/xsht-config.ini" in members
  assert ((entries |> where .path == "core/bin/report.xsh-helper")[0].mode ?? 0).bit_and(0o777) == 0o755
  assert ((entries |> where .path == "core/lib/report.xsh-helper.xsh")[0].mode ?? 0).bit_and(0o777) == 0o644
  assert ((entries |> where .path == "core/applets.json")[0].mode ?? 0).bit_and(0o777) == 0o644
  let extracted = fp"{root}/extracted"
  archive.extract(archive_path, extracted, .Tar)
  assert fp"{extracted}/core/bin/report.xsh-helper".read_text()? == """print "command"
"""
  assert fp"{extracted}/core/lib/report.xsh-helper.xsh".read_text()? == """print "library"
"""
  assert ! fp"{extracted}/core/tests/ignored".exists()?
  assert """  core-fixture.tar.xz
""" in fp"{root}/dist/core-fixture.sha256".read_text()?
}

test test_core_archive_commands_preserve_arguments_and_resolve_adjacent_libraries { |ctx|
  let root = test.temp_dir(ctx, name: "core-archive-execution")?
  let repository = fs.cwd()?
  fp"{root}/core/lib".mkdir()
  for source in ["echo.xsh", "expr.xsh", "lib/gnu.xsh"] {
    fp"{root}/core/{source}".write(fp"{repository}/core/{source}".read_bytes()?)
  }
  let release_ctx = fixtures.linux_context(root, "dev")?
  releases.package_core(release_ctx, "execution")
  let extracted = fp"{root}/extracted"
  archive.extract(fp"{root}/dist/core-execution.tar.xz", extracted, .Tar)
  let echo_argv = [ctx.xsh_bin.display(), fp"{extracted}/core/echo".display(), "--", "--", "-n"]
  let echo_output = run.bytes @echo_argv
  assert echo_output == b"-- -n\n"
  let expr_argv = [ctx.xsh_bin.display(), fp"{extracted}/core/expr".display(), "--", "1", "+", "1"]
  let expr_output = run.bytes @expr_argv
  assert expr_output == b"2\n"
}

type ManifestApplet = {name: Str, source: Str}

type ManifestAlias = {name: Str, target: Str}

type ManifestShape = {
  aliases: List[ManifestAlias],
  applets: List[ManifestApplet],
  generated_by: Str,
  libraries: List[Str],
}

test test_applet_manifest_lists_applets_aliases_and_libraries { |ctx|
  let root = test.temp_dir(ctx, name: "applet-manifest")?
  fp"{root}/core/lib".mkdir()
  fp"{root}/core/tests".mkdir()
  fp"{root}/core/ls.xsh".write("print \"ls\"\n")
  fp"{root}/core/basename.xsh".write("print \"basename\"\n")
  fp"{root}/core/lib/gnu.xsh".write("##! gnu\n")
  fp"{root}/core/tests/test-ls.xsh".write("print \"test\"\n")
  fp"{root}/core/aliases.json".write(
    """{"comment": "x", "aliases": [{"name": "vdir", "target": "ls"}, {"name": "dir", "target": "ls"}]}\n""",
  )
  let release_ctx = fixtures.linux_context(root, "dev")?
  let text = releases.applet_manifest(release_ctx)?
  assert text.ends_with("\n")
  let manifest = json.decode(text)?.require(ManifestShape)?
  assert manifest.generated_by == "dev/release.xsh"
  assert (manifest.applets |> map .name) == ["basename", "ls"]
  assert (manifest.applets |> map .source) == ["core/basename.xsh", "core/ls.xsh"]
  assert (manifest.aliases |> map .name) == ["dir", "vdir"]
  assert (manifest.aliases |> map .target) == ["ls", "ls"]
  assert manifest.libraries == ["lib/gnu.xsh"]
  assert releases.applet_manifest(release_ctx)? == text
}

test test_applet_manifest_without_alias_table_has_no_aliases { |ctx|
  let root = test.temp_dir(ctx, name: "applet-manifest-no-aliases")?
  fp"{root}/core".mkdir()
  fp"{root}/core/cat.xsh".write("print \"cat\"\n")
  let release_ctx = fixtures.linux_context(root, "dev")?
  let manifest = json.decode(releases.applet_manifest(release_ctx)?)?.require(ManifestShape)?
  assert manifest.aliases.is_empty()
  assert (manifest.applets |> map .name) == ["cat"]
}

test test_applet_manifest_rejects_dangling_and_colliding_aliases { |ctx|
  let root = test.temp_dir(ctx, name: "applet-manifest-bad-aliases")?
  fp"{root}/core".mkdir()
  fp"{root}/core/ls.xsh".write("print \"ls\"\n")
  fp"{root}/core/cat.xsh".write("print \"cat\"\n")
  let release_ctx = fixtures.linux_context(root, "dev")?

  fp"{root}/core/aliases.json".write("""{"aliases": [{"name": "dir", "target": "missing"}]}""")
  match releases.applet_manifest(release_ctx) {
    Ok(_) => test.fail("dangling alias was accepted")
    Err(stages.StageError.Failed {detail, ..}) => assert detail == "alias dir targets missing applet missing"
    Err(error) => test.fail(error.message)
  }

  fp"{root}/core/aliases.json".write("""{"aliases": [{"name": "cat", "target": "ls"}]}""")
  match releases.applet_manifest(release_ctx) {
    Ok(_) => test.fail("colliding alias was accepted")
    Err(stages.StageError.Failed {detail, ..}) => assert detail == "alias cat collides with applet core/cat.xsh"
    Err(error) => test.fail(error.message)
  }
}

test test_core_archive_rejects_conflicting_artifact_before_writing { |ctx|
  let root = test.temp_dir(ctx, name: "core-archive-conflict")?
  fp"{root}/core".mkdir()
  fp"{root}/core/report.xsh".write("""print "ok"
""")
  fp"{root}/dist".mkdir()
  let stale = fp"{root}/dist/unrelated.tar.xz"
  stale.write("existing artifact")
  let release_ctx = fixtures.linux_context(root, "dev")?
  match releases.package_core(release_ctx, "fixture") {
    Ok(_) => test.fail("conflicting archive was accepted")
    Err(error) => assert "StageError.Failed" in error.message
  }

  assert stale.read_text()? == "existing artifact"
  assert ! fp"{root}/dist/core-fixture.tar.xz".exists()?
  assert ! fp"{root}/dist/core-fixture.sha256".exists()?
}

test test_core_archive_contains_current_system_report { |ctx|
  let repository = ctx.core_dir.parent()
  let artifact_dir = test.temp_dir(ctx, name: "system-report-core-archive")?
  let base = fixtures.linux_context(repository, "dev")?
  let release_ctx = lifecycle.Context(
    root: base.root,
    target_dir: base.target_dir,
    coverage_dir: base.coverage_dir,
    artifact_dir:,
    host_os: base.host_os,
    host_arch: base.host_arch,
    target: base.target,
    profile: base.profile,
    darwin_deployment_target: base.darwin_deployment_target,
  )
  releases.package_core(release_ctx, "fixture")
  let archive_path = fp"{artifact_dir}/core-fixture.tar.xz"
  let entries = archive.list(archive_path, .Tar)?.collect()
  let installed = entries |> where .path == "core/system-report"
  assert installed.len() == 1
  assert (installed[0].mode ?? 0).bit_and(0o777) == 0o755
  let extracted = fp"{artifact_dir}/extracted"
  archive.extract(archive_path, extracted, .Tar)
  assert fp"{extracted}/core/system-report".read_bytes()? == fp"{repository}/core/system-report.xsh".read_bytes()?
  assert fp"{extracted}/core/lib/system_report.xsh".exists()?
}

test test_release_checksum_sidecars_keep_a_sibling_artifact_name { |ctx|
  let root = test.temp_dir(ctx, name: "release-checksum")?
  let artifact = fp"{root}/dist/xsh-release-x86_64-linux-musl"
  artifact.parent().mkdir()
  artifact.write("release artifact")
  let checksum = releases.checksum_line(artifact)?
  assert """  xsh-release-x86_64-linux-musl
""" in checksum, checksum
}

test test_release_validation_requires_exactly_the_expected_programs { |ctx|
  let root = test.temp_dir(ctx, name: "release-validation")?
  let artifact_dir = fp"{root}/dist"
  artifact_dir.mkdir()
  let release_ctx = fixtures.linux_context(root)?
  let tag = "release-test"

  for triple in [
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "aarch64-apple-darwin",
  ] {
    let suffix = target_policy.release_suffix(triple)?

    for product in target_policy.programs {
      let artifact = fp"{artifact_dir}/{product}-{tag}-{suffix}"
      artifact.write("release artifact", mode: 0o755)
      fp"{artifact}.sha256".write(releases.checksum_line(artifact)?)
    }
  }

  releases.validate_artifacts(release_ctx, tag)
  let receipts = fp"{artifact_dir}/{releases.receipts_artifact}"
  receipts.write("{}\n")
  releases.validate_artifacts(release_ctx, tag)
  receipts.remove()
  for name in ["unexpected-file", f"xshi-{tag}-x86_64-linux-musl"] {
    let unexpected = fp"{artifact_dir}/{name}"
    unexpected.write("not a release artifact", mode: 0o755)
    match releases.validate_artifacts(release_ctx, tag) {
      Ok(_) => test.fail(f"{name} passed validation")
      Err(error) => assert "StageError.Failed" in error.message, error.message
    }
    unexpected.remove()
  }
}

test test_a_validated_target_subset_treats_other_targets_as_unexpected { |ctx|
  let root = test.temp_dir(ctx, name: "release-subset-validate")?
  let artifact_dir = fp"{root}/dist"
  artifact_dir.mkdir()
  let release_ctx = fixtures.linux_context(root)?
  let tag = "release-test"
  let linux = ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"]

  for triple in linux {
    let suffix = target_policy.release_suffix(triple)?
    for product in target_policy.programs {
      let artifact = fp"{artifact_dir}/{product}-{tag}-{suffix}"
      artifact.write("release artifact", mode: 0o755)
      fp"{artifact}.sha256".write(releases.checksum_line(artifact)?)
    }
  }

  releases.validate_artifacts(release_ctx, tag, linux)
  match releases.validate_artifacts(release_ctx, tag) {
    Ok(_) => test.fail("the full set validated without Darwin products")
    Err(error) => assert "StageError.Failed" in error.message, error.message
  }
}

test test_unsupported_target_remains_a_structured_error {
  match target_policy.resolve("riscv64-unknown-linux-musl") {
    Ok(_) => test.fail("unsupported target resolved")
    Err(error) => assert error.message == "TargetError.Unsupported"
  }
}

test test_context_paths_and_missing_tools_have_named_failures {
  assert lifecycle.repo_path(p"/repo", "target/custom") == "/repo/target/custom"
  assert lifecycle.repo_path(p"/repo", "/tmp/custom") == "/tmp/custom"

  match stages.require_tool("xsh-selfhost-test-tool-that-does-not-exist") {
    Ok(_) => test.fail("missing tool unexpectedly resolved")
    Err(error) => assert error.message == "StageError.MissingTool"
  }
}

test test_failed_stage_reports_its_stage_and_target {
  match stages.execute(
    stages.command(
      "selfhost-stage",
      "selfhost-target",
      "false",
      ["false"],
      p".",
      {},
    ),
  ) {
    Ok(_) => test.fail("failing command unexpectedly succeeded")
    Err(error) => assert error.message == "StageError.Failed"
  }
}

test test_subprocess_wrong_directory_has_a_named_failure { |ctx|
  let repository = fs.cwd()?
  let module_path = fp"{repository}/dev".display()
  let wrong_directory = test.run_script(
    ctx,
    """
use context

cd (p"/") {
  match context.require_root() {
    Ok(_) => exit 1
    Err(error) => print \${error.message}
  }
}?
""",
    [],
    {XSH_MODULE_PATH: module_path},
  )?
  assert wrong_directory.success, f"""{wrong_directory.stdout}
{wrong_directory.stderr}"""
  assert "ContextError.WrongDirectory" in wrong_directory.stdout, wrong_directory.stdout
}

test test_context_target_and_docker_platform_overrides { |ctx|
  let repository = fs.cwd()?
  let module_path = fp"{repository}/dev".display()
  let context_default = test.run_script(
    ctx,
    """
use context

proc main() [fs, env, error] -> Result[Unit] {
  print \${(context.create()?).target.triple}
}

main()?
""",
    [],
    {XSH_MODULE_PATH: module_path, TARGET: ""},
  )?
  let context_override = test.run_script(
    ctx,
    """
use context

proc main() [fs, env, error] -> Result[Unit] {
  print \${(context.create()?).target.triple}
}

main()?
""",
    [],
    {XSH_MODULE_PATH: module_path, TARGET: "aarch64-unknown-linux-musl"},
  )?
  assert context_default.success, context_default.stderr
  assert context_override.success, context_override.stderr
  let uname = system.uname()?
  let expected_default = target_policy.host_default_triple(
    target_policy.host_os_tag(uname.sysname)?,
    target_policy.host_arch_tag(uname.machine)?,
  )?
  assert context_default.stdout.trim() == expected_default
  assert context_override.stdout.trim() == "aarch64-unknown-linux-musl"

  let platform = test.expect(
    ctx,
    """
use context
use docker
use targets as target_policy

let ctx: context.Context = {
  root: p"/repo",
  target_dir: p"/repo/target",
  coverage_dir: p"/repo/target/cov",
  artifact_dir: p"/repo/dist",
  host_os: target_policy.Linux,
  host_arch: target_policy.X86_64,
  target: target_policy.resolve("x86_64-unknown-linux-musl")?,
  profile: "dist",
  darwin_deployment_target: "26.0",
}
proc main() [env, error] -> Result[Unit] {
  print \${docker.platform(ctx)?}
}

main()?
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: module_path, DOCKER_PLATFORM: "linux/override"},
  )?
  assert platform.stdout.trim() == "linux/override"
}

test test_dev_main_target_override_reaches_context { |ctx|
  let root = fs.cwd()?
  let output = test.temp_path(ctx, name: "dev-target.stdout")
  let stderr = test.temp_path(ctx, name: "dev-target.stderr")
  let status = run.status DIST_PROFILE=verification ${ctx.xsh_bin} fp"{root}/dev/main.xsh" -- gate --plan --json --target \
    aarch64-unknown-linux-musl crates/xsht/src/cli/grep.rs > $output 2> $stderr
  let exited_successfully = status.exited_with(0)
  let diagnostic = stderr.read_text()?
  assert exited_successfully, diagnostic
  assert "aarch64-unknown-linux-musl" in output.read_text()?
}

test test_rustybench_override_stays_a_direct_argv_prefix { |ctx|
  let repository = fs.cwd()?
  let module_path = fp"{repository}/dev".display()

  let rustybench = test.run_script(
    ctx,
    """
use bench
use context
use targets as target_policy

let ctx: context.Context = {
  root: p"/repo",
  target_dir: p"/repo/target",
  coverage_dir: p"/repo/target/cov",
  artifact_dir: p"/repo/dist",
  host_os: target_policy.Linux,
  host_arch: target_policy.X86_64,
  target: target_policy.resolve("x86_64-unknown-linux-musl")?,
  profile: "dist",
  darwin_deployment_target: "26.0",
}
print \${(bench.command_prefix(ctx)?).join("|")}
""",
    [],
    {
      XSH_MODULE_PATH: module_path,
      RUSTYBENCH: "cargo run --quiet --manifest-path /tmp/rustybench/Cargo.toml --",
    },
  )?
  assert rustybench.success, f"""{rustybench.stdout}
{rustybench.stderr}"""
  assert rustybench.stdout.trim() == "cargo|run|--quiet|--manifest-path|/tmp/rustybench/Cargo.toml|--", rustybench.stdout
}


test test_gate_docker_argv_mounts_worktree_git_before_the_image {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let argv = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", ["src/sema/check/records.rs"], git_common_dir: p"/common/.git")?
  assert "/common/.git:/common/.git:ro" in argv
  assert argv[0] == "docker"
  assert argv[-1] == "src/sema/check/records.rs"
  assert argv[-2] == "gate-lane"
}

test test_namespace_confinement_swaps_only_the_seccomp_profile {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let confined = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [], confinement: docker_workflows.Namespaces)?
  assert "seccomp=/repo/dev/gate-namespaces.seccomp.json" in confined
  assert "--privileged" not in confined and "--cap-add" not in confined
  assert [word for word in confined if word.starts_with("systempaths=") or word == "seccomp=unconfined"].is_empty()
  let plain = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [])?
  assert [word for word in plain if word.starts_with("seccomp=")].is_empty()
}

test test_cgroup_confinement_only_makes_the_private_cgroup_tree_writable {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let argv = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [], confinement: docker_workflows.Cgroups)?
  let plain = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [])?
  let added = ["--cgroupns", "private", "--security-opt", "writable-cgroups=true"]
  assert [word for word in argv if word not in added] == plain
  assert [word for word in argv if word in added] == added
}

test test_isolated_confinement_only_removes_the_network {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let isolated = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [], confinement: docker_workflows.Isolated)?
  assert "--network" in isolated and "none" in isolated
  assert "--privileged" not in isolated and "--cap-add" not in isolated
  assert [word for word in isolated if word.starts_with("seccomp=") or word.starts_with("systempaths=")].is_empty()
  let plain = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [])?
  assert "--network" not in plain
}

test test_gate_docker_argv_names_a_cidfile_so_the_container_can_be_removed_by_id {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let argv = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [], cidfile: p"/repo/.work/tmp/x/container.cid")?
  assert "--cidfile" in argv and "/repo/.work/tmp/x/container.cid" in argv
  let without = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [])?
  assert "--cidfile" not in without
}

test test_a_gate_container_runs_the_built_xsh_directly_so_signals_reach_its_hooks {
  for profile in ["verification", "release"] {
    let ctx = fixtures.linux_context(p"/repo", profile)?
    let argv = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", ["--case", "x"])?
    assert "cargo" not in argv and "sh" not in argv
    assert argv[argv.len() - 7..] == [f"/work/target/x86_64-unknown-linux-musl/{profile}/xsh", "dev/main.xsh", "--", "internal", "gate-lane", "--case", "x"]
    let build = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", ["--case", "x"], build_only: true)?
    assert build[build.len() - 11..] == ["cargo", "build", "--quiet", "--profile", profile, "--target", "x86_64-unknown-linux-musl", "-p", "xsh", "--bin", "xsh"]
  }
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let dist = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "dist", false, 1000, 1000, "", [])?
  assert "cargo" in dist and "run" in dist
}

test test_gate_docker_argv_mounts_the_shared_lease_directory_read_write {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let argv = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [], git_common_dir: p"/common/.git", shared_lease_dir: p"/common/.work/consolidation/infra")?
  assert "/common/.work/consolidation/infra:/common/.work/consolidation/infra" in argv
}

test test_gate_docker_bootstrap_selects_the_target_explicitly {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let argv = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [])?
  let build = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "gate-lane", false, 1000, 1000, "", [], build_only: true)?
  assert "TARGET=x86_64-unknown-linux-musl" in argv
  assert "--target" in build and "x86_64-unknown-linux-musl" in build
  assert "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol" in argv
}

test test_gate_docker_mounts_mold_and_kache_with_the_pinned_abi_flags {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let argv = docker_workflows.internal_argv(
    ctx,
    "docker",
    "linux/amd64",
    "gate-lane",
    false,
    1000,
    1000,
    "",
    [],
    host_link_tools: {
      mold: p"/usr/local/bin/mold",
      kache: p"/host/cargo/bin/kache",
      kache_engine: p"/host/cargo/bin/kache-engine",
    },
  )?
  assert "/repo/dev/musl-linker.sh:/usr/local/bin/xsh-mold-linker:ro" in argv
  assert "/usr/local/bin/mold:/usr/local/bin/mold:ro" in argv
  assert "/host/cargo/bin/kache:/usr/local/bin/kache:ro" in argv
  assert "/host/cargo/bin/kache-engine:/usr/local/bin/kache-engine:ro" in argv
  assert "RUSTC_WRAPPER=/usr/local/bin/kache" in argv
  assert "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=/usr/local/bin/xsh-mold-linker" in argv
  assert "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=-Wl,--defsym=__isoc23_sscanf=sscanf -C link-arg=-Wl,--defsym=__isoc23_strtol=strtol" in argv
}

test test_gate_docker_builds_with_forge_in_place_of_kache {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let argv = docker_workflows.internal_argv(
    ctx,
    "docker",
    "linux/amd64",
    "gate-lane",
    false,
    1000,
    1000,
    "",
    [],
    host_link_tools: {
      mold: p"/usr/local/bin/mold",
      kache: p"/host/cargo/bin/kache",
      kache_engine: p"/host/cargo/bin/kache-engine",
    },
    forge: {root: p"/host/cache/laputa-tools/forge/abc", settings: ["FORGE_NO_LLVM_FALLBACK=1"]},
  )?
  assert "/host/cache/laputa-tools/forge/abc:/opt/forge-install:ro" in argv
  assert "XSH_FORGE=/opt/forge/bin/forge" in argv
  assert "FORGE_BACKEND=/opt/forge/lib/librustc_codegen_forge.so" in argv
  assert "FORGE_STORE=/work/target/forge-store" in argv
  assert "FORGE_NO_LLVM_FALLBACK=1" in argv
  assert "RUSTC_WRAPPER=/usr/local/bin/kache" not in argv
  assert "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=/usr/local/bin/xsh-mold-linker" in argv
  assert argv[argv.len() - 9..] == [
    "sh",
    "-c",
    "cp -R /opt/forge-install /opt/forge && exec \"$@\"",
    "sh",
    "/work/target/x86_64-unknown-linux-musl/verification/xsh",
    "dev/main.xsh",
    "--",
    "internal",
    "gate-lane",
  ]
}

test test_docker_runs_the_dev_tool_from_a_forge_build {
  let ctx = fixtures.linux_aarch64_context(p"/repo", "dev")?
  let forge = {root: p"/forge", settings: []}
  let argv = docker_workflows.internal_argv(ctx, "xsh-test", "linux/arm64", "test-linux-ci", false, 501, 20, "", [], forge:)?
  assert argv[argv.len() - 9..] == [
    "sh",
    "-c",
    "cp -R /opt/forge-install /opt/forge && /opt/forge/bin/forge build --quiet --target aarch64-unknown-linux-musl -p xsh --bin xsh && exec \"$@\"",
    "sh",
    "/work/target/aarch64-unknown-linux-musl/debug/xsh",
    "dev/main.xsh",
    "--",
    "internal",
    "test-linux-ci",
  ]
  let build = docker_workflows.internal_argv(ctx, "xsh-test", "linux/arm64", "gate-lane", false, 501, 20, "", [], forge:, build_only: true)?
  assert build[build.len() - 11..] == [
    "/opt/forge/bin/forge",
    "build",
    "--quiet",
    "--profile",
    "dev",
    "--target",
    "aarch64-unknown-linux-musl",
    "-p",
    "xsh",
    "--bin",
    "xsh",
  ]
  let plain = docker_workflows.internal_argv(ctx, "xsh-test", "linux/arm64", "test-linux-ci", false, 501, 20, "", [])?
  assert "sh" not in plain and "XSH_FORGE=/opt/forge/bin/forge" not in plain
}

test test_container_forge_finds_the_locked_release_in_the_buildlib_cache { |ctx|
  let root = test.temp_dir(ctx, name: "container-forge")?
  fp"{root}/.github".mkdir()
  let digest = "88555b3088555b3088555b3088555b3088555b3088555b3088555b3088555b30"
  fp"{root}/.github/tools.lock.json".write(
    f"{{\"schema\": 1, \"tools\": {{\"forge\": {{\"assets\": {{\"aarch64-unknown-linux-musl\": {{\"sha256\": \"{digest}\"}}}}}}}}}}",
  )
  fp"{root}/.github/forge.env".write("# comment\n\nFORGE_NO_LLVM_FALLBACK=1\n")
  let lifecycle_ctx = fixtures.linux_aarch64_context(root, "dev")?
  let install = fp"{root}/cache/laputa-tools/forge/{digest}"
  env ({XDG_CACHE_HOME: fp"{root}/cache".display(), XSH_DOCKER_FORGE: "", XSH_CODEGEN: ""}) {
    assert docker_workflows.container_forge(lifecycle_ctx)? == null
    fp"{install}/bin".mkdir()
    fp"{install}/lib".mkdir()
    fp"{install}/bin/forge".write("")
    fp"{install}/lib/librustc_codegen_forge.so".write("")
    let found = docker_workflows.container_forge(lifecycle_ctx)?.require(docker_workflows.ContainerForge)?
    assert found.root == install
    assert found.settings == ["FORGE_NO_LLVM_FALLBACK=1"]
  }
  env ({XDG_CACHE_HOME: fp"{root}/cache".display(), XSH_DOCKER_FORGE: "", XSH_CODEGEN: "llvm"}) {
    assert docker_workflows.container_forge(lifecycle_ctx)? == null
  }
  env ({XDG_CACHE_HOME: fp"{root}/elsewhere".display(), XSH_DOCKER_FORGE: "", XSH_CODEGEN: "forge"}) {
    assert docker_workflows.container_forge(lifecycle_ctx) is Err(_)
  }
}

test test_container_forge_for_dist_requires_explicit_linux_forge { |ctx|
  let root = test.temp_dir(ctx, name: "dist-container-forge")?
  fp"{root}/.github".mkdir()
  let digest = "88555b3088555b3088555b3088555b3088555b3088555b3088555b3088555b30"
  fp"{root}/.github/tools.lock.json".write(
    f"{{\"schema\": 1, \"tools\": {{\"forge\": {{\"assets\": {{\"aarch64-unknown-linux-musl\": {{\"sha256\": \"{digest}\"}}}}}}}}}}",
  )
  fp"{root}/.github/forge.env".write("# comment\n\nFORGE_NO_LLVM_FALLBACK=1\n")
  let lifecycle_ctx = fixtures.linux_aarch64_context(root, "dist")?
  let install = fp"{root}/cache/laputa-tools/forge/{digest}"
  fp"{install}/bin".mkdir()
  fp"{install}/lib".mkdir()
  fp"{install}/bin/forge".write("")
  fp"{install}/lib/librustc_codegen_forge.so".write("")
  env ({XDG_CACHE_HOME: fp"{root}/cache".display(), XSH_DOCKER_FORGE: "", XSH_CODEGEN: ""}) {
    assert docker_workflows.container_forge(lifecycle_ctx, dist: true)? == null
    assert docker_workflows.container_forge(lifecycle_ctx)?.require(docker_workflows.ContainerForge)?.root == install
  }
  env ({XDG_CACHE_HOME: fp"{root}/cache".display(), XSH_DOCKER_FORGE: "", XSH_CODEGEN: "llvm"}) {
    assert docker_workflows.container_forge(lifecycle_ctx, dist: true)? == null
  }
  env ({XDG_CACHE_HOME: fp"{root}/cache".display(), XSH_DOCKER_FORGE: "", XSH_CODEGEN: "forge"}) {
    let found = docker_workflows.container_forge(lifecycle_ctx, dist: true)?.require(docker_workflows.ContainerForge)?
    assert found.root == install
    assert found.settings == ["FORGE_NO_LLVM_FALLBACK=1"]
    let darwin_ctx = fixtures.darwin_context(root, "dist")?
    match docker_workflows.container_forge(darwin_ctx, dist: true) {
      Ok(_) => test.fail("Darwin dist accepted Forge")
      Err(cause) => assert "UnsupportedTarget" in cause.message
    }
    let missing = fp"{root}/missing-forge"
    missing.mkdir()
    env ({XSH_DOCKER_FORGE: missing.display()}) {
      match docker_workflows.container_forge(lifecycle_ctx, dist: true) {
        Ok(_) => test.fail("dist Forge accepted an install without its plugin")
        Err(cause) => assert "MissingForge" in cause.message
      }
    }
  }
  env ({XDG_CACHE_HOME: fp"{root}/cache".display(), XSH_DOCKER_FORGE: "", XSH_CODEGEN: "gcc"}) {
    match docker_workflows.container_forge(lifecycle_ctx, dist: true) {
      Ok(_) => test.fail("dist Forge accepted an unknown backend")
      Err(cause) => assert "UnknownBackend" in cause.message
    }
  }
}

test test_dist_docker_mounts_forge_and_passes_strict_flags {
  let ctx = fixtures.linux_context(p"/repo", "dist")?
  let forge = {root: p"/host/cache/laputa-tools/forge/abc", settings: ["FORGE_NO_LLVM_FALLBACK=1"]}
  let argv = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "dist", false, 1000, 1000, "", [], forge:)?
  assert "/host/cache/laputa-tools/forge/abc:/opt/forge-install:ro" in argv
  assert "XSH_CODEGEN=forge" in argv
  assert "XSH_FORGE=/opt/forge/bin/forge" in argv
  assert "FORGE_BACKEND=/opt/forge/lib/librustc_codegen_forge.so" in argv
  assert "FORGE_HOME=/tmp/forge-home" in argv
  assert "FORGE_STORE=/work/target/forge-store" in argv
  assert "FORGE_NO_LLVM_FALLBACK=1" in argv
  assert argv[argv.len() - 9..] == [
    "sh",
    "-c",
    "cp -R /opt/forge-install /opt/forge && /opt/forge/bin/forge build --quiet --target x86_64-unknown-linux-musl -p xsh --bin xsh --no-store --no-llvm-fallback && exec \"$@\"",
    "sh",
    "/work/target/x86_64-unknown-linux-musl/debug/xsh",
    "dev/main.xsh",
    "--",
    "internal",
    "dist",
  ]
  let build = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "dist", false, 1000, 1000, "", [], forge:, build_only: true)?
  assert build[build.len() - 2..] == ["--no-store", "--no-llvm-fallback"]
}

test test_musl_linker_translates_direct_linker_arguments_and_preserves_others { |ctx|
  let root = test.temp_dir(ctx, name: "musl-linker-adapter")?
  let tools = fp"{root}/tools"
  tools.mkdir()
  let args_path = fp"{root}/clang-args"
  let repository = fs.cwd()?
  fp"{tools}/clang-23".symlink(to: fp"{repository}/dev/tests/fixtures/musl-linker-clang.sh")
  let adapter = fp"{repository}/dev/musl-linker.sh"
  let command = process.command_argv(
    adapter,
    [adapter, "--defsym=__isoc23_sscanf=sscanf", "--build-id=sha1", "--icf=safe", "a path with spaces", "-Wl,--defsym=already=passed"],
    cwd: root,
    env: {
      PATH: tools,
      TARGET: "x86_64-unknown-linux-musl",
      XSH_LINKER_ARGS: args_path,
    },
  )
  assert process.run(command)?.exited_with(0)
  assert args_path.read_lines()? == [
    "--ld-path=/usr/local/bin/mold",
    "--target=x86_64-unknown-linux-musl",
    "-Wl,--defsym=__isoc23_sscanf=sscanf",
    "-Wl,--build-id=sha1",
    "-Wl,--icf=safe",
    "a path with spaces",
    "-Wl,--defsym=already=passed",
  ]
}

# Fixture setup uses its own repository, not the caller's Git state.
proc gate_fixture_git(source: Path, args: List[Str]) [process, env, error] {
  let unset = collect {
    for entry in env.entries() {
      if entry.name.starts_with(b"GIT_") {
        yield "-u"
        yield entry.name as Str
      }
    }
  }
  let result = run.capture --text env @unset GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null git -C $source @args
  assert result.status.exited_with(0), f"git {args.join(" ")}: {result.stderr.trim()}"
}

test test_gate_docker_uses_linked_worktree_common_dir_despite_git_overrides { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("Docker gate registry requires Linux /proc"); return }
  let root = test.temp_dir(ctx, name: "gate-linked-git")?
  let source = fp"{root}/source"
  let linked = fp"{root}/linked"
  source.mkdir()
  fp"{source}/tracked".write("tracked\n")
  env ({GIT_INDEX_FILE: f"{root}/missing-index-parent/index"}) {
    gate_fixture_git(source, ["init", "--quiet"])
    gate_fixture_git(source, ["add", "."])
    gate_fixture_git(source, [
      "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "--quiet", "-m", "fixture",
    ])
    gate_fixture_git(source, ["worktree", "add", "--quiet", "--detach", linked.display()])
  }
  let tools = fp"{root}/tools"
  tools.mkdir()
  let log = fp"{root}/docker.log"
  fp"{tools}/docker".write(f"#!/bin/sh\nif [ \"$1\" = image ]; then printf 'sha256:%064d\\n' 0; else printf '%s\\n' \"$@\" > '{log}'; fi\n", mode: 0o755)
  let inherited_path = env.get_or("PATH", "")?
  env ({PATH: f"{tools}:{inherited_path}", XSH_TEST_IMAGE_BUILD: "0", XSH_TEST_IMAGE: "fixture", GIT_DIR: f"{root}/foreign", GIT_COMMON_DIR: f"{root}/other", XSH_CODEGEN: "llvm"}) {
    for operation in ["gate-lane", "test-linux"] {
      let status = docker_workflows.run_internal_status({...fixtures.linux_context(linked)?, host_arch: target_policy.Aarch64}, operation, false, [])?
      assert status.exited_with(0)
      let invocation = log.read_lines()?.collect()
      assert f"{source}/.git:{source}/.git:ro" in invocation
      assert f"{source}/.work/consolidation/infra:{source}/.work/consolidation/infra" in invocation
    }
  }
}

test test_linux_root_caller_uses_unprivileged_native_identity {
  let ctx = fixtures.linux_context(p"/repo", "verification")?
  let root = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "test-linux", true, 0, 0, "", [])?
  assert "HOST_UID=1000" in root and "HOST_GID=1000" in root
  assert "XSH_ROOT_NATIVE_TESTS=1" in root
  assert "GIT_CONFIG_KEY_0=safe.directory" in root and "GIT_CONFIG_VALUE_0=/work" in root
  let unprivileged = docker_workflows.internal_argv(ctx, "docker", "linux/amd64", "test-linux", true, 1001, 1001, "", [])?
  assert "HOST_UID=1001" in unprivileged and "XSH_ROOT_NATIVE_TESTS=1" not in unprivileged
  assert "GIT_CONFIG_KEY_0=safe.directory" not in unprivileged
}
