##! Rustybench invocation policy for XSH's interactive benchmark workflows.
use context
use performance.bench as registry
use stage as stages

## Resolves a shell-free rustybench command prefix, preserving the legacy override.
export proc command_prefix(ctx: context.Context) [process, env, error] -> Result[List[Str], Error] {
  registry.rustybench_prefix(ctx.root)
}

## Runs the latency and allocation baseline workflow, optionally in fast mode.
export proc benchmark(ctx: context.Context, fast: Bool) [process, env, error, io] -> Result[Unit, Error] {
  let prefix = command_prefix(ctx)?
  let baseline = if fast {
    fp"{ctx.root}/crates/xshi/benches/fast-baseline.json"
  } else {
    fp"{ctx.root}/crates/xshi/benches/baseline.json"
  }
  var argv = prefix.extend(["baseline", "--root", ctx.root.display(), "--baseline", baseline.display()])

  if fast {
    argv += ["--fast"]
  }

  argv += [
    "--",
    "cargo",
    "bench",
    "-p",
    "xshi",
    "--bench",
    "bench",
    "--features",
    "benchmark,laputa-asterinas",
  ]
  stages.execute(
    stages.command(
      if fast {
        "bench-fast"
      } else {
        "bench"
      },
      ctx.target.triple,
      prefix[0],
      argv,
      ctx.root,
      {},
    ),
  )
}

## Runs rustybench's syscall diagnostic workflow.
export proc syscalls(ctx: context.Context) [process, env, error, io] -> Result[Unit, Error] {
  let prefix = command_prefix(ctx)?
  let argv = prefix.extend(["syscalls", "--root", ctx.root.display()])
  stages.execute(
    stages.command(
      "bench-syscalls",
      ctx.target.triple,
      prefix[0],
      argv,
      ctx.root,
      {},
    ),
  )
}

## Runs the selective benchmark registry (`dev/performance/bench.xsh`) in
## process.
export proc pyramid(ctx: context.Context, args: List[Str]) -> Result[Unit, Error] {
  registry.invoke(ctx.root, args)
}
