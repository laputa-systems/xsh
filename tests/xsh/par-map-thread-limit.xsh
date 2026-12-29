# A stage whose worker threads the system refuses goes on with those it has, or
# fails with an error after the script's cleanup. Each case runs in its own
# process, which lowers its thread limit.

const WITHOUT_THREADS = r"""proc without_threads() [process, error] {
  process.set_rlimit("nproc", soft: 1, hard: 1)?
}
"""

proc skip_where_unlimited() [process, env, error] {
  test.skip("root is not held to a thread limit") when applet.current_euid() == 0
  test.skip("only Linux counts threads against this limit") when system.uname()?.sysname != "Linux"
}

test test_a_stage_without_workers_fails_after_cleanup { |ctx|
  skip_where_unlimited()
  for stage in [
    "[1, 2, 3] |> par-map(jobs: 2) { |n| n * 2 }",
    "[1, 2, 3] |> par-map(jobs: 2) { |n| n } |> reduce-by(sum: true) { |n| {key: \"all\", value: n} }",
  ] {
    let ran = test.expect(ctx, WITHOUT_THREADS + r"""proc cleanup() [io] { print "cleaned" }
proc attempt() [process, error, io] {
  defer cleanup()
  without_threads()
  let result = """ + stage + r"""
  print "completed"
}
attempt()
""", status: 3, stderr: ["could not start a worker"])?
    assert ran.stdout == "cleaned\n", stage
  }
}

test test_a_stage_goes_on_with_the_workers_it_has { |ctx|
  skip_where_unlimited()
  let ran = test.expect(ctx, WITHOUT_THREADS + r"""let warm = [1, 2] |> par-map(jobs: 2) { |n| n }
without_threads()
let doubled = [1, 2, 3, 4, 5, 6] |> par-map(jobs: 6) { |n| n * 2 }
print ${doubled.len()}
""", status: 0)?
  assert ran.stdout == "6\n"
}
