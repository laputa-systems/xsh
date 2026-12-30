##! Docker image, mount, platform, and direct internal-XSH invocation policy.
use ci_image
use codegen
use context
use gate_source
use libc
use stage as stages
use stage_contract as contract
use targets

## Host-side tool paths mounted read-only into the pinned Linux test container.
export type HostLinkTools = {mold: Path, kache: Path, kache_engine: Path}

## The Forge release for the container's target, mounted read-only and copied
## into the container, and the Forge settings CI builds with.
export type ContainerForge = {root: Path, settings: List[Str]}

# Where the container finds Forge: the mounted install, the root-owned copy
# Forge trusts, and its private state.
const forge_mount = "/opt/forge-install"
const forge_root = "/opt/forge"

# rustc in the container uses the musl allocator, whose one lock its code generation threads share. The verification
# build of xsh took 370 s with 8 jobs, 498 s with 16, and more than four times the CPU time with 32.
const MAX_BUILD_JOBS = 8

## Docker could not identify the immutable image for gate execution.
export error ImageError = InvalidIdentity(detail: Str) | Unavailable(raw_status: Int) | Cancelled(raw_status: Int)

## A container the gate started could not be shown to be gone.
export error ContainerError = InvalidIdentity(detail: Str) | Survived(id: Str) | Unverified(id: Str, detail: Str)

## Mounted-output ownership could not be verified after a repair.
export error OwnershipError = Unrepaired(file: Str, command: Str, failures: Int) | VerificationFailed(status: Int, detail: Str)

proc host_link_tools(ctx: context.Context) [env, fs, error] -> Result[HostLinkTools?, Error] {
  return null when ctx.host_os != .Linux or ctx.host_arch != .X86_64
  return null when ctx.target.triple != "x86_64-unknown-linux-musl"

  let mold = p"/usr/local/bin/mold"
  let cargo_home = env.get_or("CARGO_HOME", "")?.trim()
  let kache = if cargo_home == "" {
    fp"{env.get_or("HOME", "")?}/.cargo/bin/kache"
  } else {
    fp"{cargo_home}/bin/kache"
  }
  let kache_engine = fp"{kache.parent()}/kache-engine"
  let linker_adapter = fp"{ctx.root}/dev/musl-linker.sh"
  return null unless mold.exists() and kache.exists() and kache_engine.exists()
  guard linker_adapter.exists() else {
    return Err(stages.StageError.MissingTool(tool: "dev/musl-linker.sh"))
  }

  {mold: mold, kache: kache, kache_engine: kache_engine}
}

# The `KEY=VALUE` lines of `.github/forge.env`.
proc forge_settings(ctx: context.Context) [fs, error] -> Result[List[Str], Error] {
  let file = fp"{ctx.root}/.github/forge.env"
  return [] unless file.exists()
  let settings: List[Str] = collect {
    for raw in file.read_lines()? {
      let line = raw.trim()
      yield line when line != "" and ! line.starts_with("#")
    }
  }
  settings
}

## The Forge release that compiles the container's Cargo steps: the one
## `XSH_DOCKER_FORGE` names, or else the release `.github/tools.lock.json` pins
## for the container's target, as `buildlib tools install forge --target`
## installs it. Without one the container builds with LLVM, and with
## `XSH_CODEGEN=forge` that is an error. `XSH_CODEGEN=llvm` mounts none.
## A dist container mounts Forge only for explicit `XSH_CODEGEN=forge` on a
## Linux target; default dist and Darwin stay on LLVM.
export proc container_forge(ctx: context.Context, dist = false) [env, fs, error] -> Result[ContainerForge?, Error] {
  let choice = env.get_or(codegen.variable, "")?.trim()
  if dist {
    return null when choice in ["", "llvm"]
    guard choice == "forge" else {
      return Err(codegen.CodegenError.UnknownBackend(value: choice))
    }
    guard ctx.target.os == "linux" else {
      return Err(codegen.CodegenError.UnsupportedTarget(target: ctx.target.triple))
    }
  } else {
    return null when choice == "llvm"
    guard choice in ["", "forge"] else {
      return Err(codegen.CodegenError.UnknownBackend(value: choice))
    }
  }
  let named = env.get_or("XSH_DOCKER_FORGE", "")?.trim()
  var root = null
  if named != "" {
    root = fp"{named}"
  } else {
    let lock = fp"{ctx.root}/.github/tools.lock.json"
    if lock.exists() {
      let digest = json.get(json.read(lock)?, ["tools", "forge", "assets", ctx.target.triple, "sha256"], "")
      let cache_home = env.get_or("XDG_CACHE_HOME", "")?.trim()
      let cache = if cache_home == "" { fp"{env.get_or("HOME", "")?}/.cache" } else { fp"{cache_home}" }
      root = fp"{cache}/laputa-tools/forge/{digest.require(Str)?}" when digest != ""
    }
  }
  if let found = root {
    if fp"{found}/bin/forge".exists() and fp"{found}/lib/librustc_codegen_forge.so".exists() {
      return ContainerForge(found, forge_settings(ctx)?)
    }
  }
  if choice == "forge" {
    return Err(
      codegen.CodegenError.MissingForge(
        detail: f"no Forge for {ctx.target.triple}; run buildlib tools install forge --target {ctx.target.triple} --lock .github/tools.lock.json or set XSH_DOCKER_FORGE",
      ),
    )
  }
  null
}

