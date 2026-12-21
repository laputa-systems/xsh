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

type QueueReport = {
  complete: Bool,
  execution_status: Int,
  completeness: RendezvousCompleteness,
  sites: List[Site],
  edges: List[Edge],
  stages: List[BufferStage],
}

proc work_list_profile(ctx: TestContext, source: Str, output: Bytes, status: Int) -> Result[QueueReport] {
  let root = test.temp_dir(ctx)?
  let fixture = fp"{root}/queue.xsh"
  fixture.write(source)
  let script = fixture.resolve()?
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let path = fp"{root}/profile.json"
  let plain_dir = fp"{root}/plain"
  let profile_dir = fp"{root}/profile"
  plain_dir.mkdir()
  profile_dir.mkdir()
  let plain = cd (plain_dir) { run.capture --bytes ${ctx.xsh_bin} $script }
  let profiled = cd (profile_dir) { run.capture --bytes $tool profile --quiet --json $path $script }
  assert plain.status.exited_with(status), plain.stderr.decode_lossy()
  assert profiled.status.exited_with(status), profiled.stderr.decode_lossy()
  assert plain.stdout == output
  assert profiled.stdout == plain.stdout
  # A runtime error names the executable emitting it: xsht versus xsh.
  let plain_errors = [line for line in plain.stderr.decode_lossy().lines() if ! line.starts_with("executable: ")]
  let profile_errors = [line for line in profiled.stderr.decode_lossy().lines() if ! line.starts_with("executable: ")]
  assert profile_errors == plain_errors
  let report = json.decode(path.read_text()?)?.require(QueueReport)?
  assert report.execution_status == status
  Ok(report)
}

proc queue_site(report: QueueReport, name: Str, calls: Int) -> Result[Int] {
  let matches = [i for i in range(report.sites.len()) if report.sites[i].name == name]
  assert matches.len() == 1, f"expected one site for {name}"
  let index = matches[0]
  assert report.sites[index].calls == calls, f"wrong call count for {name}"
  Ok(index)
}

test test_profile_work_list_attributes_replenished_items_to_the_stage { |ctx|
  let report = work_list_profile(ctx, """
pure twice(n: Int) -> Int { n * 2 }
pure add_one(n: Int) -> Int { n + 1 }
proc drain() -> Int {
  let work = [1].to_queue()
  var sum = 0
  for n in work |> par-map(jobs: 1) { |n| twice(n) } {
    sum += add_one(n)
    if n < 8 { work.push(n / 2 + 1) }
  }
  sum
}
print drain()
""", b"24\n", 0)?
  assert report.complete and report.completeness.dropped == 0
  let caller = queue_site(report, "drain", 1)?
  let stage = queue_site(report, "par-map", 1)?
  let item = queue_site(report, "twice", 4)?
  let consumer = queue_site(report, "add_one", 4)?
  assert report.edges |> any { .caller == caller and .callee == stage and .calls == 1 }
  assert report.edges |> any { .caller == stage and .callee == item and .calls == 4 }
  assert report.edges |> any { .caller == caller and .callee == consumer and .calls == 4 }
  assert ! (report.edges |> any { .caller == stage and .callee == consumer })
  assert report.stages.is_empty(), "a queue does not report worker lifetime timings"
  assert ! (report.completeness.opaque_regions |> any { .kind == "parallel-workers" })
}

test test_profile_work_list_distinguishes_empty_and_fused_stages { |ctx|
  let empty = work_list_profile(ctx, """
pure twice(n: Int) -> Int { n * 2 }
let items: List[Int] = []
let work = items.to_queue()
for n in work |> par-map(jobs: 2) { |n| twice(n) } { print $n }
""", b"", 0)?
  assert empty.complete and empty.completeness.dropped == 0
  assert ! (empty.sites |> any { .name == "twice" })

  let fused = work_list_profile(ctx, """
pure twice(n: Int) -> Int { n * 2 }
let sums = [1, 2, 3, 4] |> par-map(jobs: 2) { |n| twice(n) } |> reduce-by(sum: true) { |n| {key: "all", value: n} }
print sums["all"]
""", b"20\n", 0)?
  assert ! fused.complete and fused.completeness.dropped == 1
  assert ! (fused.sites |> any { .name == "twice" })
}

test test_profile_work_list_keeps_completed_calls_when_the_loop_stops { |ctx|
  let early = work_list_profile(ctx, """
pure twice(n: Int) -> Int { n * 2 }
let work = [1, 2, 3].to_queue()
for n in work |> par-map(jobs: 1) { |n| twice(n) } {
  print $n
  break
}
""", b"2\n", 0)?
  assert early.complete and early.completeness.dropped == 0
  let stage = queue_site(early, "par-map", 1)?
  let item = queue_site(early, "twice", 1)?
  assert early.edges |> any { .caller == stage and .callee == item and .calls == 1 }

  let failed = work_list_profile(ctx, """
pure divide(n: Int) -> Int { 12 / n }
let work = [2, 0, 3].to_queue()
for n in work |> par-map(jobs: 1) { |n| divide(n) } { print $n }
""", b"6\n", 3)?
  let failed_stage = queue_site(failed, "par-map", 1)?
  let failed_item = queue_site(failed, "divide", 2)?
  assert failed.edges |> any { .caller == failed_stage and .callee == failed_item and .calls == 2 }

  let settled = work_list_profile(ctx, """
proc divide(n: Int) -> Int {
  assert n > 0, "no zero"
  12 / n
}
let work = [2, 0, 3].to_queue()
for n in work |> par-map(jobs: 1, settle: true) { |n| divide(n) } {
  print (n ?? { |_| -1 })
}
""", b"6\n-1\n4\n", 0)?
  assert settled.complete and settled.completeness.dropped == 0
  let settled_stage = queue_site(settled, "par-map", 1)?
  let settled_item = queue_site(settled, "divide", 3)?
  assert settled.edges |> any { .caller == settled_stage and .callee == settled_item and .calls == 3 }
}

test test_profile_work_list_adopts_the_remaining_worker_on_break { |ctx|
  let report = work_list_profile(ctx, """
proc announce(started: Path) [fs, error] -> Result[Unit] {
  started.write("ready")
}
proc await_marker(marker: Path) [fs, time, error] -> Result[Unit] {
  let deadline = time.monotonic()? + 10000000000
  while ! marker.exists() {
    assert time.monotonic()? < deadline, "work-list rendezvous timed out"
    time.sleep(1ms)
  }
  Ok(())
}
proc work(n: Int, started: Path, left: Path) [fs, time, error] -> Result[Int] {
  if n == 0 {
    announce(started)?
    await_marker(left)?
  } else {
    await_marker(started)?
  }
  Ok(n)
}
let started = p"worker-started"
let left = p"body-left"
let work_queue = [0, 1].to_queue()
for n in work_queue |> par-map(jobs: 2) { |n| work(n, started, left)? } {
  print $n
  left.write("done")?
  break
}
""", b"1\n", 0)?
  assert report.complete and report.completeness.dropped == 0
  let stage = queue_site(report, "par-map", 1)?
  let callback = queue_site(report, "work", 2)?
  let announcement = queue_site(report, "announce", 1)?
  assert report.edges |> any { .caller == stage and .callee == callback and .calls == 2 }
  assert report.edges |> any { .caller == callback and .callee == announcement and .calls == 1 }
}
