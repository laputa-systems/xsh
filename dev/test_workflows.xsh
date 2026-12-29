##! Optimized process tests, debug assertions, and native corpus execution.
use cargo_steps
use ci_shards
use codegen
use context
use docker
use stage as stages
use stage_contract as contract
use targets

## External corpus formatting stays available as an explicit test; automatic
## verification covers this repository and individually migrated source files.
export const sibling_syntax_exclusions = ["--skip", "syntax::formatter_is_idempotent_on_laputa_corpus"]

const repository_lint_budget_test_filter = "lint_performance::repository_lint_is_clean_within_wall_budget"

## Test cases omitted from broad XSHT integration runs, including the separately guarded lint budget case.
export const xsht_integration_exclusions = [
  "--skip", "lint_format_invariance::formatting_preserves_lints_on_laputa_corpus",
  "--skip", repository_lint_budget_test_filter,
]

## Modules of `core_compat_extra` whose tests need root; ordinary runs ignore
## them and the privileged stage runs them with `--ignored`.
export const privileged_core_compat_filters = ["privilege::", "rm::", "cp::privileged::"]

## The `oxish-client` test harnesses that need no server and no OpenSSH binary:
## they run against the client crate's scripted peer, so every Rust run takes
## them. The connect, exec, stream and agent harnesses need the Docker OpenSSH
## fixture, and known_hosts compares with `ssh-keygen -F`.
export const ssh_offline_harnesses = [
  "fifo", "hash_wipe", "policy", "protocol", "hostile", "authentication",
  "descriptors", "review_probes", "wipe", "private_key_wipe",
]

## A library crate and its test harnesses.
export type LibraryCrate = {package: Str, tests: List[Str]}

## The library crates whose tests need no XSH product, with the harnesses under
## each crate's `tests/`.
export const library_crates: List[LibraryCrate] = [
  {package: "xsh-archive", tests: ["create", "extract", "files", "interop", "interrupted", "publication", "reading", "rooted", "staging"]},
  {package: "xsh-codec", tests: ["borrowed_decoder", "gzip_profile", "memory"]},
  {package: "xsh-fs", tests: ["discover", "indexed_scan", "newest", "planned", "remove", "stale"]},
  {package: "xsh-net", tests: ["explicit_dns"]},
  {package: "xsh-registry", tests: ["api_reference", "standard_module_contracts"]},
  {package: "xsh-root", tests: ["journal", "mutation", "security", "thread_limit"]},
]

## A step's stage and the Cargo arguments that select its one test executable.
export type LibraryTest = {stage: Str, selection: List[Str]}

const products_stage = "test-products"

## The profiles whose binaries process and native tests accept. `dist` names
## the shipped products that `cargo dev dist` built, which tests run without
## rebuilding.
export enum TestProfile { Verification, Release, Dist }

## The executable products available to test plans.
export enum Product { Xsh, Xsht, Xshi }

## The share of the full contract one runner executes. The two build parts
## compile every product and test executable once between them, on separate
## machines: `BuildLib` the `xsh` library's tests, which only that part
## compiles, and `BuildXsh` everything else, so the `xsh` library builds once
## for the products and every other test executable. `Rust` and `Native` run
## their tests from those builds.
export enum TestPart { All, BuildLib, BuildXsh, Rust, Native, NativePrebuilt }

## An unknown `XSH_CI_TEST_PART` value.
export error TestPartError = Unsupported(part: Str)

## Parses a test part name. Only CI consumers with a product receipt use `native-prebuilt`.
export pure test_part(name: Str) -> Result[TestPart, Error] {
  match name {
    "all" => Ok(All)
    "build-lib" => Ok(BuildLib)
    "build-xsh" => Ok(BuildXsh)
    "rust" => Ok(Rust)
    "native" => Ok(Native)
    "native-prebuilt" => Ok(NativePrebuilt)
    else => Err(TestPartError.Unsupported(part: name))
  }
}

## An explicitly requested profile that cannot run the test contract.
export error TestProfileError = Unsupported(profile: Str)

## Converts the closed test profile into Cargo's profile directory name.
export pure profile_name(profile: TestProfile) -> Str {
  match profile {
    Verification => "verification"
    Release => "release"
    Dist => "dist"
  }
}

pure product_name(product: Product) -> Str {
  match product {
    Xsh => "xsh"
    Xsht => "xsht"
    Xshi => "xshi"
  }
}

## Returns every executable that a full process-test plan may run. `Xshi` is a
## link to `Xsh`, which only a case that names it needs.
export pure all_products() -> List[Product] {
  [Xsh, Xsht]
}

