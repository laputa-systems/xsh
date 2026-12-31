#!/usr/bin/env -S xsh --
# XSH owns the repository's development lifecycle. Cargo only bootstraps this
# script; each lifecycle operation below uses typed policy and direct argv.
use bench as benchmarks
use build as builds
use cargo_steps
use context as lifecycle
use coverage as coverage_workflow
use dist as distributions
use docs as documentation
use gates
use images
use install as installations
use internal as container_internal
use lean
use native
use portable
use prose
use release as releases
use stage as stages
use targets as target_policy
use test_workflows as tests

type GlobalOptions = {target: Str, rest: List[Str]}

enum TestKind {
    Rust,
    Xsh,
    Linux,
    Macos,
}

type TestOptions = {kind: TestKind, ci: Bool}

type CoverageOptions = {backend: Str}


type DistOptions = {docker: Str, ci: Bool}

enum ReleaseOperation {
    Smoke,
    Package,
    Core,
    Validate,
    Archive,
    Receipts,
    AddDarwin,
    TestRunner,
    Portable,
    PublishPortable,
}

enum RunnerPlatform {
    LinuxRunner,
    DarwinRunner,
}

type ReleaseOptions = {action: Str, platform: Str, tag: Str, targets: Str}

pure test_kind(value: Str) -> Result[TestKind] {
  match value {
    "rust" => Rust
    "xsh" => Xsh
    "linux" => Linux
    "macos" => Macos
    else => Err(usage(f"unsupported test target {value}"))
  }
}

pure release_operation(value: Str) -> Result[ReleaseOperation] {
  match value {
    "smoke" => Smoke
    "package" => Package
    "core" => Core
    "validate" => Validate
    "archive" => Archive
    "receipts" => Receipts
    "add-darwin" => AddDarwin
    "test-runner" => TestRunner
    "portable" => Portable
    "publish-portable" => PublishPortable
    else => Err(usage(f"unsupported release action {value}"))
  }
}

## The release targets a comma-separated `--targets` value names; empty means
## every release target.
pure release_targets(value: Str) -> Result[List[Str]] {
  return Ok(target_policy.release_triples) when value == ""
  let triples = value.split(",")
  for triple in triples {
    guard triple in target_policy.release_triples else {
      return Err(usage(f"unsupported release target {triple}"))
    }
  }
  triples
}

pure runner_platform(value: Str) -> Result[RunnerPlatform] {
  match value {
    "linux" => LinuxRunner
    "darwin" => DarwinRunner
    else => Err(usage("release test-runner requires linux or darwin"))
  }
}

enum InternalOperation {
    Dist,
    TestLinux,
    TestLinuxCi,
    TestLinuxSplit,
    TestLinuxCiSplit,
    TestLinuxSplitBuild,
    GateLane,
    GateFull,
    Coverage,
}

pure internal_operation(value: Str) -> Result[InternalOperation] {
  match value {
    "dist" => Dist
    "test-linux" => TestLinux
    "test-linux-ci" => TestLinuxCi
    "test-linux-split" => TestLinuxSplit
    "test-linux-ci-split" => TestLinuxCiSplit
    "test-linux-split-build" | "test-linux-ci-split-build" => TestLinuxSplitBuild
    "gate-lane" => GateLane
    "gate-full" => GateFull
    "coverage" => Coverage
    else => Err(usage(f"unsupported internal operation {value}"))
  }
}