## Resolve the pinned image and reject a Dockerfile changed since it was built.
export proc image_name(ctx: context.Context) [env, fs, error] -> Result[Str, Error] {
  let override_value = env.get_or("XSH_TEST_IMAGE", "")?.trim()
  return override_value when override_value != ""
  return "xsh-test" when env.get_or("XSH_TEST_IMAGE_BUILD", "0")?.trim() == "1"
  ci_image.pinned_image(ctx.root)
}

## Computes the Docker platform while allowing the explicit environment override.
export proc platform(ctx: context.Context) [env, error] -> Result[Str, Error] {
  let override_value = env.get_or("DOCKER_PLATFORM", "")?.trim()
  if override_value == "" {
    ctx.target.docker_platform
  } else {
    override_value
  }
}

pure linux_test_operation(operation: Str) -> Bool {
  operation in [
    "test-linux",
    "test-linux-ci",
    "test-linux-split",
    "test-linux-ci-split",
    "test-linux-split-build",
    "test-linux-ci-split-build",
  ]
}

pure internal_target_dir(ctx: context.Context, operation: Str) -> Path {
  if linux_test_operation(operation) and ctx.profile != "dist" {
    fp"{ctx.target_dir}/linux-test"
  } else {
    ctx.target_dir
  }
}

pure image_build(ctx: context.Context, image: Str, selected_platform: Str, extra: List[Str]) -> contract.CommandSpec {
  stages.command(
    "docker-image-build",
    ctx.target.triple,
    "docker",
    ["docker", "build", "--provenance=false", @extra, "--platform", selected_platform, "-t", image, "-f", "Dockerfile.test", "."],
    ctx.root,
    {},
  )
}

## Builds or verifies the configured test image according to `XSH_TEST_IMAGE_BUILD`.
export proc ensure_image(ctx: context.Context) [fs, process, env, error, io] -> Result[Str, Error] {
  let image = image_name(ctx)?
  let selected_platform = platform(ctx)?
  let build_image = env.get_or("XSH_TEST_IMAGE_BUILD", "0")?.trim()

  if build_image != "1" {
    if env.get_or("XSH_TEST_IMAGE", "")?.trim() == "" {
      stages.execute(stages.command("docker-image-pull", ctx.target.triple, "docker", ["docker", "pull", "--platform", selected_platform, image], ctx.root, {}))
    } else {
      stages.execute(
        stages.command(
          "docker-image-inspect",
          ctx.target.triple,
          "docker",
          ["docker", "image", "inspect", image],
          ctx.root,
          {},
        ),
      )
    }
  } else {
    stages.execute(image_build(ctx, image, selected_platform, []))
  }

  image
}

pure valid_image_identity(identity: Str) -> Bool {
  return false when ! identity.starts_with("sha256:") or identity.byte_len() != 71
  for digit in identity[7..] {
    return false when digit not in "0123456789abcdef"
  }
  true
}

