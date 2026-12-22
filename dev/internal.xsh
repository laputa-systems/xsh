##! Container-internal lifecycle commands invoked directly by Docker through XSH.
use build
use ci_shards
use context
use dist
use docker
use gates
use stage as stages
use test_workflows

## Builds and verifies distribution products inside the selected Linux container.
export proc container_dist(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  stages.ensure_dir(ctx.target_dir)
  defer docker.repair_mounted_outputs(ctx)
  build.prepare_native_musl(ctx)
  dist.native_dist(ctx, "DIST_DOCKER_BUILD_STD_FLAGS")
}

proc ensure_container_test_identity(ctx: context.Context) [fs, process, env, error, io] {
  return unless p"/.dockerenv".exists() and unix.id()?.euid == 0
  let uid = env.get("HOST_UID")?.trim() as Int
  let gid = env.get("HOST_GID")?.trim() as Int
  guard uid > 0 and gid >= 0 else {
    return Err(stages.StageError.Failed(stage: "linux-test-user",
      target: ctx.target.triple, detail: "Linux tests require a non-root UID and a valid GID"))
  }
  var group_name = f"xsh-test-{gid}"
  if let Ok(existing_group) = group.by_gid(gid) {
    group_name = existing_group.name
  } else {
    stages.execute(stages.command("linux-test-group", ctx.target.triple, "addgroup",
      ["addgroup", "-g", f"{gid}", group_name], ctx.root, {}))
  }
  if user.by_uid(uid) is Err(_) {
    stages.execute(stages.command("linux-test-user", ctx.target.triple, "adduser",
      ["adduser", "-HD", "-u", f"{uid}", "-G", group_name, f"xsh-test-{uid}"], ctx.root, {}))
  }
}

## Runs target-correct process, debug, native, and privileged gates.
export proc linux_developer_test(ctx: context.Context) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  stages.ensure_dir(ctx.target_dir)
  defer docker.repair_mounted_outputs(ctx)
  ensure_container_test_identity(ctx)
  stages.execute(stages.command("linux-git-safe-directory", ctx.target.triple, "git",
    ["git", "config", "--global", "--add", "safe.directory", ctx.root.display()], ctx.root, {}))
  let repeat = env.get_or("XSH_OS_STRESS_REPEAT", "25")?
  let profile = test_workflows.execution_profile()?
  let requested = env.get_or("XSH_CI_TEST_PART", "all")?
  let part = if profile == .Dist and requested == "all" {
    test_workflows.NativePrebuilt
  } else {
    test_workflows.test_part(requested)?
  }
  let shard = ci_shards.parse_shard(env.get_or("XSH_CI_SHARD", "1/1")?)?
  env ({XSH_OS_STRESS_REPEAT: repeat}) {
    test_workflows.full(ctx, profile, privileged: true, part:, shard:)
  }
}

## Developer and CI Linux tests share the same target and gate contract.
export proc linux_ci_test(ctx: context.Context) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  linux_developer_test(ctx)
}

## Builds the verification products and test executable the split container runs,
## and the test-capable xsh for the dist native suite, in the target root that
## container mounts.
export proc linux_split_build(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  stages.ensure_dir(ctx.target_dir)
  defer docker.repair_mounted_outputs(ctx)
  let profile = test_workflows.execution_profile()?
  if profile == .Dist {
    return Err(error.failure("split tests require a buildable profile, not dist"))
  }
  test_workflows.prepare_split_build(ctx)
}

## Runs the resource-sensitive infinite-device tests under their bounded container.
export proc linux_split_resource_test(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  stages.ensure_dir(ctx.target_dir)
  defer docker.repair_mounted_outputs(ctx)
  stages.execute(stages.command("linux-split-git-safe-directory", ctx.target.triple, "git",
    ["git", "config", "--global", "--add", "safe.directory", ctx.root.display()], ctx.root, {}))
  let profile = test_workflows.execution_profile()?
  if profile == .Dist {
    return Err(error.failure("split tests require a buildable profile, not dist"))
  }
  test_workflows.run_commands([
    stages.command(
      "linux-split-resource-test",
      ctx.target.triple,
      "cargo",
      [
        "cargo",
        "test",
        "--locked",
        "--profile",
        test_workflows.profile_name(profile),
        "--target",
        ctx.target.triple,
        "-p",
        "xsh",
        "--test",
        "core_compat_extra",
        "split::",
        "--",
        "--test-threads=1",
      ],
      ctx.root,
      test_workflows.cargo_environment(ctx)?,
    ),
  ])
}

proc gate_git_directory(ctx: context.Context) [process, error, io] {
  stages.execute(stages.command("gate-git-safe-directory", ctx.target.triple, "git",
    ["git", "config", "--global", "--add", "safe.directory", ctx.root.display()], ctx.root, {}))
}

## Runs selected Linux lane checks inside the pinned container.
export proc gate_lane(ctx: context.Context, paths: List[Str]) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  defer docker.repair_mounted_outputs(ctx)
  gates.lane(ctx, paths)
}

## Requires the explicit gate-full operation before resolving the manual container sequence.
export proc gate_full(ctx: context.Context, operation: Str) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  return Err(gates.PlanError.Invalid(detail: "manual container dispatch requires gate-full operation identity")) when operation != "gate-full"
  let request = gates.parse_request(["--full"])?
  let profile = test_workflows.execution_profile()?
  let _ = gates.full_plan(ctx, profile)?
  stages.ensure_dir(ctx.target_dir)
  defer docker.repair_mounted_outputs(ctx)
  gate_git_directory(ctx)
  gates.batch(ctx, request)
}

## Repairs the bind-mounted coverage result directory after container work completes.
export proc repair_coverage(ctx: context.Context) [process, env, error, io] -> Result[Unit, Error] {
  let uid = env.get_or("HOST_UID", "")?.trim()
  let gid = env.get_or("HOST_GID", "")?.trim()

  return when uid == "" or gid == ""

  stages.execute(
    stages.command(
      "coverage-ownership-repair",
      ctx.target.triple,
      "chown",
      ["chown", "-R", f"{uid}:{gid}", ctx.coverage_dir.display()],
      ctx.root,
      {},
    ),
  )
}

## Runs the existing coverage program from the privileged coverage container.
export proc container_coverage(ctx: context.Context) [process, env, error, io] -> Result[Unit, Error] {
  defer repair_coverage(ctx)
  stages.execute(
    stages.command(
      "coverage-container",
      ctx.target.triple,
      "cargo",
      [
        "cargo",
        "run",
        "--quiet",
        "-p",
        "xsh",
        "--bin",
        "xsh",
        "--",
        "tools/cov-linux.xsh",
      ],
      ctx.root,
      {},
    ),
  )
}