pure help_text() -> Str {
  """XSH development lifecycle

usage: cargo dev COMMAND [OPTIONS]

commands:
  build
  pr-batch [PR...] [--base REF] [--exclude N...] [--skip-label LABEL] [--push]
  native PROGRAM.xsh [--out FILE] [--kit-dir DIR --kit-manifest SHA --kit-envelope SHA --kit-revision REV --kit-translator SHA]\n    build one static executable (default .work/native/bin/PROGRAM); an explicit kit never falls back to Cargo
  image build  build the Linux OCI layout under .work/ (cargo dev image build)
  profile  build xsh and xsht with line tables and frame pointers
  test-health [--record]  rank the timings of the latest full test run
  check [lint]
  gate [PATH...] [--tier edit|change] [--case ID] [--plan [--json]]
  gate [PATH...] [--case ID] --status
  gate --full
  grammar [--check]  build Productions.lean and write (or check) the Rust grammar files
  docs [check|prose]  prose: only the prose guard, without building the release tools
  lint --fix
  test [xsh|linux|macos] [--ci]
  coverage [--backend native|docker]
  bench --list | --check|--dry-run [--tier TIER] [--workload NAME] [--area AREA] [--skip NAME]
  bench --tier TIER | --workload NAME [--full] | --fast | --syscalls
  dist [--target TRIPLE] [--docker auto|always|never] [--ci]
  install
  release smoke|package|core|validate|archive|receipts|add-darwin|test-runner [linux|darwin] [--tag RELEASE-TAG] [--targets TRIPLE,...]
  release portable|publish-portable --tag release-SHA  xsh and xsht of a release for x86-64 processors older than v3

internal container commands are intentionally omitted from public help.
"""
}

pure usage(message: Str) -> Error {
  error.failure(f"""{message}

{help_text()}""")
}

pure parse_global(args: List[Str]) -> Result[GlobalOptions] {
  var target = ""
  var index = 0

  let rest: List[Str] = collect {
    while index < args.len() {
      let arg = args[index]

      if arg == "--target" {
        return Err(usage("--target requires a target triple")) when index + 1 >= args.len()

        target = args[index + 1]
        index += 2
        continue
      }

      if arg.starts_with("--target=") {
        target = arg.split("=", maxsplit: 1).get(1) ?? ""
        index += 1
        continue
      }

      yield arg
      index += 1
    }
  }

  {target: target, rest: rest}
}