## Packaging and tests have independent defaults; an explicit override must
## name a profile whose binaries process tests accept. `dist` tests the
## products `cargo dev dist` already built.
export proc execution_profile() [env, error] -> Result[TestProfile, Error] {
  let requested = env.get_or("DIST_PROFILE", "verification")?
  match requested {
    "verification" => Verification
    "release" => Release
    "dist" => Dist
    else => Err(TestProfileError.Unsupported(profile: requested))
  }
}

## Resolves a product built with an explicit target and accepted test profile.
export pure product_path(ctx: context.Context, profile: TestProfile, product: Product) -> Path {
  fp"{ctx.target_dir}/{ctx.target.triple}/{profile_name(profile)}/{product_name(product)}"
}

## The verification `xsh` the Linux split build leaves for native-test children that need the test module, TestContext, fakes or fixture overrides.
export pure dist_test_xsh(ctx: context.Context) -> Path {
  fp"{ctx.target_dir}/linux-test/{ctx.target.triple}/verification/xsh"
}

## Every Linux command uses the container's pinned static musl link contract.
export pure cargo_environment(ctx: context.Context) -> Result[Record, Error] {
  return targets.docker_test_env(ctx.target.triple) when ctx.target.os == "linux"

  {MACOSX_DEPLOYMENT_TARGET: ctx.darwin_deployment_target}
}

## Selects release-build flags for the host or a caller-selected target linker.
export proc release_cargo_environment(ctx: context.Context) [env, error] -> Result[Record, Error] {
  let defaults = cargo_environment(ctx)?
  match ctx.target.triple {
    "x86_64-unknown-linux-musl" => {
      let rustflags = env.get_or("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS", "")?
      if rustflags != "" {
        return {CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: rustflags}
      }
      return {CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: targets.host_driver_rustflags} when env.get_or("CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER", "")? == ""
      defaults
    }
    "aarch64-unknown-linux-musl" => {
      let rustflags = env.get_or("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS", "")?
      if rustflags != "" {
        return {CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: rustflags}
      }
      return {CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: targets.host_driver_rustflags} when env.get_or("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER", "")? == ""
      defaults
    }
    "aarch64-apple-darwin" => {
      let rustflags = env.get_or("CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS", "")?
      if rustflags != "" {
        return {
          MACOSX_DEPLOYMENT_TARGET: ctx.darwin_deployment_target,
          CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS: rustflags,
        }
      }
      defaults
    }
    else => defaults
  }
}

## Builds the exact release XSHT integration command for the repository lint budget test.
export pure repository_lint_budget_test(ctx: context.Context) -> Result[contract.CommandSpec, Error] {
  stages.command(
    "check-lint",
    ctx.target.triple,
    "cargo",
    [
      "cargo",
      "test",
      "--release",
      "--target",
      ctx.target.triple,
      "-p",
      "xsht",
      "--test",
      "integration",
      repository_lint_budget_test_filter,
      "--",
      "--exact",
      "--test-threads=1",
      "--nocapture",
    ],
    ctx.root,
    cargo_environment(ctx)?,
  )
}

pure product_build_arguments(product: Product) -> List[Str] {
  let name = product_name(product)
  match product {
    Xsh => ["-p", name, "--bins"]
    Xsht => ["-p", name, "--bin", name]
    Xshi => []
  }
}

## Builds the selected products, and links `xshi` to `xsh` when it is selected; an
## empty selection schedules no Cargo command.
## The `dist` products come from `cargo dev dist` and are never rebuilt here:
## the dist profile with immediate-abort would overwrite them with a test-safe
## binary, and its feature and target flags differ from a test build.
export pure product_builds(
  ctx: context.Context,
  profile: TestProfile,
  products: List[Product],
) -> Result[List[contract.CommandSpec], Error] {
  return [] when products.is_empty()
  if profile == Dist {
    return Err(error.failure("dist products are built by cargo dev dist and are not rebuilt for tests"))
  }

  let product_arguments = collect {
    for product in products {
      yield @product_build_arguments(product)
    }
  }
  [stages.command(
    products_stage, ctx.target.triple, "cargo",
    ["cargo", "build", "--locked", "--profile", profile_name(profile), "--target", ctx.target.triple, @product_arguments],
    ctx.root, cargo_environment(ctx)?,
  ), @if Xshi in products {
    [stages.shell_link(ctx.target.triple, product_path(ctx, profile, Xshi).parent(), ctx.root)]
  } else {
    []
  }]
}

