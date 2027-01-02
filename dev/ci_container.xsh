##! Runs a CI lint, test, or opt-in native suite inside the pinned Linux test image.
##!
##! The host half starts the container with the build cache, the Forge, Kache and
##! CPython installs and this XSH runtime mounted; the container half builds
##! every Cargo step with Forge and checks with that runtime. CI starts the host half through the pinned
##! bootstrap, so no host interpreter is needed:
##!
##!     dev/bootstrap/xsh-run aarch64-unknown-linux-musl dev/bootstrap/xsh-runtime.lock dev/ci_container.xsh -- lint|test|native-lex|native-program|native-ratchets|native-profile|native-xld
##!
##! A native x86-64 pilot can opt in with XSH_CI_TARGET=x86_64-unknown-linux-musl.
##! The target must match the host, the bootstrap binary, and mounted tools.

use ci_image

## The CI suites.
export enum Suite { Lint, Test, NativeLex, NativeProgram, NativeRatchets, NativeProfile, NativeXld }

## The pinned test image supports these native Linux hosts.
export enum NativeTarget { Arm64, X86_64 }

## A command line that names no suite, a host input that is missing, or a
## command that failed with its shell status.
export error CiContainerError =
  Usage(arguments: List[Str]) |
  UnsupportedTarget(target: Str) |
  NonNativeTarget(target: Str, host: Str) |
  MissingTool(tool: Str) |
  MissingVariable(name: Str) |
  Failed(command: Str, code: Int)

## Where the host's tools appear inside the container.
export const CONTAINER_XSH = "/opt/xsh/xsh"

## Where the checkout appears inside the container. Forge refuses to store a
## unit whose output contains the checkout's path as a substring, and a checkout
## at `/work` matched the source file `indexed_run/work_list.rs` in the `xsh`
## library, which then compiled in every run. No source path may hold this
## name.
export const CONTAINER_ROOT = "/xsh-ci-checkout"

# Forge refuses a backend that another user could replace, and the runner's
# tool cache belongs to the runner user, so the container copies the mounted
# install to a directory that root owns.
const FORGE_MOUNT = "/opt/forge-install"
const FORGE_ROOT = "/opt/forge"
const FORGE = "/opt/forge/bin/forge"
const BACKEND = "/opt/forge/lib/librustc_codegen_forge.so"
const KACHE = "/opt/kache/kache"
const CONTAINER_PYTHON = "/opt/cpython"
const ARM64_TRIPLE = "aarch64-unknown-linux-musl"
const X86_64_TRIPLE = "x86_64-unknown-linux-musl"
const LINK_FLAGS = "-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol"

## Parses only the two pinned Linux musl targets.
export pure native_target(triple: Str) -> Result[NativeTarget, Error] {
  match triple {
    "aarch64-unknown-linux-musl" => Arm64
    "x86_64-unknown-linux-musl" => X86_64
    else => Err(CiContainerError.UnsupportedTarget(target: triple))
  }
}

type TargetSettings = {platform: Str, machine: Str, triple: Str, rustflags: Str}

pure target_settings(target: NativeTarget) -> TargetSettings {
  match target {
    Arm64 => {platform: "linux/arm64", machine: "aarch64", triple: ARM64_TRIPLE, rustflags: "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"}
    X86_64 => {platform: "linux/amd64", machine: "x86_64", triple: X86_64_TRIPLE, rustflags: "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"}
  }
}

## The cache that keeps what Forge compiles. Kache takes units only from the backends it is told to trust, and looks for its engine beside itself.
export type Kache = {bin: Path, engine: Path, trusted: Str}

## What the host half needs to start the container.
export type HostInputs = {
  root: Path,
  store: Path,
  forge: Path,
  kache: Kache?,
  settings: List[Str],
  python: Path,
  xsh: Path,
  image: Str,
  test_part: Str,
  test_shard: Str,
}

pure suite_name(suite: Suite) -> Str {
  match suite {
    Lint => "lint"
    Test => "test"
    NativeLex => "native-lex"
    NativeProgram => "native-program"
    NativeRatchets => "native-ratchets"
    NativeProfile => "native-profile"
    NativeXld => "native-xld"
  }
}

## The suite a host command line names.
export pure host_suite(arguments: List[Str]) -> Result[Suite, Error] {
  match arguments {
    ["lint"] => Lint
    ["test"] => Test
    ["native-lex"] => NativeLex
    ["native-program"] => NativeProgram
    ["native-ratchets"] => NativeRatchets
    ["native-profile"] => NativeProfile
    ["native-xld"] => NativeXld
    else => Err(CiContainerError.Usage(arguments:))
  }
}

## The suite a container command line names the corresponding container suite.
export pure container_suite(arguments: List[Str]) -> Result[Suite, Error] {
  match arguments {
    ["--lint-container"] => Lint
    ["--test-container"] => Test
    ["--native-lex-container"] => NativeLex
    ["--native-program-container"] => NativeProgram
    ["--native-ratchets-container"] => NativeRatchets
    ["--native-profile-container"] => NativeProfile
    ["--native-xld-container"] => NativeXld
    else => Err(CiContainerError.Usage(arguments:))
  }
}

