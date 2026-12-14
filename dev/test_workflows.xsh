##! Optimized process tests, debug assertions, and native corpus execution.
use cargo_steps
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
  "--skip", "examples::example_corpus_is_formatted",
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

## The only profiles accepted by process and native tests.
export enum TestProfile { Verification, Release }

## The executable products available to test plans.
export enum Product { Xsh, Xsht, Xshi }

## The share of the full contract one runner executes, so CI can run the Rust
## and native halves on separate machines.
export enum TestPart { All, Rust, Native }

## An unknown `XSH_CI_TEST_PART` value.
export error TestPartError = Unsupported(part: Str)

## Parses a test part name: `all`, `rust` or `native`.
export pure test_part(name: Str) -> Result[TestPart, Error] {
  match name {
    "all" => Ok(All)
    "rust" => Ok(Rust)
    "native" => Ok(Native)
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
  }
}

pure product_name(product: Product) -> Str {
  match product {
    Xsh => "xsh"
    Xsht => "xsht"
    Xshi => "xshi"
  }
}

## Returns every executable that a full process-test plan may run.
export pure all_products() -> List[Product] {
  [Xsh, Xsht, Xshi]
}

## Packaging and tests have independent defaults; an explicit override must
## name a profile whose binaries process tests accept.
export proc execution_profile() [env, error] -> Result[TestProfile, Error] {
  let requested = env.get_or("DIST_PROFILE", "verification")?
  match requested {
    "verification" => Verification
    "release" => Release
    else => Err(TestProfileError.Unsupported(profile: requested))
  }
}

## Resolves a product built with an explicit target and accepted test profile.
export pure product_path(ctx: context.Context, profile: TestProfile, product: Product) -> Path {
  fp"{ctx.target_dir}/{ctx.target.triple}/{profile_name(profile)}/{product_name(product)}"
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
    Xshi => ["-p", name, "--bin", name]
  }
}

