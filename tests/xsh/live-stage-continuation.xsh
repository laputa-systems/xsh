type ExecutionStats = {alloc_count: Int}
type StageStats = {tracking_active: Bool, execution: ExecutionStats}

const PIPELINE_BODY = r"""  let total = range(SIZE) |> map { |i| i * 2 + 1 } |> where { |value| value % 3 != 0 } |> reduce(0) { |sum, value| sum + value }
  print $total
"""

proc live_stage_allocations(ctx: TestContext, context: Str, size: Int, expected: Str) -> Result[Int] {
  let root = test.temp_dir(ctx, name: f"{context}-{size}")?
  let script = fp"{root}/pipeline.xsh"
  let body = PIPELINE_BODY.replace("SIZE", with: f"{size}")
  if context == "deadline" {
    script.write("within 1h {\n" + body + "}\n")
  } else {
    script.write(r"""let child = spawn run sleep 3 ?
if true {
""" + body + r"""}
child.cancel(signal: "TERM", kill_after: 1s)?
""")
  }

  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let report = fp"{root}/report.json"
  let output = run.capture --text $xsht runtime-stats --json $report $script
  assert output.status.exited_with(0), output.stderr
  assert output.stdout == expected and output.stderr == "", f"{output.stdout}{output.stderr}"
  let stats = json.read(report)?.require(StageStats)?
  assert stats.tracking_active and stats.execution.alloc_count > 0
  Ok(stats.execution.alloc_count)
}

proc check_live_stage_growth(ctx: TestContext, context: Str) {
  let small = live_stage_allocations(ctx, context, 2048, "2794837\n")?
  let large = live_stage_allocations(ctx, context, 8192, "44733781\n")?
  # Count steady-state allocation growth, excluding constant setup and cleanup.
  assert large - small < 4 * (8192 - 2048), f"{context}: {small} to {large} allocations"
}

test test_pipeline_callbacks_in_a_deadline_reuse_stage_continuation { |ctx|
  check_live_stage_growth(ctx, "deadline")
}

test test_pipeline_callbacks_with_an_owned_child_reuse_stage_continuation { |ctx|
  check_live_stage_growth(ctx, "child")
}