## The `docker run` argv for a suite. The test suite runs privileged as the
## runner's user 1000 and selects one CI part.
export pure host_argv(suite: Suite, inputs: HostInputs, target: NativeTarget) -> List[Str] {
  let settings = target_settings(target)
  let privileged = if suite == Test { ["--privileged"] } else { [] }
  let test_environment = if suite == Test {
    [
      "-e",
      "DIST_PROFILE=verification",
      "-e",
      "HOST_UID=1000",
      "-e",
      "HOST_GID=1000",
      "-e",
      f"XSH_CI_TEST_PART={inputs.test_part}",
      "-e",
      f"XSH_CI_SHARD={inputs.test_shard}",
    ]
  } else {
    []
  }
  let cache = if let found = inputs.kache {
    [
      "-v",
      f"{found.bin}:{KACHE}:ro",
      "-v",
      f"{found.engine}:{KACHE}-engine:ro",
      "-e",
      f"FORGE_ARTIFACT_PROVIDER={KACHE}",
      "-e",
      "FORGE_STORE=/tmp/forge-store",
      "-e",
      "FORGE_STORE_INCREMENTAL=0",
      "-e",
      "KACHE_CACHE_DIR=/forge-store",
      "-e",
      f"KACHE_TRUSTED_BACKENDS={found.trusted}",
    ]
  } else {
    ["-e", "FORGE_STORE=/forge-store"]
  }
  let second_safe = if suite == NativeXld { f"{CONTAINER_ROOT}/.work/native-xld/xld" } else { f"{CONTAINER_ROOT}/.work/native-program/xts" }
  let program_environment = if suite in [NativeProgram, NativeRatchets, NativeXld] {
    [
      "-e", "XSH_SOURCE_REVISION",
      @if suite == NativeXld { ["-e", "XLD_SOURCE_REVISION"] } else { [] },
      "-e", "GIT_CONFIG_COUNT=2",
      "-e", "GIT_CONFIG_KEY_0=safe.directory",
      "-e", f"GIT_CONFIG_VALUE_0={CONTAINER_ROOT}",
      "-e", "GIT_CONFIG_KEY_1=safe.directory",
      "-e", f"GIT_CONFIG_VALUE_1={second_safe}",
    ]
  } else {
    []
  }
  let profile_environment = if suite == NativeProfile {
    ["-e", "XSH_SOURCE_REVISION", "-e", "GIT_CONFIG_COUNT=1", "-e", "GIT_CONFIG_KEY_0=safe.directory", "-e", f"GIT_CONFIG_VALUE_0={CONTAINER_ROOT}"]
  } else { [] }
  [
    "docker",
    "run",
    "--rm",
    "--init",
    @privileged,
    "--platform",
    settings.platform,
    "-v",
    f"{inputs.root}:{CONTAINER_ROOT}",
    "-w",
    CONTAINER_ROOT,
    "-v",
    f"{inputs.forge}:{FORGE_MOUNT}:ro",
    "-v",
    f"{inputs.python}:{CONTAINER_PYTHON}:ro",
    "-v",
    f"{inputs.xsh}:{CONTAINER_XSH}:ro",
    "-v",
    f"{inputs.store}:/forge-store",
    "-e",
    "XSH_CODEGEN=forge",
    "-e",
    f"XSH_FORGE={FORGE}",
    "-e",
    f"FORGE_BACKEND={BACKEND}",
    "-e",
    "FORGE_HOME=/tmp/forge-home",
    @cache,
    @[word for setting in inputs.settings for word in ["-e", setting]],
    "-e",
    "CARGO_INCREMENTAL=0",
    "-e",
    f"CARGO_BUILD_TARGET={settings.triple}",
    "-e",
    f"TARGET={settings.triple}",
    @test_environment,
    @program_environment,
    @profile_environment,
    "-e",
    f"{settings.rustflags}={LINK_FLAGS}",
    inputs.image,
    CONTAINER_XSH,
    "dev/ci_container.xsh",
    "--",
    f"--{suite_name(suite)}-container",
  ]
}

## The commands the container half runs in order. It first copies the Forge
## install to a root-owned directory. The test suite runs its dev glue on the
## pinned runtime this half already runs on, so no debug `xsh` is built first.
export pure container_commands(suite: Suite, target: NativeTarget) -> List[List[Str]] {
  let triple = target_settings(target).triple
  let release = f"target/{triple}/release"
  let checks = match suite {
    Lint => [
      [FORGE, "build", "--release", "--target", triple, "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"],
      [f"{release}/xsht", "check"],
      [f"{release}/xsht", "lint"],
      [f"{release}/xsh", "dev/main.xsh", "--", "docs", "check"],
    ],
    Test => [
      [CONTAINER_XSH, "dev/main.xsh", "--", "internal", "test-linux-ci"],
    ],
    NativeLex => [
      [CONTAINER_XSH, "dev/ci_native_lex.xsh", "--", "build", triple],
    ],
    NativeProgram => [
      [CONTAINER_XSH, "dev/ci_native_program_container.xsh", "--", "correctness", triple],
    ],
    NativeRatchets => [
      [CONTAINER_XSH, "dev/ci_native_program_container.xsh", "--", "ratchets", triple],
    ],
    NativeProfile => [
      [CONTAINER_XSH, "dev/ci_native_profile_container.xsh", "--", triple],
    ],
    NativeXld => [
      [CONTAINER_XSH, "dev/ci_native_xld.xsh", "--", "gate", triple],
    ],
  }
  [["cp", "-RP", FORGE_MOUNT, FORGE_ROOT], @checks]
}

