type Capture = {stdout: Bytes, report: Any}
type WorkerMemory = {worker_alloc_peak_bytes: Int}
type BufferStage = {
  items: Int,
  input_bytes: Int,
  buffered_bytes: Int,
  buffered_item_max_bytes: Int,
  worker: List[WorkerMemory],
}
type BufferCompleteness = {dropped: Int, omitted_path_calls: Int, overhead_ns_per_hook: Int, blocked_time_rule: Str}
type BufferReport = {
  format: Str,
  execution_status: Int,
  critical_path_kind: Str,
  complete: Bool,
  completeness: BufferCompleteness,
  stages: List[BufferStage],
}
type Site = {kind: Str, name: Str, calls: Int}
type Edge = {caller: Int, callee: Int, calls: Int}
type Region = {kind: Str, overlapping: Bool, count: Int, wall_ns: Int}
type RendezvousCompleteness = {dropped: Int, opaque_regions: List[Region]}
type RendezvousReport = {
  complete: Bool,
  completeness: RendezvousCompleteness,
  sites: List[Site],
  edges: List[Edge],
}

proc capture_profile(ctx: TestContext, root: Path, fixture: Path, folded: Bool) -> Result[Capture] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let mode = if folded { "folded" } else { "json" }
  let run_dir = fp"{root}/{fixture.name()}-{mode}"
  run_dir.mkdir()
  let json_path = fp"{run_dir}/profile.json"
  let stacks = fp"{run_dir}/profile.folded"
  let folded_args: List[Union[Str, Path]] = if folded { ["--folded", stacks] } else { [] }
  let captured = run.capture --bytes $tool profile --json $json_path @folded_args $fixture
  assert captured.status.success, captured.stderr.decode_lossy()
  if folded {
    assert ! stacks.read_text()?.is_empty()
  }
  Ok({stdout: captured.stdout, report: json.decode(json_path.read_text()?)?})
}

proc retained_stage(ctx: TestContext, root: Path, fixture: Path) -> Result[BufferStage] {
  let captured = capture_profile(ctx, root, fixture, true)?
  let report = captured.report.require(BufferReport)?
  assert report.format == "xsht-profile/1"
  assert report.execution_status == 0
  assert report.critical_path_kind == "dominant-aggregate-stack"
  assert "profile: dominant aggregate stack" in captured.stdout.decode_lossy()
  assert report.complete
  assert report.completeness.dropped == 0
  assert report.completeness.omitted_path_calls == 0
  assert report.completeness.overhead_ns_per_hook > 0
  assert "overlapping" in report.completeness.blocked_time_rule
  Ok(report.stages[0])
}

test test_profile_parallel_retained_bytes_scale { |ctx|
  let root = test.temp_dir(ctx)?
  let fixtures = p"crates/xsht/tests/fixtures/profile".resolve()?
  let small = fp"{fixtures}/retained-1024.xsh"
  let a = retained_stage(ctx, root, small)?
  let b = retained_stage(ctx, root, fp"{fixtures}/retained-2048.xsh")?
  assert a.items == 4
  assert ! a.worker.is_empty()
  for worker in a.worker {
    assert worker.worker_alloc_peak_bytes > 0
  }
  assert a.input_bytes == 32
  assert a.buffered_bytes >= 4KiB and a.buffered_bytes <= 8KiB + 256
  assert a.buffered_item_max_bytes >= 1024 and a.buffered_item_max_bytes <= 1100
  assert b.buffered_item_max_bytes >= 2048 and b.buffered_item_max_bytes <= 2150
  assert b.buffered_bytes * 10 >= a.buffered_bytes * 18 and b.buffered_bytes * 10 <= a.buffered_bytes * 22

  let plain = run.capture --bytes ${ctx.xsh_bin} $small
  assert plain.status.success, plain.stderr.decode_lossy()
  let profiled = capture_profile(ctx, root, small, false)?
  assert profiled.stdout.starts_with(plain.stdout)
}

test test_profile_parallel_rendezvous { |ctx|
  let root = test.temp_dir(ctx)?
  let fixture = p"tests/fixtures/runtime/par-map-rendezvous.xsh".resolve()?
  let captured = capture_profile(ctx, root, fixture, false)?
  let report = captured.report.require(RendezvousReport)?
  assert report.complete and report.completeness.dropped == 0
  let stages = [i for i in range(report.sites.len()) if report.sites[i].name == "par-map" and report.sites[i].kind == "core"]
  let callbacks = collect {
    for i in range(report.sites.len()) {
      let site = report.sites[i]
      yield i when site.name == "touch" and site.kind == "method" and site.calls == 2
    }
  }
  assert ! stages.is_empty(), "missing parallel stage"
  assert ! callbacks.is_empty(), "missing two-call touch site"
  let stage = stages[0]
  let callback = callbacks[0]
  assert report.edges |> any { .caller == stage and .callee == callback and .calls == 2 }
  assert report.completeness.opaque_regions |> any {
    .kind == "parallel-workers" and .overlapping and .count == 2 and .wall_ns > 0
  }
}