## Resolves the immutable ID of the test image. When XSH_TEST_IMAGE_BUILD is 1 the image is built first and its ID
## is read from the build, so a retag between the build and a lookup cannot change it.
export proc resolve_image(ctx: context.Context) [fs, process, env, error, io] -> Result[Str, Error] {
  let image = image_name(ctx)?
  if env.get_or("XSH_TEST_IMAGE_BUILD", "0")?.trim() != "1" {
    if env.get_or("XSH_TEST_IMAGE", "")?.trim() == "" {
      stages.execute(stages.command("docker-image-pull", ctx.target.triple, "docker", ["docker", "pull", "--platform", platform(ctx)?, image], ctx.root, {}))
    }
    let inspection = run.capture --text docker image inspect --format "{{.Id}}" $image
    let raw = inspection.status.shell_code()?
    return Err(ImageError.Cancelled(raw_status: raw)) when raw == 130
    return Err(ImageError.Unavailable(raw_status: raw)) when raw != 0
    let identity = inspection.stdout.trim()
    return Err(ImageError.InvalidIdentity(detail: "Docker returned an invalid image ID")) when ! valid_image_identity(identity)
    return Err(ImageError.InvalidIdentity(detail: "Docker resolved a different image ID")) when image.starts_with("sha256:") and identity != image
    return identity
  }
  stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
  let iidfile = fp"{scratch.host_path()?}/image.iid"
  stages.execute(image_build(ctx, image, platform(ctx)?, ["--iidfile", iidfile.display()]))
  let identity = iidfile.read_text()?.trim()
  return Err(ImageError.InvalidIdentity(detail: "Docker returned an invalid image ID")) when ! valid_image_identity(identity)
  identity
}

## The container confinement a lifecycle operation requests. Namespaces replaces Docker's default seccomp profile
## with dev/gate-namespaces.seccomp.json, which allows the namespace and mount syscalls without CAP_SYS_ADMIN so that
## a process can create user namespaces. It adds no capability, leaves /proc masking and read-only paths in place and
## grants no device access. Isolated keeps the default profile and removes the network.
## Cgroups keeps the default profile and mounts the container's own cgroup tree writable.
export enum Confinement { Default, Namespaces, Isolated, Cgroups }

pure gate_operation(operation: Str) -> Bool {
  operation in ["gate-lane", "gate-full"]
}

# The container command with Forge, which first copies the mounted Forge to a
# root-owned directory, because Forge refuses a backend another user owns. The
# interpreter is built with Forge and run directly: under `forge run` it would
# inherit Forge's wrapper settings, and so would its Cargo steps that stay on
# LLVM.
pure container_command(ctx: context.Context, operation: Str, build_only: Bool, forge: ContainerForge?) -> List[Str] {
  let command = interpreter_command(ctx, operation, build_only)
  return command when forge == null
  let copy = f"cp -R {forge_mount} {forge_root}"
  let tool = f"{forge_root}/bin/forge"
  let strict = if operation == "dist" { " --no-store --no-llvm-fallback" } else { "" }
  if command[0] == "cargo" and command[1] == "run" {
    let build = f"{tool} build --quiet --target {ctx.target.triple} -p xsh --bin xsh{strict}"
    let interpreter = f"/work/target/{ctx.target.triple}/debug/xsh"
    return ["sh", "-c", f"{copy} && {build} && exec \"$@\"", "sh", interpreter, "dev/main.xsh", "--", "internal", operation]
  }
  let rewritten = if command[0] == "cargo" {
    let base = [tool, @command[1..]]
    if operation == "dist" { [@base, "--no-store", "--no-llvm-fallback"] } else { base }
  } else {
    command
  }
  ["sh", "-c", f"{copy} && exec \"$@\"", "sh", @rewritten]
}

pure interpreter_command(ctx: context.Context, operation: Str, build_only: Bool) -> List[Str] {
  if build_only {
    ["cargo", "build", "--quiet", "--profile", ctx.profile, "--target", ctx.target.triple, "-p", "xsh", "--bin", "xsh"]
  } else if operation in ["test-linux-split-build", "test-linux-ci-split-build"] {
    [f"/work/dist-target/{ctx.target.triple}/dist/xsh", "dev/main.xsh", "--", "internal", operation]
  } else if gate_operation(operation) or operation in ["test-linux-split", "test-linux-ci-split"] or (operation in ["test-linux", "test-linux-ci"] and ctx.profile == "dist") {
    [f"/work/target/{ctx.target.triple}/{ctx.profile}/xsh", "dev/main.xsh", "--", "internal", operation]
  } else {
    ["cargo", "run", "--quiet", "--target", ctx.target.triple, "-p", "xsh", "--bin", "xsh", "--", "dev/main.xsh", "--", "internal", operation]
  }
}