proc dispatch(command: Str, args: List[Str]) [fs, process, env, time, error, io] {
  let ctx = lifecycle.create()?

  match command {
    "pr-batch" => {
      let executable = applet.current_exe()?
      let script = fp"{ctx.root}/dev/pr_batch.xsh"
      run $executable $script -- @args
      return
    }
    "image" => {
      guard args == ["build"] else { return Err(usage("image requires build")) }
      return images.build(ctx.root)
    }
    "native" => {
      let options = cli.parse(args, {program: {form: "PROGRAM", default: ""}, out: {form: "--out FILE", default: ""},
        kit_dir: {form: "--kit-dir DIR", default: ""}, kit_manifest: {form: "--kit-manifest SHA", default: ""},
        kit_envelope: {form: "--kit-envelope SHA", default: ""}, kit_revision: {form: "--kit-revision REV", default: ""},
        kit_translator: {form: "--kit-translator SHA", default: ""}})?
      return Err(usage("native requires a program")) when options.program == ""
      let program = fp"{options.program}"
      let out = if options.out == "" { fp"{ctx.root}/.work/native/bin/{program.with_ext("").name()}" } else { fp"{options.out}" }
      let kit_fields = [options.kit_dir, options.kit_manifest, options.kit_envelope, options.kit_revision, options.kit_translator]
      let selected = [field for field in kit_fields if field != ""].len()
      let kit_flags = ["--kit-dir", "--kit-manifest", "--kit-envelope", "--kit-revision", "--kit-translator"]
      let requested = args |> any { |word| word in kit_flags or (kit_flags |> any { |flag| word.starts_with(f"{flag}=") }) }
      if requested or selected != 0 {
        guard selected == kit_fields.len() else { return Err(usage("native kit requires all five kit options")) }
        return native.build_prebuilt(ctx, program, out, fp"{options.kit_dir}", {runtime_revision: options.kit_revision,
          target: ctx.target.triple, profile: "verification", manifest_sha256: options.kit_manifest,
          toolchain_envelope: options.kit_envelope, translator_sha256: options.kit_translator})
      }
      return native.build(ctx, program, out)
    }
    "build" => {
      guard args.is_empty() else {
        return Err(usage("build accepts no arguments"))
      }

      return builds.build(ctx)
    }
    "profile" => {
      guard args.is_empty() else {
        return Err(usage("profile accepts no arguments"))
      }

      let target_dir = fp"{ctx.root}/.work/tmp/profiling-target"
      let environment = target_policy.profiling_environment(ctx.target.triple, target_dir.display())?
      return cargo_steps.run_build(
        stages.command(
          "profile-build",
          ctx.target.triple,
          "cargo",
          target_policy.profiling_argv(ctx.target.triple)?,
          ctx.root,
          environment,
        ),
      )
    }
    "test-health" => {
      guard args.is_empty() or args == ["--record"] else {
        return Err(usage("test-health accepts only --record"))
      }

      let records = tests.test_records(ctx)
      let native_events = fp"{records}/native-events.jsonl"
      guard native_events.exists() else {
        return Err(usage(f"no recorded full run at {records}; run cargo dev test linux first"))
      }
      let cargo_records = [entry.path.display() for entry in fs.children(fp"{records}/cargo")? if entry.name.starts_with("cargo-")]
      let xsh = applet.current_exe()?.display()
      var argv = [xsh, "dev/performance/cli/rank.xsh", "--", "--limit", "15"]
      if args == ["--record"] {
        let recorded = fp"{records}/commit"
        guard recorded.exists() else {
          return Err(usage(f"the run at {records} did not record its commit"))
        }
        let day = time.format(time.now() * 1000000, "%Y-%m-%d", utc: true)?
        argv += ["--json", fp"{ctx.root}/bench/test-suite-health-{day}.json".display(), "--label", recorded.read_text()?.trim()]
      }
      return stages.execute(stages.command("test-health", ctx.target.triple, xsh,
        [@argv, native_events.display(), @cargo_records], ctx.root, {}))
    }
    "check" => {
      return builds.check_lint(ctx) when args == ["lint"]

      guard args.is_empty() else {
        return Err(usage("check accepts only the optional lint gate"))
      }

      return builds.check(ctx)
    }
    "gate" => {
      return gates.execute(ctx, args)
    }
    "grammar" => {
      return Err(usage("grammar accepts only --check")) unless args == [] or args == ["--check"]
      return lean.grammar(ctx.root, check: args == ["--check"])
    }
    "docs" => {
      return prose.check(ctx.root) when args == ["prose"]
      let tools = documentation.release_tools(ctx)
      return Err(usage("docs accepts only the optional check or prose action")) unless args == [] or args == ["check"]

      documentation.build_release(ctx)
      return documentation.check_repository(ctx.root, tools) when args == ["check"]

      return documentation.generate(ctx.root, tools)
    }
    "lint" => {
      let options = cli.parse(args, {fix: {form: "--fix", default: false}})?

      return Err(usage("lint is mutating and requires --fix")) unless options.fix

      return builds.lint_fix(ctx)
    }
    "test" => {
      let parsed = cli.parse(
        args,
        {
          kind: {
            form: "KIND",
            default: "rust",
          },
          ci: {
            form: "--ci",
            default: false,
          },
        },
      )?

      let options = TestOptions(test_kind(parsed.kind)?, parsed.ci)
      match options.kind {
        Rust => return tests.rust(ctx)
        Xsh => return tests.xsh(ctx)
        Linux => return tests.linux_test(ctx, options.ci)
        Macos => {
          guard options.ci else {
            return Err(usage("test macos is a CI-only target; pass --ci"))
          }

          return tests.macos_ci(ctx)
        }
      }
    }
    "coverage" => {
      let parsed = cli.parse(args, {backend: {form: "--backend BACKEND", default: ""}})?
      let options = CoverageOptions(parsed.backend)
      return coverage_workflow.coverage(ctx, coverage_workflow.parse_request(options.backend)?)
    }
    "bench" => {
      return benchmarks.benchmark(ctx, true) when args == ["--fast"]
      return benchmarks.syscalls(ctx) when args == ["--syscalls"]
      return benchmarks.pyramid(ctx, args)

    }
    "dist" => {
      let parsed = cli.parse(
        args,
        {
          docker: {
            form: "--docker POLICY",
            default: "auto",
          },
          ci: {
            form: "--ci",
            default: false,
          },
        },
      )?
      let options = DistOptions(...parsed)
      let docker_policy = distributions.parse_docker_policy(options.docker)?
      return distributions.build_distribution(ctx, docker_policy, options.ci)
    }
    "install" => {
      guard args.is_empty() else {
        return Err(usage("install accepts no arguments"))
      }

      return installations.install(ctx)
    }
    "release" => {
      let default_tag = env.get_or("RELEASE_TAG", "")?
      let parsed = cli.parse(
        args,
        {
          action: {
            form: "ACTION",
            required: true,
          },
          platform: {
            form: "PLATFORM",
            default: "",
          },
          tag: {
            form: "--tag RELEASE-TAG",
            default: default_tag,
          },
          targets: {
            form: "--targets TRIPLE,...",
            default: "",
          },
        },
      )?

      let options: ReleaseOptions = parsed.require()?
      guard options.platform == "" or options.action == "test-runner" else {
        return Err(usage(f"release {options.action} accepts no platform"))
      }
      guard options.targets == "" or options.action in ["validate", "archive", "receipts"] else {
        return Err(usage(f"release {options.action} accepts no --targets"))
      }
      let triples = if options.targets == "" and options.action == "receipts" {
        target_policy.crabc_release_triples
      } else {
        release_targets(options.targets)?
      }

      match release_operation(options.action)? {
        Smoke => return releases.smoke(ctx)
        Package => return releases.package_binaries(ctx, options.tag)
        Core => return releases.package_core(ctx, options.tag)
        Validate => return releases.validate_artifacts(ctx, options.tag, triples)
        Archive => return releases.package_archives(ctx.artifact_dir, options.tag, triples)
        Receipts => return releases.write_crabc_receipts(ctx, options.tag, triples)
        AddDarwin => return releases.add_darwin(ctx, options.tag, env.get("GITHUB_REPOSITORY")?)
        Portable => return portable.build(ctx.root, options.tag)
        PublishPortable => return portable.publish(ctx.root, options.tag)
        TestRunner => {
          match runner_platform(options.platform)? {
            LinuxRunner => return releases.test_runner_linux(ctx)
            DarwinRunner => return releases.test_runner_darwin(ctx)
          }
        }
      }
    }
    "internal" => {
      return Err(usage("internal requires an operation")) when args.is_empty()
      let operation = internal_operation(args[0])?
      let rest = args |> drop(1)
      guard rest.is_empty() or operation == GateLane else {
        return Err(usage("this internal operation accepts no extra arguments"))
      }

      match operation {
        Dist => return container_internal.container_dist(ctx)
        TestLinux => return container_internal.linux_developer_test(ctx)
        TestLinuxCi => return container_internal.linux_ci_test(ctx)
        TestLinuxSplit | TestLinuxCiSplit => return container_internal.linux_split_resource_test(ctx)
        TestLinuxSplitBuild => return container_internal.linux_split_build(ctx)
        GateLane => {
          return container_internal.gate_lane(ctx, rest)
        }
        GateFull => return container_internal.gate_full(ctx, args[0])
        Coverage => return container_internal.container_coverage(ctx)
      }
    }
    else => return Err(usage(f"unknown command {command}"))
  }
}

