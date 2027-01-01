##! Host-dispatched installation with explicit Darwin signing and Linux linker setup.
use cargo_steps
use context
use stage as stages
use targets

## Returns the user's installation bin directory without mutating parent environment state.
export proc bin_dir() [fs, env, error] -> Result[Path, Error] {
  let configured_home = env.get_or("HOME", "")?.trim()
  let home = if configured_home == "" { user.current()?.home } else { fp"{configured_home}" }
  let destination = fp"{home}/usr/bin"
  stages.ensure_dir(destination)
  destination
}

## Installs signed Darwin release products and tolerates only a missing quarantine attribute.
export proc install_darwin(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  guard ctx.target.triple == "aarch64-apple-darwin" else {
    return Err(
      stages.StageError.Failed(
        stage: "install-darwin",
        target: ctx.target.triple,
        detail: "Darwin installation requires aarch64-apple-darwin; unset TARGET to use the host default",
      ),
    )
  }

  let inherited_rustflags = env.get_or("RUSTFLAGS", "")?
  let inherited_cflags = env.get_or("CFLAGS_aarch64_apple_darwin", "")?
  let environment = targets.distribution_env(
    ctx.target,
    inherited_rustflags,
    inherited_cflags,
    ctx.darwin_deployment_target,
  )?
  let build_std_value = env.get_or("INSTALL_BUILD_STD_FLAGS", targets.build_std_flags)?
  var build_std = []

  if build_std_value.trim() != "" {
    build_std = process.argv_words(build_std_value)?
  }

  cargo_steps.run_build(
    stages.command(
      "install-darwin-build",
      ctx.target.triple,
      "cargo",
      [
        "cargo",
        "build",
        "--release",
        "--target",
        ctx.target.triple,
        @build_std,
        "-p",
        "xsh",
        "--bin",
        "xsh",
        "--no-default-features",
        "--features",
        targets.distribution_features,
      ],
      ctx.root,
      environment,
    ),
  )
  cargo_steps.run_build(
    stages.command(
      "install-darwin-test-tool-build",
      ctx.target.triple,
      "cargo",
      [
        "cargo",
        "build",
        "--release",
        "--target",
        ctx.target.triple,
        @build_std,
        "-p",
        "xsht",
        "--bin",
        "xsht",
        "--no-default-features",
        "--features",
        targets.distribution_test_features,
      ],
      ctx.root,
      environment,
    ),
  )
  let destination_dir = bin_dir()?
  let supplied_flags = env.get_or("DARWIN_CODESIGN_FLAGS", "")?
  var signing_flags = process.argv_words(supplied_flags)?
  let entitlements = env.get_or("DARWIN_CODESIGN_ENTITLEMENTS", "")?.trim()

  if entitlements != "" {
    signing_flags += ["--entitlements", entitlements]
  }

  for product in targets.programs {
    let source = fp"{ctx.target_dir}/{ctx.target.triple}/release/{product}"
    let destination = fp"{destination_dir}/{product}"
    fs.install(source, destination, 0o755, parents: true, overwrite: true)
    let codesign_argv = ["codesign", "-fs", "-", @signing_flags, destination.display()]
    stages.execute(
      stages.command(
        "install-darwin-codesign",
        ctx.target.triple,
        "codesign",
        codesign_argv,
        ctx.root,
        {},
      ),
    )
    let xattr = run.capture --text xattr -d com.apple.quarantine $destination

    if ! xattr.status.ok and "No such xattr" not in xattr.stderr {
      return Err(
        stages.StageError.Failed(
          stage: "install-darwin-xattr",
          target: ctx.target.triple,
          detail: f"failed to remove quarantine from {destination}",
        ),
      )
    }
  }
  stages.execute(stages.shell_link(ctx.target.triple, destination_dir, ctx.root))
}

pure linux_environment(triple: Str, search_path: Str, rustflags: Str) -> Result[Record, Error] {
  let common = {PATH: search_path, CC: "clang", AR: "llvm-ar"}
  match triple {
    "x86_64-unknown-linux-musl" => {
      ...common,
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: "clang",
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: rustflags,
    }
    "aarch64-unknown-linux-musl" => {
      ...common,
      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER: "clang",
      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: rustflags,
    }
    else => Err(targets.TargetError.Unsupported(target: triple))
  }
}

## Installs Linux products with the existing clang, llvm-ar, and lld contract.
export proc linux_install(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  if ctx.target.triple != "x86_64-unknown-linux-musl" and ctx.target.triple != "aarch64-unknown-linux-musl" {
    return Err(
      stages.StageError.Failed(
        stage: "install-linux",
        target: ctx.target.triple,
        detail: "Linux installation supports x86_64-unknown-linux-musl and aarch64-unknown-linux-musl",
      ),
    )
  }

  if ! targets.native_execution(ctx.target, ctx.host_os, ctx.host_arch) {
    return Err(
      stages.StageError.Failed(
        stage: "install-linux",
        target: ctx.target.triple,
        detail: "Linux installation requires the host-native target; unset TARGET to use the host default",
      ),
    )
  }

  let path_value = env.get_or("PATH", "")?
  let rustflags = env.get_or(
    "LINUX_INSTALL_RUSTFLAGS",
    f"-C target-feature=+crt-static -C link-arg=-B{ctx.root}/tools -C link-arg=-fuse-ld=lld",
  )?
  let environment = linux_environment(
    ctx.target.triple,
    f"{env.get_or("HOME", "")?}/.cargo/bin:{path_value}",
    rustflags,
  )?
  cargo_steps.run_build(
    stages.command(
      "install-linux-build",
      ctx.target.triple,
      "cargo",
      [
        "cargo",
        "build",
        "--release",
        "--target",
        ctx.target.triple,
        "-p",
        "xsh",
        "--bin",
        "xsh",
        "--no-default-features",
        "--features",
        targets.distribution_features,
      ],
      ctx.root,
      environment,
    ),
  )
  cargo_steps.run_build(
    stages.command(
      "install-linux-test-tool-build",
      ctx.target.triple,
      "cargo",
      [
        "cargo",
        "build",
        "--release",
        "--target",
        ctx.target.triple,
        "-p",
        "xsht",
        "--bin",
        "xsht",
        "--no-default-features",
        "--features",
        targets.distribution_test_features,
      ],
      ctx.root,
      environment,
    ),
  )
  let destination_dir = bin_dir()?

  for product in targets.programs {
    fs.install(
      fp"{ctx.target_dir}/{ctx.target.triple}/release/{product}",
      fp"{destination_dir}/{product}",
      0o755,
      parents: true,
      overwrite: true,
    )
  }
  stages.execute(stages.shell_link(ctx.target.triple, destination_dir, ctx.root))
}

## Dispatches installation to the current supported host family.
export proc install(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  return install_darwin(ctx) when ctx.host_os == .Darwin

  return linux_install(ctx) when ctx.host_os == .Linux

  return Err(
    stages.StageError.Failed(
      stage: "install",
      target: ctx.target.triple,
      detail: "unsupported host policy",
    ),
  )
}