## Constructs a direct `docker run` argv ending in an internal XSH command.
## The inner lifecycle creates a new context, so target and profile travel in
## the container environment rather than relying on host process inheritance.
export pure internal_argv(
  ctx: context.Context,
  image: Str,
  selected_platform: Str,
  operation: Str,
  privileged: Bool,
  host_uid: Int,
  host_gid: Int,
  stress_repeat: Str,
  extra: List[Str],
  git_common_dir: Path? = null,
  shared_lease_dir: Path? = null,
  host_link_tools: HostLinkTools? = null,
  confinement: Confinement = Default,
  cidfile: Path? = null,
  build_only = false,
  assignments: List[Str] = [],
  forge: ContainerForge? = null,
  libc_arguments: List[Str] = [],
) -> Result[List[Str], Error] {
  let git_mount = if git_common_dir == null { [] } else { ["-v", f"{git_common_dir}:{git_common_dir}:ro"] }
  let lease_mount = if shared_lease_dir == null { [] } else { ["-v", f"{shared_lease_dir}:{shared_lease_dir}"] }
  guard host_link_tools == null or ctx.target.triple == "x86_64-unknown-linux-musl" else {
    return Err(targets.TargetError.Unsupported(target: ctx.target.triple))
  }
  let linker_mounts = if host_link_tools == null {
    []
  } else {
    [
      "-v",
      f"{ctx.root}/dev/musl-linker.sh:/usr/local/bin/xsh-mold-linker:ro",
      "-v",
      f"{host_link_tools.mold}:/usr/local/bin/mold:ro",
      "-v",
      f"{host_link_tools.kache}:/usr/local/bin/kache:ro",
      "-v",
      f"{host_link_tools.kache_engine}:/usr/local/bin/kache-engine:ro",
    ]
  }
  guard ctx.target.triple == "x86_64-unknown-linux-musl" or ctx.target.triple == "aarch64-unknown-linux-musl" else {
    return Err(targets.TargetError.Unsupported(target: ctx.target.triple))
  }
  let target_flags = targets.docker_test_env(ctx.target.triple)?
  let target_flags_variable = if ctx.target.triple == "x86_64-unknown-linux-musl" {
    "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"
  } else {
    "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS"
  }
  let raw_rustflags = target_flags.get(target_flags_variable)?.require(Str)?
  let target_rustflags = if host_link_tools == null { raw_rustflags } else { targets.mold_driver_rustflags(raw_rustflags) }
  # Forge is its own rustc wrapper, so it replaces kache.
  let linker_environment = if host_link_tools == null {
    []
  } else if forge == null {
    [
      "-e",
      "RUSTC_WRAPPER=/usr/local/bin/kache",
      "-e",
      "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=/usr/local/bin/xsh-mold-linker",
    ]
  } else {
    ["-e", "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=/usr/local/bin/xsh-mold-linker"]
  }
  var forge_arguments = []
  if let selected = forge {
    forge_arguments = [
      "-v",
      f"{selected.root}:{forge_mount}:ro",
      "-e",
      f"{codegen.variable}=forge",
      "-e",
      f"XSH_FORGE={forge_root}/bin/forge",
      "-e",
      f"FORGE_BACKEND={forge_root}/lib/librustc_codegen_forge.so",
      "-e",
      "FORGE_HOME=/tmp/forge-home",
      "-e",
      "FORGE_STORE=/work/target/forge-store",
    ]
    for setting in selected.settings {
      forge_arguments += ["-e", setting]
    }
  }
  let target_environment = ["-e", f"{target_flags_variable}={target_rustflags}"]
  let portable = if targets.is_portable(ctx.target) { ["-e", f"{targets.portable_variable}=1"] } else { [] }
  let target_dir = internal_target_dir(ctx, operation)
  let root_native = host_uid == 0 and linux_test_operation(operation)
  let test_uid = if root_native { 1000 } else { host_uid }
  let test_gid = if root_native { 1000 } else { host_gid }
  # Root callers run native tests as uid 1000, so git must accept a checkout
  # that root owns.
  let root_native_environment = if root_native {
    [
      "-e",
      "XSH_ROOT_NATIVE_TESTS=1",
      "-e",
      "GIT_CONFIG_COUNT=1",
      "-e",
      "GIT_CONFIG_KEY_0=safe.directory",
      "-e",
      "GIT_CONFIG_VALUE_0=/work",
    ]
  } else {
    []
  }
  # PID 1 must reap orphaned jobs after an interactive shell exits.
  var argv = ["docker", "run", "--rm", "--init", "--platform", selected_platform]
  if operation == "test-linux-split" or operation == "test-linux-ci-split" {
    argv += ["--memory=1g", "--memory-swap=1g", "-e", "PATH=/work/dev/tests/split-bin:/usr/local/bin:/root/.cargo/bin:/usr/local/sbin:/usr/sbin:/usr/bin:/sbin:/bin:/opt/laputa/bin"]
    if let file = cidfile { argv += ["-v", f"{file.parent()}:/split-control"] }
  }

  # Temporary test fixtures need executable scripts and metadata-only device
  # nodes, so /tmp must allow execution while denying device access.
  if linux_test_operation(operation) {
    argv += ["--tmpfs", "/tmp:rw,nodev,exec,mode=1777"]
  }
  if operation in ["test-linux-split-build", "test-linux-ci-split-build"] {
    argv += ["-v", f"{ctx.target_dir}:/work/dist-target:ro"]
  }

  if let file = cidfile {
    argv += ["--cidfile", file.display()]
  }

  if privileged {
    argv += ["--privileged"]
  }

  match confinement {
    Default => {}
    Namespaces => { argv += ["--security-opt", f"seccomp={ctx.root}/dev/gate-namespaces.seccomp.json"] }
    Isolated => { argv += ["--network", "none"] }
    Cgroups => { argv += ["--cgroupns", "private", "--security-opt", "writable-cgroups=true"] }
  }

  if stress_repeat.trim() != "" {
    argv += ["-e", f"XSH_OS_STRESS_REPEAT={stress_repeat}"]
  }
  for assignment in assignments {
    argv += ["-e", assignment]
  }

  argv += [
    "-v",
    f"{ctx.root}:/work",
    "-v",
    f"{target_dir}:/work/target",
    "-v",
    "xsh-cargo-registry:/root/.cargo/registry",
    "-w",
    "/work",
    "-e",
    f"TARGET={ctx.target.triple}",
    "-e",
    f"DIST_PROFILE={ctx.profile}",
    "-e",
    "CARGO_TARGET_DIR=/work/target",
    "-e",
    "CARGO_BUILD_WARNINGS=deny",
    "-e",
    f"HOST_UID={test_uid}",
    "-e",
    f"HOST_GID={test_gid}",
    @root_native_environment,
    @linker_mounts,
    @linker_environment,
    @forge_arguments,
    @libc_arguments,
    @target_environment,
    @portable,
    @git_mount,
    @lease_mount,
    image,
    @container_command(ctx, operation, build_only, forge),
  ]
  if build_only { argv } else { argv.extend(extra) }
}