proc main(...raw: List[Str]) [fs, process, env, time, error, io] {
  if raw.is_empty() or raw[0] == "help" or raw[0] == "--help" or raw[0] == "-h" {
    print help_text()
    return
  }

  let command = raw[0]
  let global = parse_global(raw |> drop(1))?

  return dispatch(command, global.rest) when global.target == ""

  env ({TARGET: global.target}) {
    dispatch(command, global.rest)
  }
}

pure gate_request(arguments: List[Str]) -> Bool {
  ! arguments.is_empty() and (arguments[0] == "gate" or
    (arguments.len() > 1 and arguments[0] == "internal" and arguments[1] in ["gate-lane", "gate-full"]))
}

pure cancel_grace_ms(arguments: List[Str]) -> Int {
  if ! arguments.is_empty() and arguments[0] == "internal" { 20000 } else { 30000 }
}

on INT --pre-cancel=45s [fs, process, env, time, error, io] {
  if gate_request(args) {
    gates.cancel_owned_work(lifecycle.create()?, "INT", cancel_grace_ms(args))
    exit 130
  }
}
on TERM --pre-cancel=45s [fs, process, env, time, error, io] {
  if gate_request(args) {
    gates.cancel_owned_work(lifecycle.create()?, "TERM", cancel_grace_ms(args))
    exit 130
  }
}