## Builds the selected products; an empty selection schedules no Cargo command.
export pure product_builds(
  ctx: context.Context,
  profile: TestProfile,
  products: List[Product],
) -> Result[List[contract.CommandSpec], Error] {
  return [] when products.is_empty()

  let product_arguments = collect {
    for product in products {
      yield @product_build_arguments(product)
    }
  }
  [stages.command(
    "test-products", ctx.target.triple, "cargo",
    ["cargo", "build", "--locked", "--profile", profile_name(profile), "--target", ctx.target.triple, @product_arguments],
    ctx.root, cargo_environment(ctx)?,
  )]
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

## Compiles every test executable of `rust_plan` without running it, so the
## `xsh` library's test build overlaps the integration test builds instead of
## following them. Cargo applies `--lib` to every selected package, so the
## `xsh` and `oxish-client` library tests build apart from the other packages'
## test targets.
export pure rust_prebuilds(
  ctx: context.Context,
  profile: TestProfile,
  privileged = false,
) -> Result[List[contract.CommandSpec], Error] {
  let environment = cargo_environment(ctx)?
  let build = ["cargo", "test", "--no-run", "--locked", "--profile", profile_name(profile), "--target", ctx.target.triple]
  var xsh_targets = xsh_test_targets(ctx)
  xsh_targets += ["linux_priv"] when privileged
  let xsh_selection = collect {
    for target in xsh_targets {
      yield @["--test", target]
    }
  }
  let package_selection = collect {
    for target in ["soundness", "allocator", "fork", "global", "integration"] {
      yield @["--test", target]
    }
  }
  [
    stages.command("test-build-xsh", ctx.target.triple, "cargo",
      [@build, "-p", "xsh", "--lib", @xsh_selection], ctx.root, environment),
    stages.command("test-build-packages", ctx.target.triple, "cargo",
      [@build, "-p", "xsh-allocator", "-p", "xsh-fuzz", "-p", "xsht", @package_selection], ctx.root, environment),
    stages.command("test-build-ssh", ctx.target.triple, "cargo",
      [@build, "-p", "oxish-client", "--lib", @ssh_harness_selection()], ctx.root, environment),
  ]
}

# `--test NAME` for each offline `oxish-client` harness.
pure ssh_harness_selection() -> List[Str] {
  collect {
    for harness in ssh_offline_harnesses {
      yield @["--test", harness]
    }
  }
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
    plan += [stages.command("test-rust", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--test", target, "--",
        "--skip", "split::", "--skip", "runtime::coverage::"],
      ctx.root, environment)]
  }
  plan += [
    stages.command("test-soundness", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-fuzz", "--test", "soundness"], ctx.root, environment),
    stages.command("test-lib", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--lib"], ctx.root, environment),
    stages.command("test-allocator-unit", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--lib"], ctx.root, environment),
    stages.command("test-allocator-raw", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--test", "allocator"], ctx.root, environment),
    stages.command("test-allocator-fork", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--test", "fork"], ctx.root, environment),
    stages.command("test-allocator-global", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh-allocator", "--test", "global"], ctx.root, environment),
    stages.command("test-xsht", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsht", "--test", "integration", "--", @sibling_syntax_exclusions, @xsht_integration_exclusions], ctx.root, environment),
  ]
  plan += [stages.command("test-ssh-unit", ctx.target.triple, "cargo",
    ["cargo", "test", @profile_args, "-p", "oxish-client", "--lib"], ctx.root, environment)]
  for harness in ssh_offline_harnesses {
    plan += [stages.command("test-ssh", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "oxish-client", "--test", harness], ctx.root, environment)]
  }
  if privileged {
    plan += [
      stages.command("test-linux-priv", ctx.target.triple, "cargo",
        ["cargo", "test", @profile_args, "-p", "xsh", "--test", "core_compat_extra",
          "--", "--ignored", "--nocapture", @privileged_core_compat_filters,
          "--skip", "cp::privileged::test_cp_recursive_block_device_",
          "--skip", "cp::privileged::test_cp_reflink_always_override"], ctx.root, environment),
      stages.command("test-linux-priv", ctx.target.triple, "cargo",
        ["cargo", "test", @profile_args, "-p", "xsh", "--test", "linux_priv",
          "--", "--ignored", "--nocapture"], ctx.root, environment),
    ]
  }
  plan
}

## Writes `.work/lexer-corpus.jsonl` and `.work/grammar-corpus.jsonl`, which
## CI's Lean corpus job checks with `formal/scripts/LexerCorpus.lean` and
## `GrammarCorpus.lean`. Only the Rust half of CI writes them: together they
## hold hundreds of megabytes, so they are uploaded rather than committed.
export pure lean_corpus_writers(
  ctx: context.Context,
  profile: TestProfile,
) -> Result[List[contract.CommandSpec], Error] {
  let environment = cargo_environment(ctx)?
  let profile_args = ["--locked", "--profile", profile_name(profile), "--target", ctx.target.triple]
  [
    stages.command("write-lean-lexer-corpus", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--lib", "syntax::grammar::lean::tests::write_lean_lexer_corpus",
        "--", "--ignored", "--exact"], ctx.root, environment),
    stages.command("write-lean-grammar-corpus", ctx.target.triple, "cargo",
      ["cargo", "test", @profile_args, "-p", "xsh", "--test", "integration", "grammar::write_lean_grammar_corpus",
        "--", "--ignored", "--exact"], ctx.root, environment),
  ]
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
    stages.execute(stages.command("test-xsh", ctx.target.triple, "setpriv",
      [@as_host, xsht.display(), "test", @filters], ctx.root,
      {...codegen.test_environment(), HOME: home.display(), TMPDIR: temp.display(), XDG_CACHE_HOME: fp"{home}/.cache".display()}))
  } else {
    stages.execute(stages.command("test-xsh", ctx.target.triple, xsht.display(),
      [xsht.display(), "test", @filters], ctx.root, codegen.test_environment()))
  }
}

# Disposable diagnostic: do not merge this branch.
proc allocator_pair_smoke(ctx: context.Context, profile: TestProfile) [fs, process, env, error, io] {
  let target = ctx.target.triple
  let roots = fp"{ctx.target_dir}/allocator-pair"
  let allocators = ["allocator-mimalloc", "allocator-bun"]
  let commit = run.capture --text git rev-parse HEAD
  print f"allocator-pair source={commit.stdout.trim()} target={target} profile={profile_name(profile)}"
  for allocator in allocators {
    let saved = fp"{roots}/{allocator}"
    saved.mkdir()
    for product in [Xsh, Xsht] {
      let name = product_name(product)
      let features = if product == Xsh { f"{allocator},native-tests,net,ssh,tools" } else { f"{allocator},native-tests" }
      stages.execute(stages.command(
        f"allocator-pair-build-{allocator}-{name}", target, "cargo",
        ["cargo", "build", "--locked", "--profile", profile_name(profile), "--target", target,
          "-p", name, "--bin", name, "--no-default-features", "--features", features],
        ctx.root, cargo_environment(ctx)?,
      ))
      let binary = fp"{saved}/{name}"
      let built = product_path(ctx, profile, product)
      stages.execute(stages.command("allocator-pair-copy", target, "cp",
        ["cp", built.display(), binary.display()], ctx.root, {}))
      let symbol_pattern = r" (mi_malloc|mi_malloc_aligned)$|xsh_allocator::"
      let symbols = run.capture --text --timeout=30s nm -C --defined-only $binary | run grep -E $symbol_pattern
      assert symbols.status.ok, symbols.stderr
      let have_mimalloc = " mi_malloc_aligned\n" in symbols.stdout or " mi_malloc\n" in symbols.stdout
      let have_xsh_allocator = "xsh_allocator::" in symbols.stdout
      assert have_mimalloc == (allocator == "allocator-mimalloc"), f"unexpected mimalloc symbols: {name} {allocator}"
      assert have_xsh_allocator == (allocator == "allocator-bun"), f"unexpected xsh allocator symbols: {name} {allocator}"
      stages.execute(stages.command("allocator-pair-binary-hash", target, "sha256sum",
        ["sha256sum", binary.display()], ctx.root, {}))
    }
  }

  # The independently selected runner and child are the only variables.
  var failed = false
  for runner in allocators {
    for child in allocators {
      let xsht = fp"{roots}/{runner}/xsht"
      let child_binary = fp"{roots}/{child}/xsh"
      let fixtures = [
        "tests/xsh/allocator-pair-smoke.xsh::ordinary_child_stdout_agrees",
        "tests/xsh/project-module-path.xsh::xsh_resolves_use_through_the_project_module_path",
        "tests/xsh/stdlib/json.xsh::test_json_require_preserves_extra_and_nested_fields_roundtrip",
        "tests/xsh/stdlib/json.xsh::test_json_read_write_lines_and_paths",
        "tests/xsh/stdlib/fs.xsh::test_fs_walk_stat_true_matches_direct_record_and_snapshots_metadata",
        "tests/xsh/stdlib/streams.xsh::test_parallel_stream_preserves_filtered_order",
        "tests/xsh/module-load-prepared-cache.xsh::test_module_load_reuses_a_cached_module_program",
        "dev/tests/test-core-cases.xsh::test_the_command_line_prepares_one_case_and_refuses_bad_arguments",
      ]
      let exact = collect {
        for fixture in fixtures {
          yield @["--exact-id", fixture]
        }
      }
      let environment = {
        ...codegen.test_environment(),
        CARGO_BIN_EXE_xsh: child_binary.display(),
        XSH_ALLOCATOR_PAIR_CHILD: child_binary.display(),
        XSH_PREPARED_CACHE: "off",
        HOME: fp"{ctx.root}/.work/tmp".display(),
        TMPDIR: fp"{ctx.root}/.work/tmp".display(),
      }
      let shell = "setpriv"
      let uid = env.get("HOST_UID")?
      let gid = env.get("HOST_GID")?
      guard uid as Int > 0 and gid as Int >= 0 else {
        return Err(stages.StageError.Failed(stage: "allocator-pair", target:, detail: "non-root test identity required"))
      }
      let status = stages.execute(stages.command(
        f"allocator-pair-runner={runner}-child={child}", target, shell,
        [shell, f"--reuid={uid}", f"--regid={gid}", "--clear-groups",
          xsht.display(), "test", "--jobs", "1", "--timeout", "30s", @exact],
        ctx.root, environment,
      ))
      if let Err(error) = status {
        failed = true
        print f"allocator-pair runner={runner} child={child} FAIL: {error.message}"
      } else {
        print f"allocator-pair runner={runner} child={child} PASS"
      }
    }
  }
  if failed {
    return Err(stages.StageError.Failed(stage: "allocator-pair", target:, detail: "one or more bounded fixture cells failed"))
  }
}

## Holds the timing records of the most recent full contract run.
export pure test_records(ctx: context.Context) -> Path {
  fp"{ctx.root}/.work/test-records/latest"
}

## Runs process and library unit tests, followed by one full native suite, and
## records Cargo per-test times and native schedule events for ranking.
export proc full(
  ctx: context.Context,
  profile: TestProfile,
  privileged = false,
  part = All,
) [fs, process, env, error, io] -> Result[Unit, Error] {
  if part == Native and ctx.target.triple == "aarch64-unknown-linux-musl" {
    return allocator_pair_smoke(ctx, profile)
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
      Native => run_commands(product_builds(ctx, profile, all_products())?)
      else => {
        run_commands(rust_prebuilds(ctx, profile, privileged)?)
        run_commands(rust_plan(ctx, profile, privileged)?)
        if part == Rust {
          run_commands(lean_corpus_writers(ctx, profile)?)
        }
      }
    }
  }
  return when part == Rust
  native(ctx, profile, ["--events-jsonl", fp"{records}/native-events.jsonl".display()])
}

## Runs the complete ordinary test contract in the verification profile by
## default; release remains available for final verification.
export proc rust(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  full(ctx, execution_profile()?)
}

## Builds optimized products, then runs the native corpus once.
export proc xsh(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  let profile = execution_profile()?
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
  docker.run_internal(selected, if ci { "test-linux-ci" } else { "test-linux" }, true, [])
  docker.run_internal(selected, if ci { "test-linux-ci-split" } else { "test-linux-split" }, true, [])
}

## Runs the same filtered process and native gates on the selected Darwin target.
export proc macos_ci(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  full(ctx, execution_profile()?)
}