pure xsh_test_targets(ctx: context.Context) -> List[Str] {
  var targets = [
    "integration",
    "ambient_fs_policy",
    "symbol_plateau",
    "core_compat_boundaries",
    "core_compat_extra",
  ]
  targets += ["fs_transfer"] when ctx.target.os == "linux"
  targets
}

pure test_build_arguments(ctx: context.Context, profile: TestProfile) -> List[Str] {
  ["cargo", "test", "--no-run", "--locked", "--profile", profile_name(profile), "--target", ctx.target.triple]
}

pure test_selection(targets: List[Str]) -> List[Str] {
  collect {
    for target in targets {
      yield @["--test", target]
    }
  }
}

## Compiles the `xsh` library's own tests. Cargo applies `--lib` to every
## selected package, so this and the `oxish-client` library tests build apart
## from the test targets of the same packages.
export pure xsh_lib_prebuilds(
  ctx: context.Context,
  profile: TestProfile,
) -> Result[List[contract.CommandSpec], Error] {
  [stages.command("test-build-xsh-lib", ctx.target.triple, "cargo",
    [@test_build_arguments(ctx, profile), "-p", "xsh", "--lib"], ctx.root, cargo_environment(ctx)?)]
}

## Compiles the test executables of `rust_plan` other than the `xsh` library
## tests. The second command compiles the `xsht`, `xshi` and `oxish-client` library
## tests with the SSH harness tests, reusing the ordinary library builds.
export pure test_executable_prebuilds(
  ctx: context.Context,
  profile: TestProfile,
  privileged = false,
) -> Result[List[contract.CommandSpec], Error] {
  let environment = cargo_environment(ctx)?
  let build = test_build_arguments(ctx, profile)
  var targets = xsh_test_targets(ctx)
  targets += ["linux_priv"] when privileged
  targets += ["soundness", "allocator", "fork", "global", "xshi_cli", "xshi_parity", "stdlib_preparation"]
  [
    stages.command("test-build-executables", ctx.target.triple, "cargo",
      [@build, "-p", "xsh", "-p", "xsh-allocator", "-p", "xsh-fuzz", "-p", "xsht", "-p", "xshi", @test_selection(targets)], ctx.root, environment),
    stages.command("test-build-ssh", ctx.target.triple, "cargo",
      [@build, "-p", "oxish-client", "-p", "xsht", "-p", "xshi", "--lib", @ssh_harness_selection()], ctx.root, environment),
    @[stages.command(f"test-build-{library.package}", ctx.target.triple, "cargo",
      [@build, "-p", library.package, "--tests"], ctx.root, environment) for library in library_crates],
  ]
}

## Compiles every test executable of `rust_plan` without running it. The CI
## build parts run these builds on separate machines.
export pure rust_prebuilds(
  ctx: context.Context,
  profile: TestProfile,
  privileged = false,
) -> Result[List[contract.CommandSpec], Error] {
  [
    @xsh_lib_prebuilds(ctx, profile)?,
    @test_executable_prebuilds(ctx, profile, privileged)?,
  ]
}

## One step for each library crate's unit tests and for each of its harnesses,
## because a Linux test step runs exactly one test executable.
export pure library_tests() -> List[LibraryTest] {
  collect {
    for library in library_crates {
      yield {stage: f"test-{library.package}-unit", selection: ["-p", library.package, "--lib"]}
      for name in library.tests {
        yield {stage: f"test-{library.package}-{name}", selection: ["-p", library.package, "--test", name]}
      }
    }
  }
}

# `--test NAME` for each offline `oxish-client` harness.
pure ssh_harness_selection() -> List[Str] {
  test_selection(ssh_offline_harnesses)
}

