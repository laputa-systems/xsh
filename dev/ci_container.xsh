##! Runs the CI lint or test suite inside the pinned Linux test image.
##!
##! The host half starts the container with the Kache store, the Kache and
##! CPython installs and this XSH runtime mounted; the container half builds
##! and checks with that runtime. CI starts the host half through the pinned
##! bootstrap, so no host interpreter is needed:
##!
##!     dev/bootstrap/xsh-run aarch64-unknown-linux-musl dev/bootstrap/xsh-runtime.lock dev/ci_container.xsh -- lint|test

## The CI suites.
export enum Suite { Lint, Test }

## A command line that names no suite, a host input that is missing, or a
## command that failed with its shell status.
export error CiContainerError =
  Usage(arguments: List[Str]) |
  MissingTool(tool: Str) |
  MissingVariable(name: Str) |
  Failed(command: Str, code: Int)

## Where the host's tools appear inside the container.
export const CONTAINER_XSH = "/opt/xsh/xsh"

const CONTAINER_KACHE = "/opt/kache"
const CONTAINER_PYTHON = "/opt/cpython"
const TARGET = "aarch64-unknown-linux-musl"

## What the host half needs to start the container.
export type HostInputs = {
  root: Path,
  cache: Path,
  kache: Path,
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
export pure host_argv(suite: Suite, inputs: HostInputs) -> List[Str] {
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
    "linux/arm64",
    "-v",
    f"{inputs.root}:/work",
    "-w",
    "/work",
    "-v",
    f"{inputs.kache}:{CONTAINER_KACHE}:ro",
    "-v",
    f"{inputs.python}:{CONTAINER_PYTHON}:ro",
    "-v",
    f"{inputs.xsh}:{CONTAINER_XSH}:ro",
    "-v",
    f"{inputs.cache}:/kache",
    "-e",
    f"RUSTC_WRAPPER={CONTAINER_KACHE}/kache",
    "-e",
    "KACHE_CACHE_DIR=/kache",
    "-e",
    "KACHE_RUNTIME_DIR=/tmp/kache-runtime",
    "-e",
    "CARGO_INCREMENTAL=0",
    "-e",
    f"CARGO_BUILD_TARGET={TARGET}",
    "-e",
    f"TARGET={TARGET}",
    @test_environment,
    "-e",
    "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol",
    inputs.image,
    CONTAINER_XSH,
    "dev/ci_container.xsh",
    "--",
    f"--{suite_name(suite)}-container",
  ]
}

## The commands the container half runs in order; the Kache daemon stops only
## after every check passed.
export pure container_commands(suite: Suite) -> List[List[Str]] {
  let release = f"target/{TARGET}/release"
  let checks = match suite {
    Lint => [
      ["cargo", "build", "--release", "--target", TARGET, "-p", "xsh", "--bin", "xsh", "-p", "xsht", "--bin", "xsht"],
      [f"{release}/xsht", "check"],
      [f"{release}/xsht", "lint"],
      ["cargo", "dev", "docs", "check"],
    ],
    Test => [["cargo", "dev", "internal", "test-linux-ci"]],
  }
  [@checks, [f"{CONTAINER_KACHE}/kache", "daemon", "stop"]]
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
  guard let cache_text = env.get("KACHE_CACHE_DIR") else {
    return Err(CiContainerError.MissingVariable(name: "KACHE_CACHE_DIR"))
  }
  let cache = fp"{cache_text}"
  cache.mkdir()
  {
    root: root,
    cache: cache,
    kache: tool("kache")?.parent(),
    python: tool("python3")?.parent().parent(),
    xsh: applet.current_exe()?.resolve()?,
    image: fp"{root}/dev/images.lock".read_lines()?[0],
    test_part: env.get("XSH_CI_TEST_PART") ?? "all",
  }
}

proc run_suite(arguments: List[Str]) [fs, process, env, time, error, io] {
  if arguments.len() == 1 and arguments[0].starts_with("--") {
    run_all(container_commands(container_suite(arguments)?))
    return
  }

  run_all([host_argv(host_suite(arguments)?, host_inputs()?)])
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
