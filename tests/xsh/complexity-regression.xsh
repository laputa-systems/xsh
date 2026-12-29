test test_complexity_suite_scales_with_the_work_not_the_collection { |ctx|
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let output = env ({XSH_PREPARED_CACHE: "off"}) {
    run.capture --text $ctx.xsh_bin dev/perf/complexity.xsh -- --xsht $xsht
  }
  assert output.status.exited_with(0), output.stderr + output.stdout
  assert "complexity: " in output.stdout, output.stdout
  assert " cases scale with the work, not the collection" in output.stdout, output.stdout
}