proc build_jobs() [env, process, error] -> Result[List[Str], Error] {
  let given = env.get_or("CARGO_BUILD_JOBS", "")?
  return [f"CARGO_BUILD_JOBS={given}"] when given != ""
  # Only Linux has an affinity. Elsewhere the container's own CPU count is the default.
  let cpus = process.affinity() ?? []
  if cpus.len() > MAX_BUILD_JOBS { [f"CARGO_BUILD_JOBS={MAX_BUILD_JOBS}"] } else { [] }
}

## The container arguments that select a distribution build's C library: the
## provider, and for Crabc the pinned product mounted read-only with the sysroot
## identity the build records in its binaries.
export proc dist_libc_arguments(ctx: context.Context) [fs, process, env, error, io] -> Result[List[Str], Error] {
  let provider = libc.dist_provider(ctx.target)?
  return [] when provider == null
  return ["-e", f"{libc.variable}=musl"] when provider == .Musl
  let product = libc.product_root(ctx.root, ctx.target.triple)?
  var identity_arguments = []
  if let identity = libc.sysroot_identity(ctx.root, ctx.target.triple)? {
    identity_arguments = [
      "-e", f"{libc.commit_variable}={identity.commit}",
      "-e", f"{libc.sha256_variable}={identity.sha256}",
    ]
  }
  ["-v", f"{product}:{libc.container_root}:ro", "-e", f"{libc.variable}=crabc", "-e", f"{libc.product_variable}={libc.container_root}", @identity_arguments]
}