# Runs each command, stopping at the first that fails.
proc run_all(commands: List[List[Str]]) [process, error, io] {
  for argv in commands {
    print f"+ {argv.join(" ")}"
    let command = argv.require(NonEmpty[Str])?
    let status = run.status @command ?
    return Err(CiContainerError.Failed(command: argv.join(" "), code: status.shell_code()?)) when ! status.ok
  }
}

# The path of a tool found on PATH.
proc tool(name: Str) [process, env, error] -> Result[Path, Error] {
  guard let found = process.which(name) else { return Err(CiContainerError.MissingTool(tool: name)) }
  found
}

# The native suites count the units that the Forge store returns, so they keep it.
proc kache(suite: Suite, forge: Path) [fs, process, env, error] -> Result[Kache?, Error] {
  return Ok(null) when suite not in [Lint, Test]
  let backend = hash.digest_file(fp"{forge}/lib/librustc_codegen_forge.so", "blake3")?.hex()
  # Forge compiles build scripts with LLVM.
  Ok({bin: tool("kache")?.resolve()?, engine: tool("kache-engine")?.resolve()?, trusted: f"forge:blake3-{backend},forge:llvm"})
}

proc host_inputs(suite: Suite) [fs, process, env, time, error] -> Result[HostInputs, Error] {
  let root = fs.cwd()?
  guard let store_text = env.get("FORGE_STORE") else {
    return Err(CiContainerError.MissingVariable(name: "FORGE_STORE"))
  }
  let store = fp"{store_text}"
  store.mkdir()
  let settings = collect {
    for line in fp"{root}/.github/forge.env".read_lines()? {
      let setting = line.trim()
      yield setting when setting != "" and ! setting.starts_with("#")
    }
  }
  let forge = tool("forge")?.resolve()?.parent().parent()
  {
    root: root,
    store: store,
    forge: forge,
    kache: kache(suite, forge)?,
    settings: settings,
    python: tool("python3")?.parent().parent(),
    xsh: applet.current_exe()?.resolve()?,
    image: ci_image.pinned_image(root)?,
    test_part: env.get("XSH_CI_TEST_PART") ?? "all",
    test_shard: env.get("XSH_CI_SHARD") ?? "1/1",
  }
}

proc run_suite(arguments: List[Str]) [fs, process, env, time, error, io] {
  if arguments.len() == 1 and arguments[0].starts_with("--") {
    let target = native_target(env.get_or("CARGO_BUILD_TARGET", ARM64_TRIPLE)?)?
    run_all(container_commands(container_suite(arguments)?, target))
    return
  }

  let requested = env.get("XSH_CI_TARGET")
  let target = native_target(requested ?? ARM64_TRIPLE)?
  if let Ok(_) = requested {
    let host = system.uname()?
    guard host.sysname == "Linux" and host.machine == target_settings(target).machine else {
      return Err(CiContainerError.NonNativeTarget(target: target_settings(target).triple, host: f"{host.sysname}/{host.machine}"))
    }
  }
  let suite = host_suite(arguments)?
  if suite in [NativeProgram, NativeRatchets, NativeProfile] and target != X86_64 {
    return Err(CiContainerError.UnsupportedTarget(target: target_settings(target).triple))
  }
  run_all([host_argv(suite, host_inputs(suite)?, target)])
}

proc main(...arguments: List[Str]) [fs, process, env, time, error, io] {
  match run_suite(arguments) {
    Ok(_) => {}
    Err(CiContainerError.Failed {command, code, ..}) => {
      eprint f"ci_container: `{command}` exited {code}"
      exit code
    }
    Err(CiContainerError.Usage {..}) => {
      eprint "ci_container: expected lint, test, native-lex, native-program, native-ratchets, native-profile, native-xld, or a matching --*-container suite"
      exit 2
    }
    Err(CiContainerError.UnsupportedTarget {target, ..}) => {
      eprint f"ci_container: unsupported native Linux target {target}"
      exit 2
    }
    Err(CiContainerError.NonNativeTarget {target, host, ..}) => {
      eprint f"ci_container: {target} cannot run natively on {host}"
      exit 2
    }
    Err(CiContainerError.MissingTool {tool: missing, ..}) => {
      eprint f"ci_container: {missing} is missing from PATH"
      exit 1
    }
    Err(CiContainerError.MissingVariable {name, ..}) => {
      eprint f"ci_container: {name} is not set"
      exit 1
    }
    Err(error) => {
      eprint f"ci_container: {error.message}"
      exit 1
    }
  }
}