## Specifies process boundaries once so ordinary tests and coverage run the
## same targets. The native corpus is a separate step, avoiding a second full
## run through the root integration wrapper.
export pure rust_plan(
  ctx: context.Context,
  profile: TestProfile,
  privileged = false,
) -> Result[List[contract.CommandSpec], Error] {
  let environment = cargo_environment(ctx)?
  let profile_args = ["--locked", "--profile", profile_name(profile), "--target", ctx.target.triple]
  var plan = product_builds(ctx, profile, all_products())?
  for target in xsh_test_targets(ctx) {
    plan += [stages.command(f"test-rust-{target}", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--test", target, "--",
        "--skip", "split::", "--skip", "runtime::coverage::"],
      ctx.root, environment)]
  }
  plan += [
    stages.command("test-soundness", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-fuzz", "--test", "soundness"], ctx.root, environment),
    stages.command("test-lib", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--lib"], ctx.root, environment),
    stages.command("test-xsht-unit", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsht", "--lib"], ctx.root, environment),
    stages.command("test-allocator-unit", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--lib"], ctx.root, environment),
    stages.command("test-allocator-raw", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--test", "allocator"], ctx.root, environment),
    stages.command("test-allocator-fork", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--test", "fork"], ctx.root, environment),
    stages.command("test-allocator-global", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--test", "global"], ctx.root, environment),
  ]
  for index in range(1, ci_shards.LINT_SLICES + 1) {
    plan += [stages.command(ci_shards.lint_slice_unit(index), ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsht", "--test", "integration", ci_shards.SPLIT_FILTER, "--", @sibling_syntax_exclusions, @xsht_integration_exclusions],
      ctx.root, environment)]
  }
  plan += [
    stages.command(ci_shards.SPLIT_REST, ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsht", "--test", "integration", "--", "--skip", ci_shards.SPLIT_FILTER, @sibling_syntax_exclusions, @xsht_integration_exclusions], ctx.root, environment),
  ]
  plan += [stages.command("test-ssh-unit", ctx.target.triple, "cargo",
    ["cargo", "test", @profile_args, "-p", "oxish-client", "--lib"], ctx.root, environment)]
  for harness in ssh_offline_harnesses {
    plan += [stages.command(f"test-ssh-{harness}", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "oxish-client", "--test", harness], ctx.root, environment)]
  }
  plan += [
    stages.command("test-xshi-unit", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xshi", "--lib"], ctx.root, environment),
    stages.command("test-xshi-cli", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--test", "xshi_cli"], ctx.root, environment),
    stages.command("test-xshi-parity", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--test", "xshi_parity", "--", "--test-threads=4"], ctx.root, environment),
    stages.command("test-xshi-preparation", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xshi", "--test", "stdlib_preparation"], ctx.root, environment),
    @[stages.command(library.stage, ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, @library.selection], ctx.root, environment) for library in library_tests()],
  ]
  if privileged {
    plan += [
      stages.command("test-linux-priv-core_compat_extra", ctx.target.triple, "cargo",
        ["cargo", "test", @profile_args, "-p", "xsh", "--test", "core_compat_extra",
          "--", "--ignored", "--nocapture", @privileged_core_compat_filters,
          "--skip", "cp::privileged::test_cp_recursive_block_device_",
          "--skip", "cp::privileged::test_cp_reflink_always_override"], ctx.root, environment),
      stages.command("test-linux-priv-linux_priv", ctx.target.triple, "cargo",
        ["cargo", "test", @profile_args, "-p", "xsh", "--test", "linux_priv",
          "--", "--ignored", "--nocapture"], ctx.root, environment),
    ]
  }
  plan
}

## Writes `.work/lexer-corpus.jsonl`, which CI's Lean corpus job checks with
## `formal/scripts/LexerCorpus.lean`. Only a build part of CI writes it, so the
## Lean job does not wait for the tests: with the grammar corpus it holds
## hundreds of megabytes, so it is uploaded rather than committed.
export pure lean_lexer_corpus_writer(
  ctx: context.Context,
  profile: TestProfile,
) -> Result[List[contract.CommandSpec], Error] {
  [stages.command("write-lean-lexer-corpus", ctx.target.triple, "cargo",
    ["cargo", "test", @lean_writer_arguments(ctx, profile), "--lib", "syntax::grammar::lean::tests::write_lean_lexer_corpus",
      "--", "--ignored", "--exact"], ctx.root, cargo_environment(ctx)?)]
}

## Writes `.work/grammar-corpus.jsonl`, which the Lean corpus job checks with
## `formal/scripts/GrammarCorpus.lean`.
export pure lean_grammar_corpus_writer(
  ctx: context.Context,
  profile: TestProfile,
) -> Result[List[contract.CommandSpec], Error] {
  [stages.command("write-lean-grammar-corpus", ctx.target.triple, "cargo",
    ["cargo", "test", @lean_writer_arguments(ctx, profile), "--test", "integration", "grammar::write_lean_grammar_corpus",
      "--", "--ignored", "--exact"], ctx.root, cargo_environment(ctx)?)]
}

pure lean_writer_arguments(ctx: context.Context, profile: TestProfile) -> List[Str] {
  ["--locked", "--profile", profile_name(profile), "--target", ctx.target.triple, "-p", "xsh"]
}

## Runs one unit of the Rust plan. A slice of the split lint test also learns
## which slice it is and where to record the corpus files it covered.
export proc run_unit(ctx: context.Context, spec: contract.CommandSpec) [fs, process, env, error, io] -> Result[Unit, Error] {
  let spec = with_ci_skips(spec)?
  guard let index = ci_shards.lint_slice_index(spec.stage) else {
    return run_commands([spec])
  }
  let record = fp"{test_records(ctx)}/{ci_shards.LINT_SLICE_DIRECTORY}/{index}of{ci_shards.LINT_SLICES}.json"
  env ({XSH_LINT_SLICE: ci_shards.lint_slice_selection(index), XSH_LINT_SLICE_RECORD: record.display()}) {
    run_commands([spec])
  }
}

## Adds a `--skip` to each `cargo test` unit of the `xsh` package for every
## space-separated libtest filter in `XSH_CI_SKIP`. A CI runner whose machine
## lacks something an `xsh` test observes names that test there; GitHub sets none.
export proc with_ci_skips(spec: contract.CommandSpec) [env, error] -> Result[contract.CommandSpec, Error] {
  let filters = [filter for filter in env.get_or("XSH_CI_SKIP", "")?.split(" ") if filter != ""]
  let tests_xsh = spec.executable == "cargo" and spec.argv[1] == "test" and "--no-run" not in spec.argv
    and (range(0, spec.argv.len() - 1) |> any { |index| spec.argv[index] == "-p" and spec.argv[index + 1] == "xsh" })
  return spec when filters.is_empty() or ! tests_xsh
  var argv = if "--" in spec.argv { spec.argv } else { [@spec.argv, "--"] }
  for filter in filters {
    argv += ["--skip", filter]
  }
  {...spec, argv: argv}
}

## Executes compiler steps with the existing allocator policy. Test execution
## never inherits the allocator selected only for its preceding build.
export proc run_commands(plan: List[contract.CommandSpec]) [fs, process, env, error, io] -> Result[Unit, Error] {
  for spec in plan {
    if spec.executable == "cargo" and spec.argv[1] == "test" and "--no-run" in spec.argv {
      cargo_steps.run_build(spec)
    } else if spec.executable == "cargo" and spec.argv[1] == "test" {
      cargo_steps.run_test(spec)
    } else if spec.executable == "cargo" and spec.argv[1] in ["build", "check"] {
      cargo_steps.run_build(spec)
    } else {
      stages.execute(spec)
    }
  }
}

## Builds the verification product and test executable the resource-limited
## split container needs and the test-capable xsh the dist native suite gives to
## children with native-test seams. This container's quota starts only for test
## execution, so its build runs in a separate container on the target root the
## split container mounts.
export pure split_build_plan(ctx: context.Context) -> Result[List[contract.CommandSpec], Error] {
  [stages.command(
    "test-split-build",
    ctx.target.triple,
    "cargo",
    [@test_build_arguments(ctx, Verification), "-p", "xsh", "--test", "core_compat_extra"],
    ctx.root,
    cargo_environment(ctx)?,
  )]
}

## Prepares the split test executable in the target directory its container mounts.
export proc prepare_split_build(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  run_commands(split_build_plan(ctx)?)
}

proc native_environment(
  ctx: context.Context,
  profile: TestProfile,
  home: Path?,
  temp: Path?,
) [fs, env, error] -> Result[Record, Error] {
  let base = codegen.test_environment()
  let test_xsh = if profile == Dist {
    let path = dist_test_xsh(ctx)
    guard path.exists() else {
      return Err(stages.StageError.Failed(
        stage: "test-xsh",
        target: ctx.target.triple,
        detail: f"dist native tests require the verification xsh {path} built by the split build",
      ))
    }
    path.display()
  } else {
    ""
  }
  if let home_dir = home {
    let temp_dir = temp ?? home_dir.parent()
    if profile == Dist {
      return {...base, HOME: home_dir.display(), TMPDIR: temp_dir.display(), XDG_CACHE_HOME: fp"{home_dir}/.cache", XSH_TEST_XSH_BIN: test_xsh}
    }
    return {...base, HOME: home_dir.display(), TMPDIR: temp_dir.display(), XDG_CACHE_HOME: fp"{home_dir}/.cache"}
  }
  return {...base, XSH_TEST_XSH_BIN: test_xsh} when profile == Dist
  base
}

## Runs focused native tests, or the whole corpus when the caller requests it.
export proc native(
  ctx: context.Context,
  profile: TestProfile,
  filters: List[Str],
) [fs, process, env, error, io] -> Result[Unit, Error] {
  let xsht = product_path(ctx, profile, Xsht)
  if ctx.target.os == "linux" and unix.id()?.euid == 0 {
    let host_uid = env.get("HOST_UID")?.trim() as Int
    let host_gid = env.get("HOST_GID")?.trim() as Int
    guard host_uid > 0 and host_gid >= 0 else {
      return Err(stages.StageError.Failed(
        stage: "test-xsh",
        target: ctx.target.triple,
        detail: "Linux native tests require a non-root host UID and GID",
      ))
    }

    let root_scratch = if env.get_or("XSH_ROOT_NATIVE_TESTS", "")? == "1" { fs.tempdir()? } else { null }
    let scratch = if let directory = root_scratch {
      let scratch_path = directory.host_path()?
      stages.execute(stages.command("test-xsh-scratch-owner", ctx.target.triple, "chown",
        ["chown", f"{host_uid}:{host_gid}", scratch_path.display()], ctx.root, {}))
      scratch_path
    } else {
      fp"{ctx.root}/.work/tmp/native-tests-{host_uid}-{host_gid}"
    }
    let home = fp"{scratch}/home"
    let temp = fp"{scratch}/tmp"
    let as_host = ["setpriv", f"--reuid={host_uid}", f"--regid={host_gid}", "--clear-groups"]
    stages.execute(stages.command("test-xsh-scratch", ctx.target.triple, "setpriv",
      [@as_host, "/bin/mkdir", "-p", scratch.display()], ctx.root, {}))
    stages.execute(stages.command("test-xsh-scratch-group", ctx.target.triple, "setpriv",
      [@as_host, "/bin/chgrp", f"{host_gid}", scratch.display()], ctx.root, {}))
    stages.execute(stages.command("test-xsh-scratch-mode", ctx.target.triple, "setpriv",
      [@as_host, "/bin/chmod", "u=rwx,go=,g-s", scratch.display()], ctx.root, {}))
    stages.execute(stages.command("test-xsh-directories", ctx.target.triple, "setpriv",
      [@as_host, "/bin/mkdir", "-p", home.display(), temp.display()], ctx.root, {}))
    stages.execute(stages.command("test-xsh-directory-groups", ctx.target.triple, "setpriv",
      [@as_host, "/bin/chgrp", f"{host_gid}", home.display(), temp.display()], ctx.root, {}))
    stages.execute(stages.command("test-xsh-directory-modes", ctx.target.triple, "setpriv",
      [@as_host, "/bin/chmod", "u=rwx,go=,g-s", home.display(), temp.display()], ctx.root, {}))
    stages.execute(stages.command("test-xsh-config-root", ctx.target.triple, "setpriv",
      [@as_host, "/bin/touch", fp"{scratch}/xsht-config.ini".display()], ctx.root, {}))
    let environment = native_environment(ctx, profile, home, temp)?
    stages.execute(stages.command("test-xsh", ctx.target.triple, "setpriv",
      [@as_host, xsht.display(), "test", @filters], ctx.root, environment))
  } else {
    let environment = native_environment(ctx, profile, null, null)?
    stages.execute(stages.command("test-xsh", ctx.target.triple, xsht.display(),
      [xsht.display(), "test", @filters], ctx.root, environment))
  }
}

## Holds the timing records of the most recent full contract run.
export pure test_records(ctx: context.Context) -> Path {
  fp"{ctx.root}/.work/test-records/latest"
}

## Holds what the build part leaves for the test parts: the Rust units and the
## native test IDs that the jobs divide.
export pure plan_directory(ctx: context.Context) -> Path {
  fp"{ctx.root}/.work/ci-plan"
}

# Every native test ID, from the built `xsht`.
proc list_native(ctx: context.Context, profile: TestProfile) [fs, process, env, error, io] -> Result[List[Str], Error] {
  let xsht = product_path(ctx, profile, Xsht)
  let listing = run.text $xsht test --list-json
  json.decode(listing)?.require()?
}

## The same-run build's identity, native inventory and fixed executable digests.
export type NativeProductReceipt = {commit: Str, tree: Str, target: Str, profile: Str, inventory: Str, products: Map[Str]}

## Describes exactly the native products in the shared target. Xsh also builds
## its test helper, either through `--bins` or a separate dist build step.
export proc native_product_receipt(ctx: context.Context, profile: TestProfile) [fs, process, error] -> Result[NativeProductReceipt, Error] {
  let root = ctx.root.display()
  let commit = run.text git -C $root rev-parse HEAD
  let tree = run.text git -C $root rev-parse "HEAD^{tree}"
  let inventory = hash.sha256(plan_directory(ctx) / "native-ids.json")?.hex()
  let directory = product_path(ctx, profile, Xsh).parent()
  var products: Map[Str] = {}
  for name in [@[product_name(product) for product in all_products()], "xsh-test-helper"] {
    let file = directory / name
    guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.executable() else {
      return Err(stages.StageError.Failed(stage: "test-products", target: ctx.target.triple, detail: f"missing executable {name}"))
    }
    products[name] = hash.sha256(file)?.hex()
  }
  NativeProductReceipt(commit: commit.trim(), tree: tree.trim(), target: ctx.target.triple, profile: profile_name(profile), inventory:, products:)
}

## A CI consumer must not rebuild, or silently accept a partial or stale handoff.
export proc check_native_products(ctx: context.Context, profile: TestProfile) [fs, process, error] {
  let saved = json.read(plan_directory(ctx) / "native-products.json")?.require_exact(NativeProductReceipt)?
  let actual = native_product_receipt(ctx, profile)?
  guard saved == actual else {
    return Err(stages.StageError.Failed(stage: "test-products", target: ctx.target.triple, detail: "shared native products do not match the build plan"))
  }
}

## Writes the native inventory and product receipt that a prebuilt native run
## checks. A dist build calls this so its shipped products are tied to the tree
## that built them.
export proc write_native_plan(
  ctx: context.Context,
  profile: TestProfile,
) [fs, process, env, error, io] {
  let directory = plan_directory(ctx)
  directory.mkdir()
  json.write(directory / "native-ids.json", list_native(ctx, profile)?)
  json.write(directory / "native-products.json", native_product_receipt(ctx, profile)?)
}

# Writes the units that the test parts divide, so that the jobs check their
# slices against the same list.
proc write_plan(
  ctx: context.Context,
  profile: TestProfile,
  privileged: Bool,
) [fs, process, env, error, io] {
  let directory = plan_directory(ctx)
  directory.mkdir()
  let units = [spec.stage for spec in rust_plan(ctx, profile, privileged)? if spec.stage != products_stage]
  json.write(directory / "rust-units.json", units)
  write_native_plan(ctx, profile)
}

# Runs this job's Rust units, each with its own libtest records, and records
# how long each took.
proc run_rust_shard(
  ctx: context.Context,
  profile: TestProfile,
  privileged: Bool,
  shard: ci_shards.Shard,
  records: Path,
) [fs, process, env, time, error, io] {
  let plan = rust_plan(ctx, profile, privileged)?
  let units = [spec for spec in plan if spec.stage != products_stage]
  let timings = ci_shards.read_timings(ctx.root)?
  let chosen = ci_shards.select([spec.stage for spec in units], timings.rust, shard).to_set()
  run_commands([spec for spec in plan if spec.stage == products_stage])
  let times: List[ci_shards.UnitTime] = collect {
    for spec in units {
      continue unless spec.stage in chosen
      let directory = fp"{records}/cargo/{spec.stage}"
      directory.mkdir()
      let started = time.monotonic()?
      env ({XSH_CARGO_TIMINGS_DIR: directory.display()}) {
        run_unit(ctx, spec)
      }
      yield ci_shards.UnitTime(unit: spec.stage, ms: (time.monotonic()? - started) / 1000000)
    }
  }
  json.write(fp"{records}/rust-units.json", times)
}

# The `xsht test` filters that select this job's slice of the native tests;
# none when the job is the only one, so that it runs the whole suite.
proc native_selection(
  ctx: context.Context,
  profile: TestProfile,
  shard: ci_shards.Shard,
) [fs, process, env, error, io] -> Result[List[Str], Error] {
  return [] when shard.count == 1
  let planned = plan_directory(ctx) / "native-ids.json"
  let ids: List[Str] = if planned.exists() { json.read(planned)?.require()? } else { list_native(ctx, profile)? }
  ci_shards.native_filters(ids, ci_shards.read_timings(ctx.root)?.native, shard)
}

## Runs process and library unit tests, followed by one full native suite, and
## records Cargo per-test times and native schedule events for ranking. A CI
## job runs one part of the contract and, for the Rust and native parts, one
## shard of it.
export proc full(
  ctx: context.Context,
  profile: TestProfile,
  privileged = false,
  part = All,
  shard = ci_shards.Shard(index: 1, count: 1),
) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  if profile == Dist and part != NativePrebuilt {
    return Err(error.failure("the dist profile runs only the prebuilt native suite; use native-prebuilt"))
  }
  let records = test_records(ctx)
  records.remove()
  let cargo_records = fp"{records}/cargo"
  cargo_records.mkdir()
  if ctx.target.os == "linux" and unix.id()?.euid == 0 {
    let owner = f"{env.get("HOST_UID")?.trim()}:{env.get("HOST_GID")?.trim()}"
    stages.execute(stages.command("test-records-owner", ctx.target.triple, "chown",
      ["chown", "-R", owner, records.display()], ctx.root, {}))
  }
  let root = ctx.root.display()
  let commit = run.capture --text git -C $root rev-parse HEAD
  fp"{records}/commit".write(commit.stdout)
  env ({XSH_CARGO_TIMINGS_DIR: cargo_records.display()}) {
    match part {
      BuildLib => {
        run_commands(xsh_lib_prebuilds(ctx, profile)?)
        run_commands(lean_lexer_corpus_writer(ctx, profile)?)
      }
      BuildXsh => {
        run_commands(test_executable_prebuilds(ctx, profile, privileged)?)
        run_commands(product_builds(ctx, profile, all_products())?)
        run_commands(lean_grammar_corpus_writer(ctx, profile)?)
        write_plan(ctx, profile, privileged)
      }
      Rust => {
        json.write(fp"{records}/shard.json", {suite: "rust", index: shard.index, count: shard.count})
        run_rust_shard(ctx, profile, privileged, shard, records)
      }
      Native => run_commands(product_builds(ctx, profile, all_products())?)
      NativePrebuilt => check_native_products(ctx, profile)
      All => {
        run_commands(rust_prebuilds(ctx, profile, privileged)?)
        for spec in rust_plan(ctx, profile, privileged)? {
          run_unit(ctx, spec)
        }
      }
    }
  }
  return when part != All and part != Native and part != NativePrebuilt
  let selection = native_selection(ctx, profile, shard)?
  if part == Native or part == NativePrebuilt {
    json.write(fp"{records}/shard.json", {suite: "native", index: shard.index, count: shard.count})
  }
  native(ctx, profile, [@selection, "--events-jsonl", fp"{records}/native-events.jsonl".display()])
}

## Runs the complete ordinary test contract in the verification profile by
## default; release remains available for final verification.
export proc rust(ctx: context.Context) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  full(ctx, execution_profile()?)
}

## Builds optimized products, then runs the native corpus once. On the dist
## profile it runs the corpus on the products already built by `cargo dev dist`,
## after checking their receipt.
export proc xsh(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  let profile = execution_profile()?
  if profile == Dist {
    check_native_products(ctx, profile)
    return native(ctx, profile, [])
  }
  run_commands(product_builds(ctx, profile, all_products())?)
  native(ctx, profile, [])
}

pure linux_test_target(ctx: context.Context) -> Result[targets.Target, Error] {
  match ctx.target.arch {
    "x86_64" => targets.resolve("x86_64-unknown-linux-musl")
    "aarch64" => targets.resolve("aarch64-unknown-linux-musl")
    else => Err(targets.TargetError.Unsupported(target: ctx.target.triple))
  }
}

## Carries the selected profile and Linux target into an isolated Docker product root.
export proc linux_test(ctx: context.Context, ci: Bool) [fs, process, env, error, io] -> Result[Unit, Error] {
  let profile = execution_profile()?
  let selected = {
    ...ctx,
    target: linux_test_target(ctx)?,
    profile: profile_name(profile),
  }
  let split = if profile == Dist {
    let verification = {...selected, profile: profile_name(Verification)}
    docker.run_internal(
      verification,
      if ci { "test-linux-ci-split-build" } else { "test-linux-split-build" },
      false,
      [],
    )
    verification
  } else {
    selected
  }
  docker.run_internal(selected, if ci { "test-linux-ci" } else { "test-linux" }, true, [])
  docker.run_internal(split, if ci { "test-linux-ci-split" } else { "test-linux-split" }, true, [])
}

## Runs the same filtered process and native gates on the selected Darwin target when a buildable profile was requested; the dist profile runs the prebuilt native suite.
export proc macos_ci(ctx: context.Context) [fs, process, env, time, error, io] -> Result[Unit, Error] {
  let profile = execution_profile()?
  return full(ctx, profile, part: NativePrebuilt) when profile == .Dist
  full(ctx, profile)
}