## The source identity a distribution build was given, as container environment assignments.
## Only the caller's own environment supplies it: nothing here reads git.
export proc dist_source_identity() [env, error] -> Result[List[Str], Error] {
  let assignments: List[Str] = collect {
    for name in ["XSH_SOURCE_REVISION", "XSH_SOURCE_DIRTY"] {
      let value = env.get_or(name, "")?.trim()
      yield f"{name}={value}" when value != ""
    }
  }
  assignments
}

proc internal_command(
  ctx: context.Context,
  operation: Str,
  privileged: Bool,
  extra: List[Str],
  confinement: Confinement = Default,
  cidfile: Path? = null,
  build_only = false,
  pinned_image: Str? = null,
) [fs, process, env, error, io] -> Result[contract.CommandSpec, Error] {
  if linux_test_operation(operation) {
    internal_target_dir(ctx, operation).mkdir()
    stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  }
  let image = pinned_image ?? (if gate_operation(operation) { resolve_image(ctx)? } else { ensure_image(ctx)? })
  let selected_platform = platform(ctx)?
  let identity = unix.id()?
  let stress_repeat = if operation == "test-linux" { env.get_or("XSH_OS_STRESS_REPEAT", "")? } else { "" }
  let assignments = build_jobs()? + (if operation == "dist" { dist_source_identity()? } else { [] })
  let libc_arguments = if operation == "dist" { dist_libc_arguments(ctx)? } else { [] }
  let available_link_tools = host_link_tools(ctx)?
  let forge = container_forge(ctx, dist: operation == "dist")?
  var common_git = null
  let git_entry = fp"{ctx.root}/.git"
  if gate_operation(operation) or (linux_test_operation(operation) and git_entry.exists() and git_entry.is_file()) {
    common_git = gate_source.common_dir(ctx.root)?
  }
  var shared_lease_dir = null
  if common_git != null {
    let lease_dir = fp"{common_git.parent()}/.work/consolidation/infra"
    lease_dir.mkdir()
    shared_lease_dir = lease_dir
  }
  let argv = internal_argv(
    ctx,
    image,
    selected_platform,
    operation,
    privileged,
    identity.uid,
    identity.gid,
    stress_repeat,
    extra,
    git_common_dir: common_git,
    shared_lease_dir:,
    host_link_tools: available_link_tools,
    confinement:,
    cidfile:,
    build_only:,
    assignments:,
    forge:,
    libc_arguments:,
  )?
  stages.command(
      f"docker-{operation}",
      ctx.target.triple,
      "docker",
      argv,
      ctx.root,
      {},
  )
}

## Runs one container-internal lifecycle operation through the stage diagnostics.
export proc run_internal(ctx: context.Context, operation: Str, privileged: Bool, extra: List[Str]) [fs, process, env, error, io] -> Result[Unit, Error] {
  if operation in ["test-linux-split", "test-linux-ci-split"] {
    let temp = fp"{ctx.root}/.work/tmp"
    temp.mkdir()
    let control = fs.tempdir_in(temp)?
    let directory = control.host_path()?
    let cidfile = fp"{directory}/container.cid"
    let spec = internal_command(ctx, operation, privileged, extra, cidfile:)?
    let wrapper = fp"{ctx.root}/dev/tests/split-docker.sh".display()
    return stages.execute({...spec, executable: wrapper,
      argv: [wrapper, cidfile.display(), directory.display(), @spec.argv]})
  }
  stages.execute(internal_command(ctx, operation, privileged, extra)?)
}

