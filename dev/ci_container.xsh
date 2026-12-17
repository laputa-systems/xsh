##! Runs the CI lint or test suite inside the pinned Linux test image.
##!
##! The host half starts the container with the Forge store, the Forge and
##! CPython installs and this XSH runtime mounted; the container half builds
##! every Cargo step with Forge and checks with that runtime. CI starts the host half through the pinned
##! bootstrap, so no host interpreter is needed:
##!
##!     dev/bootstrap/xsh-run aarch64-unknown-linux-musl dev/bootstrap/xsh-runtime.lock dev/ci_container.xsh -- lint|test
##!
##! A native x86-64 pilot can opt in with XSH_CI_TARGET=x86_64-unknown-linux-musl.
##! The target must match the host, the bootstrap binary, and mounted tools.

use ci_image

## The CI suites.
export enum Suite { Lint, Test }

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

# Forge refuses a backend that another user could replace, and the runner's
# tool cache belongs to the runner user, so the container copies the mounted
# install to a directory that root owns.
const FORGE_MOUNT = "/opt/forge-install"
const FORGE_ROOT = "/opt/forge"
const FORGE = "/opt/forge/bin/forge"
const BACKEND = "/opt/forge/lib/librustc_codegen_forge.so"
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

## What the host half needs to start the container.
export type HostInputs = {
  root: Path,
  store: Path,
  forge: Path,
  settings: List[Str],
  python: Path,
  xsh: Path,
  image: Str,
  test_part: Str,
}

pure suite_name(suite: Suite) -> Str {
  match suite {
    Lint => "lint"
    Test => "test"
  }
}

## The suite a host command line names: `lint` or `test`.
export pure host_suite(arguments: List[Str]) -> Result[Suite, Error] {
  match arguments {
    ["lint"] => Lint
    ["test"] => Test
    else => Err(CiContainerError.Usage(arguments:))
  }
}

## The suite a container command line names: `--lint-container` or `--test-container`.
export pure container_suite(arguments: List[Str]) -> Result[Suite, Error] {
  match arguments {
    ["--lint-container"] => Lint
    ["--test-container"] => Test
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
    ]
  } else {
    []
  }
  [
    "docker",
    "run",
    "--rm",
    "--init",
    @privileged,
    "--platform",
    settings.platform,
    "-v",
    f"{inputs.root}:/work",
    "-w",
    "/work",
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
    "-e",
    "FORGE_STORE=/forge-store",
    @[word for setting in inputs.settings for word in ["-e", setting]],
    "-e",
    "CARGO_INCREMENTAL=0",
    "-e",
    f"CARGO_BUILD_TARGET={settings.triple}",
    "-e",
    f"TARGET={settings.triple}",
    @test_environment,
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
## install to a root-owned directory. `cargo dev` would run the debug `xsh`
## under Forge's wrapper settings, so the test suite runs it directly.
export pure container_commands(suite: Suite, target: NativeTarget) -> List[List[Str]] {
  let triple = target_settings(target).triple
  let release = f"target/{triple}/release"
  let verification = f"target/{triple}/verification"
  let checks = match suite {
    Lint => [
      [FORGE, "build", "--release", "--target", triple, "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"],
      [f"{release}/xsht", "check"],
      [f"{release}/xsht", "lint"],
      [f"{release}/xsh", "dev/main.xsh", "--", "docs", "check"],
    ],
    Test => [
      [FORGE, "build", "--locked", "--profile", "verification", "--target", triple, "-p", "xsh", "--bins", "-p", "xsht", "--bin", "xsht", "-p", "xshi", "--bin", "xshi"],
      ["sha256sum", f"{verification}/xsh", f"{verification}/xsht"],
      ["env", f"PATH=/work/{verification}:/usr/local/bin:/usr/bin:/bin", f"{verification}/xsht", "test", "--exact-id", "tests/xsh/signature-cli.xsh::test_selected_cli_cache_reports_each_preparation_in_order", "--exact-id", "dev/tests/test-performance-closure-rows.xsh::test_selected_cli_receipts_require_each_preparation_to_match_the_row", "--exact-id", "dev/tests/test-performance-worker-dag.xsh::test_worker_dag_counts_all_ordered_preparations", "--exact-id", "dev/tests/test-performance-closure-rows.xsh::test_receipt_states_follow_the_runtime_outcomes", "--exact-id", "dev/tests/test-performance-worker-dag.xsh::test_receipts_join_the_directory_evidence", "--exact-id", "dev/tests/test-performance-worker-dag.xsh::test_rejects_receipts_that_contradict_the_label"],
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

proc host_inputs() [fs, process, env, time, error] -> Result[HostInputs, Error] {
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
  {
    root: root,
    store: store,
    forge: tool("forge")?.resolve()?.parent().parent(),
    settings: settings,
    python: tool("python3")?.parent().parent(),
    xsh: applet.current_exe()?.resolve()?,
    image: ci_image.pinned_image(root)?,
    test_part: env.get("XSH_CI_TEST_PART") ?? "all",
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
  run_all([host_argv(host_suite(arguments)?, host_inputs()?, target)])
}

proc main(...arguments: List[Str]) [fs, process, env, time, error, io] {
  match run_suite(arguments) {
    Ok(_) => {}
    Err(CiContainerError.Failed {command, code, ..}) => {
      eprint f"ci_container: `{command}` exited {code}"
      exit code
    }
    Err(CiContainerError.Usage {..}) => {
      eprint "ci_container: expected lint, test, --lint-container or --test-container"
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
