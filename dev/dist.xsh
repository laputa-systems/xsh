##! Distribution build selection, target environment, normalization, and verification.
use cargo_steps
use context
use docker
use libc
use stage as stages
use targets
use test_workflows as tests
use verify

# Closed Docker execution policy.
enum DockerPolicy {
    Auto,
    Always,
    Never,
}

## Decodes the CLI Docker policy before distribution dispatch.
export pure parse_docker_policy(value: Str) -> Result[DockerPolicy, Error] {
  match value {
    "auto" => Auto
    "always" => Always
    "never" => Never
    else => Err(
      stages.StageError.Failed(
        stage: "dist",
        target: "",
        detail: f"unsupported Docker policy {value}",
      ),
    )
  }
}

## Parses a whitespace-delimited Cargo override without using a shell boundary.
export proc cargo_words(value: Str) [process, error] -> Result[List[Str], Error] {
  return [] when value.trim() == ""

  process.argv_words(value)?
}

## Resolves one Cargo profile product path before normalization.
export pure profile_product_path(target_dir: Path, triple: Str, profile: Str, product: Str) -> Path {
  fp"{target_dir}/{triple}/{targets.profile_directory(profile)}/{product}"
}

## Resolves one stable final distribution product path.
export pure distribution_product_path(target_dir: Path, triple: Str, product: Str) -> Path {
  fp"{target_dir}/{triple}/dist/{product}"
}

## Copies non-dist profile output into the stable distribution artifact directory.
export proc normalize(ctx: context.Context) [fs, error] -> Result[Unit, Error] {
  let profile_dir = targets.profile_directory(ctx.profile)
  let dist_dir = fp"{ctx.target_dir}/{ctx.target.triple}/dist"

  return when profile_dir == "dist"

  stages.ensure_dir(dist_dir)

  for product in targets.programs {
    let source = profile_product_path(ctx.target_dir, ctx.target.triple, profile_dir, product)
    let destination = distribution_product_path(ctx.target_dir, ctx.target.triple, product)
    fs.install(source, destination, 0o755, parents: true, overwrite: true)
  }
}

## Executes the native Cargo distribution build with scoped target-specific environment.
export proc native_dist(
  ctx: context.Context,
  build_std_variable: Str,
) [fs, process, env, error, io] -> Result[Unit, Error] {
  let inherited_rustflags = env.get_or("RUSTFLAGS", "")?
  let cflags_name = targets.cflags_variable(ctx.target.triple)?
  let inherited_cflags = env.get_or(cflags_name, "")?
  let environment = targets.distribution_env(
    ctx.target,
    inherited_rustflags,
    inherited_cflags,
    ctx.darwin_deployment_target,
  )?
  let crabc_product = if libc.dist_provider(ctx.target)? == libc.Crabc {
    libc.product_root(ctx.root, ctx.target.triple)?
  } else {
    null
  }
  let selected_environment = if let product = crabc_product {
    let host_linker = env.get_or(libc.linker_variable(ctx.target)?, "")?.trim()
    let identity = libc.sysroot_identity(ctx.root, ctx.target.triple)?
    libc.crabc_environment(ctx.target, environment, product.display(), ctx.root.display(),
      if host_linker == "" { "cc" } else { host_linker }, identity)?
  } else {
    environment
  }
  let build_std = cargo_words(env.get_or(build_std_variable, targets.build_std_flags)?)?
  let product_argv = [
    "cargo",
    "build",
    "--locked",
    "--profile",
    ctx.profile,
    @build_std,
    "--target",
    ctx.target.triple,
    "-p",
    "xsh",
    "--no-default-features",
    "--features",
    targets.distribution_features,
    "--bin",
    "xsh",
  ]
  cargo_steps.run_build(
    stages.command(
      "dist-build",
      ctx.target.triple,
      "cargo",
      product_argv,
      ctx.root,
      selected_environment,
    ),
  )
  let test_tool_argv = [
    "cargo",
    "build",
    "--locked",
    "--profile",
    ctx.profile,
    @build_std,
    "--target",
    ctx.target.triple,
    "-p",
    "xsht",
    "--no-default-features",
    "--features",
    targets.distribution_test_features,
    "--bin",
    "xsht",
  ]
  cargo_steps.run_build(
    stages.command(
      "dist-test-tool-build",
      ctx.target.triple,
      "cargo",
      test_tool_argv,
      ctx.root,
      selected_environment,
    ),
  )
  normalize(ctx)
  stages.execute(stages.shell_link(ctx.target.triple, fp"{ctx.target_dir}/{ctx.target.triple}/dist", ctx.root))
  cargo_steps.run_build(
    stages.command(
      "dist-test-helper-build",
      ctx.target.triple,
      "cargo",
      [
        "cargo",
        "build",
        "--locked",
        "--profile",
        ctx.profile,
        @build_std,
        "--target",
        ctx.target.triple,
        "-p",
        "xsh",
        "--no-default-features",
        "--features",
        targets.distribution_features,
        "--bin",
        "xsh-test-helper",
      ],
      ctx.root,
      selected_environment,
    ),
  )
  let helper_source = profile_product_path(ctx.target_dir, ctx.target.triple, ctx.profile, "xsh-test-helper")
  let helper_destination = distribution_product_path(ctx.target_dir, ctx.target.triple, "xsh-test-helper")
  if helper_source != helper_destination {
    fs.install(helper_source, helper_destination, 0o755, parents: true, overwrite: true)
  }
  verify.verify_all(ctx, targets.native_execution(ctx.target, ctx.host_os, ctx.host_arch))
  if let product = crabc_product {
    verify.crabc_links(ctx, product)
  }
}

## Selects native or Docker distribution execution from the public policy value.
export proc build_distribution(
  ctx: context.Context,
  docker_policy: DockerPolicy,
  ci: Bool,
) [fs, process, env, error, io] -> Result[Unit, Error] {
  let native_possible = targets.native_execution(ctx.target, ctx.host_os, ctx.host_arch)
  let use_docker = match docker_policy {
    Always => true,
    Never => false,
    Auto => ! native_possible,
  }

  if use_docker {
    stages.ensure_dir(fp"{ctx.root}/.work/tmp")
    docker.run_internal(ctx, "dist", false, [])
  } else {
    native_dist(ctx, "DIST_BUILD_STD_FLAGS")
  }

  if ci {
    verify.verify_all(ctx, native_possible)
  }
  if native_possible {
    tests.write_native_plan(ctx, tests.Dist)
  }
}