## Returns ownership of the mounted target tree, gate evidence, and consolidation metrics to the host user, then looks for a file that is still
## owned by anyone else. After a cancellation the hook repairs first and leaves a marker, because the deferred repair
## would run its chown as a child of a script that is already being cancelled; the deferred call skips on the marker.
export proc repair_mounted_outputs(ctx: context.Context, after_cancellation = false) [fs, process, env, error, io] -> Result[Unit, Error] {
  let uid = env.get_or("HOST_UID", "")?.trim()
  let gid = env.get_or("HOST_GID", "")?.trim()

  return when uid == "" or gid == ""
  let marker = fp"{ctx.root}/.work/tmp/ownership-repaired-{process.current_pid()?}"
  if ! after_cancellation and marker.exists() {
    marker.remove()
    return
  }
  let container_written = [fp"{ctx.root}/.work/gate", fp"{ctx.root}/.work/consolidation", fp"{ctx.root}/.work/test-records"]
  let outputs = [ctx.target_dir.display(), @[output.display() for output in container_written if output.exists()?]]
  let owner = f"{uid}:{gid}"
  let repair = run.capture --text chown -R $owner @outputs
  let failures = [line for line in repair.stderr.split("\n") if line != ""].len()
  # Alpine BusyBox and GNU find both accept a numeric UID via -user.
  let stray = run.capture --text find @outputs ! -user $uid -print -quit
  let first = stray.stdout.trim()
  if first != "" {
    let command = f"chown -R {uid}:{gid} {outputs.join(" ")}"
    eprint f"ownership repair is unverified ({failures} chown failures; {first} is not owned by the host user); repair it by hand with: {command}"
    return Err(OwnershipError.Unrepaired(file: first, command:, failures:))
  }
  let status = stray.status.shell_code()?
  if status != 0 {
    let detail = stray.stderr.trim().replace("\r", with: "\\r").replace("\n", with: "\\n")[..512]
    eprint f"ownership verification: find exit {status}: {detail}"
    return Err(OwnershipError.VerificationFailed(status:, detail:))
  }
  print "ownership repair verified"
  if after_cancellation {
    stages.ensure_dir(fp"{ctx.root}/.work/tmp")
    marker.write("repaired")
  }
}

type DockerAnswer = {ok: Bool, timed_out: Bool, stderr: Str}

proc ask_docker(ctx: context.Context, arguments: List[Str], timeout_ms: Int) [fs, process, error, io] -> Result[DockerAnswer, Error] {
  stages.ensure_dir(fp"{ctx.root}/.work/tmp")
  let scratch = fs.tempdir_in(fp"{ctx.root}/.work/tmp")?
  let errors = fp"{scratch.host_path()?}/stderr"
  let command = process.command_argv("docker", ["docker", @arguments], cwd: ctx.root, stdout: fp"{scratch.host_path()?}/stdout",
    stderr: errors, timeout: time.millis(timeout_ms))
  match process.run(command) {
    Ok(status) => DockerAnswer(ok: status.ok, timed_out: false, stderr: errors.read_text()?.trim())
    Err(cause) => match cause {
      ProcessError.Timeout {..} => DockerAnswer(ok: false, timed_out: true, stderr: "docker did not answer in time")
      else => { Err(cause) }
    }
  }
}

## Removes a container the gate started, by the ID its cidfile recorded, and verifies it is gone. A client that is
## cancelled can leave the container running; this never touches a container the gate did not start. Each docker
## call is bounded by query_timeout_ms, so a hung daemon makes the removal unverified instead of blocking.
export proc remove_owned_container(ctx: context.Context, cidfile: Path, query_timeout_ms = 10000) [fs, process, error, io, time] -> Result[Unit, Error] {
  return when ! cidfile.exists()
  let id = cidfile.read_text()?.trim()
  return when id == ""
  guard id.byte_len() == 64 else { return Err(ContainerError.InvalidIdentity(detail: "the cidfile does not hold a container ID")) }
  for digit in id {
    return Err(ContainerError.InvalidIdentity(detail: "the cidfile does not hold a container ID")) when digit not in "0123456789abcdef"
  }
  var attempt = 0
  while attempt < 8 {
    let inspection = ask_docker(ctx, ["container", "inspect", "--format", "{{.Id}}", id], query_timeout_ms)?
    return when ! inspection.ok and "No such container" in inspection.stderr
    return Err(ContainerError.Unverified(id:, detail: inspection.stderr)) when ! inspection.ok
    if attempt == 0 {
      let removal = ask_docker(ctx, ["rm", "-f", id], query_timeout_ms)?
      print f"[docker-container-remove target={ctx.target.triple}] docker rm -f {id}"
      print $removal.stderr when ! removal.ok and "No such container" not in removal.stderr and "already in progress" not in removal.stderr
    }
    time.sleep(250 * 1ms)
    attempt += 1
  }
  Err(ContainerError.Survived(id:))
}

proc remove_registry(ctx: context.Context, registry: Path) [fs, process, error, io, time] {
  return when ! registry.exists()
  var failure: Error? = null
  for entry in fs.children(registry)? {
    if entry.name.ends_with(".cid") {
      match remove_owned_container(ctx, entry.path) {
        Ok(_) => entry.path.remove()
        Err(cause) => {
          match cause {
            ContainerError.Unverified {id: id, detail: detail} => print f"container {id} removal is unverified ({detail}); remove it by hand with: docker rm -f {id}"
            ContainerError.Survived {id: id} => print f"container {id} removal is unverified (it survived docker rm -f); remove it by hand with: docker rm -f {id}"
            else => print f"container cleanup failed: {cause.message}"
          }
          failure = cause when failure == null
        }
      }
    }
  }
  if let cause = failure { return Err(cause) }
  registry.remove()
}

