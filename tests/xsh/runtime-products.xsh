type WorkerAllocation = {scope: Str, alloc_count: Int, alloc_bytes: Int}
type WorkerStats = {
  stage_count: Int,
  alloc_count: Int,
  alloc_bytes: Int,
  attributions: List[WorkerAllocation],
}
type RuntimeStats = {tracking_active: Bool, workers: WorkerStats}

proc write_script_backed_modules(root: Path, prefix: Str) [fs, error] {
  fp"{root}/helper.xsh".write(f"""##! Static helper.
## Return a terminal sequence.
export pure color() -> Str {{ {prefix}tui.red() }}
""")
  fp"{root}/dynamic.xsh".write(f"""##! Dynamic helper.
## Return a terminal sequence.
export pure color() -> Str {{ {prefix}tui.bold() }}
""")
  fp"{root}/main.xsh".write("""use helper
type Loaded = module { export pure color() -> Str }
proc main() [fs, io, error] {
  let loaded = module.load(p"dynamic.xsh")?.require(Loaded)?
  let both = helper.color() + loaded.color()
  print $both
}
""")
}

# Copy in a synchronous child so sibling test processes cannot inherit the
# writable executable descriptor from the native test runner.
proc copy_runtime_product(ctx: TestContext, source: Path, destination: Path) {
  test.expect(
    ctx,
    """cli main(source: Path, destination: Path) {
  let _ = fs.copy_file(source, destination, overwrite: false, mode: 0o700)?
}
""",
    status: 0,
    args: [source, destination],
  )?
}

test test_copied_products_check_and_run_script_backed_calls_in_static_and_loaded_modules { |ctx|
  let root = test.temp_dir(ctx, name: "copied-products-stdlib-linkage")?
  let copied_xsh = fp"{root}/xsh"
  let copied_xsht = fp"{root}/xsht"
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let _ = copy_runtime_product(ctx, ctx.xsh_bin, copied_xsh)?
  let _ = copy_runtime_product(ctx, xsht, copied_xsht)?
  write_script_backed_modules(root, "return ")

  cd (root) {
    let checked = run.capture --bytes env -u XSH_MODULE_PATH $copied_xsht check main.xsh
    assert checked.status.exited_with(0), checked.stderr.utf8() ?? checked.stderr.base64()
    assert checked.stdout == b""

    let executed = run.capture --bytes env -u XSH_MODULE_PATH $copied_xsh main.xsh
    assert executed.status.exited_with(0), executed.stderr.utf8() ?? executed.stderr.base64()
    assert executed.stdout == b"\x1b[31m\x1b[1m\n"
  }
}

test test_copied_xsht_formats_and_lints_script_backed_calls_in_static_and_loaded_modules { |ctx|
  let root = test.temp_dir(ctx, name: "copied-tool-stdlib-linkage")?
  let copy = fp"{root}/xsht"
  let _ = copy_runtime_product(ctx, fp"{ctx.xsh_bin.parent()}/xsht", copy)?
  write_script_backed_modules(root, "")

  cd (root) {
    for arguments in [["check", "."], ["fmt", "."], ["fmt", "--check", "."], ["lint", "."]] {
      let command = arguments[0]
      let output = run.capture --text env -u XSH_MODULE_PATH $copy @arguments
      assert output.status.exited_with(0), output.stderr
      assert output.stdout == ""
      if command == "fmt" {
        assert output.stderr == ""
      } else {
        # A successful check/lint emits just its closing timing line.
        let lines = output.stderr.split("\n")
        assert lines.len() == 2, output.stderr
        assert lines[1] == "", output.stderr
        assert lines[0].starts_with(f"xsht {command}: "), output.stderr
        assert " (thread time by stage: " in lines[0], output.stderr
      }
    }
  }
}

test test_runtime_stats_preserves_parallel_script_output_and_reports_worker_traffic { |ctx|
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let script = test.temp_path(ctx, name: "parallel-stats.xsh")
  script.write("""
let values = [0] |> range(0, 100)
let total = values |> par-map(jobs: 2) { |value| value * 2 } |> sum
print $total
""")
  let report = fp"{ctx.temp_root}/stats.json"
  let output = run.capture --bytes $xsht runtime-stats --json $report $script
  assert output.status.exited_with(0), output.stderr.utf8() ?? output.stderr.base64()
  assert output.stdout == b"9900\n"
  assert output.stderr == b""

  let stats = json.read(report)?.require(RuntimeStats)?
  assert stats.tracking_active
  assert stats.workers.stage_count == 2
  assert stats.workers.alloc_count > 0
  assert stats.workers.alloc_bytes > 0
  assert stats.workers.attributions.len() == 4
  for row in stats.workers.attributions {
    if row.scope == "par_map_item" {
      assert row.alloc_count > 0
      assert row.alloc_bytes > 0
      return
    }
  }
  assert false, "missing par-map item allocation attribution"
}

test test_runtime_stats_counts_repeated_nested_worker_stages { |ctx|
  let xsh = ctx.xsh_bin
  let xsht = fp"{xsh.parent()}/xsht"
  let script = test.temp_path(ctx, name: "nested-worker-stats.xsh")
  script.write("""
let calls = args[0] as Int
var seen = 0
var checksum = 0
let first: List[Int] = [0]
let queue = first.to_queue()
for value in queue |> par-map(jobs: 1) { |item|
  let result = [item] |> par-map(jobs: 1, settle: true) { |i| i + 1 }
  result[0]?
} {
  seen += 1
  checksum += value
  if seen < calls { queue.push(seen) }
}
print f"seen={seen} checksum={checksum}"
""")
  let report = fp"{ctx.temp_root}/nested-stats.json"
  for calls in [4, 128] {
    let arg = f"{calls}"
    let plain = run.capture --text $xsh $script -- $arg
    let measured = run.capture --text $xsht runtime-stats --json $report $script -- $arg
    assert plain.status.exited_with(0), plain.stderr
    assert measured.status.exited_with(0), measured.stderr
    let checksum = calls * (calls + 1) / 2
    assert plain.stdout == f"seen={calls} checksum={checksum}\n"
    assert measured.stdout == plain.stdout
    assert measured.stderr == plain.stderr

    let stats = json.read(report)?.require(RuntimeStats)?
    assert stats.tracking_active
    assert stats.workers.stage_count == calls
    assert stats.workers.attributions.len() == 4
    assert stats.workers.attributions[0].scope == "worker_setup"
    assert stats.workers.attributions[1].scope == "par_map_results"
    assert stats.workers.attributions[2].scope == "par_map_item"
    assert stats.workers.attributions[3].scope == "fused_reduce_item"
  }
}

test test_par_map_callback_output_reaches_stdout_for_every_stage_shape { |ctx|
  let output = test.expect(
    ctx,
    """
proc noisy(name: Str) -> Result[Str, Error] {
  print f"inside {name}"
  eprint f"err {name}"
  Ok(name)
}
for item in ["list"] |> par-map(jobs: 1) { |name| noisy(name) ?? "x" } { print f"got {item}" }
for item in ["queue"].to_queue() |> par-map(jobs: 1) { |name| noisy(name) ?? "x" } { print f"got {item}" }
let fused = ["fused"] |> par-map(jobs: 1) { |name| noisy(name) ?? "x" } |> reduce-by(sum: true) { |name| {key: name, value: 1} }
print f"got {fused.keys().join(separator: ",")}"
""",
    status: 0,
  )?
  assert output.stdout == "inside list\ngot list\ninside queue\ngot queue\ninside fused\ngot fused\n"
  assert output.stderr == "err list\nerr queue\nerr fused\n"
}