proc registry_prefix() [fs, error] -> Result[Str, Error] {
  f"gate-containers-{p"/proc/sys/kernel/hostname".read_text()?.trim()}-"
}

## The directory where this run records the cidfile of every container it starts, so one cancellation hook can
## find them all. It is named for the host, the process and its start time: a reused pid cannot claim another run's
## directory, and a run in a container, which cannot see host pids, never mistakes a host run's registry for a dead one.
export proc owned_container_dir(ctx: context.Context) [fs, process, error] -> Result[Path, Error] {
  let me = process.current_pid()?
  let started = [entry.start_time_ms for entry in process.list()? if entry.pid == me]
  fp"{ctx.root}/.work/tmp/{registry_prefix()?}{me}-{started.get(0) ?? 0}"
}

## Removes every container this run started and verifies each removal, then forgets the registry. An unverifiable
## removal is reported with the container ID and the command that removes it by hand.
export proc remove_owned_containers(ctx: context.Context) [fs, process, error, io, time] -> Result[Unit, Error] {
  remove_registry(ctx, owned_container_dir(ctx)?)
}

## Removes the containers of runs on this host that no longer exist: a registry whose process is gone, or whose pid now
## belongs to a process that started at another time.
export proc sweep_stale_containers(ctx: context.Context) [fs, process, error, io, time] -> Result[Unit, Error] {
  let tmp = fp"{ctx.root}/.work/tmp"
  return when ! tmp.exists()
  let live = [f"{entry.pid}-{entry.start_time_ms}" for entry in process.list()?]
  let prefix = registry_prefix()?
  for entry in fs.children(tmp)? {
    if entry.name.starts_with(prefix) and entry.name[prefix.byte_len()..] not in live {
      match remove_registry(ctx, entry.path) {
        Ok(_) => {}
        Err(_) => {}
      }
    }
  }
}

## Returns the owned container launch status without replacing its raw child code. The container is recorded by a
## cidfile in the run's registry. Whatever way the client ends, a container that is still present is removed and its
## removal verified. A cancellation hook removes the registered containers before the client can be killed.
export proc run_internal_status(ctx: context.Context, operation: Str, privileged: Bool, extra: List[Str], confinement: Confinement = Default) [fs, process, env, error, io, time] -> Result[Status, Error] {
  sweep_stale_containers(ctx)
  let image = if gate_operation(operation) { resolve_image(ctx)? } else { ensure_image(ctx)? }
  let steps = if gate_operation(operation) { [true, false] } else { [false] }
  var outcome: Result[Status, Error]? = null
  for build_only in steps {
    let registry = owned_container_dir(ctx)?
    let cidfile = fp"{registry}/{operation}-{time.monotonic()?}.cid"
    let spec = internal_command(ctx, operation, privileged, extra, confinement:, cidfile:, build_only:, pinned_image: image)?
    registry.mkdir()
    print f"[{spec.stage}{if build_only { "-build" } else { "" }} target={spec.target}] {spec.argv.join(" ")}"
    let is_split = operation in ["test-linux-split", "test-linux-ci-split"]
    let executable = if is_split { fp"{ctx.root}/dev/tests/split-docker.sh".display() } else { spec.executable }
    let argv = if is_split { [executable, cidfile.display(), registry.display(), @spec.argv] } else { spec.argv }
    let ran = try { process.run(process.command_argv(executable, argv, cwd: spec.cwd, env: spec.environment))? }
    remove_owned_container(ctx, cidfile)
    cidfile.remove()
    if is_split {
      fp"{registry}/ready".remove()
      fp"{registry}/go".remove()
    }
    registry.remove() when (fs.children(registry)? |> count()) == 0
    outcome = ran
    break when ! build_only
    match ran {
      Ok(status) => { return Ok(status) when ! status.ok }
      Err(cause) => { return Err(cause) }
    }
  }
  outcome ?? Err(ContainerError.InvalidIdentity(detail: "no container step ran"))
}
