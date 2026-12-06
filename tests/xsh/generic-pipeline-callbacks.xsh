test generic_callbacks { |ctx|
  test.expect(ctx, p"tests/fixtures/runtime/generic-pipeline-callbacks.xsh".read_text()? + "\ngeneric_callbacks()?\n", status: 0)?
}

# An observer stage with an empty body over a list of callables needs no
# callback proof, at top level and in a proc, on both routes.
test test_empty_observer_stage_over_callables { |ctx|
  for case in [
    [r"""pure f(x: Int) -> Int { x }
let ys = [f] |> tee { |x| }
print ys.len()
""", "1\n"],
    [r"""pure f(x: Int) -> Int { x + 1 }
proc go(g: pure(x: Int) -> Int) -> Int {
  [g] |> each { |x| }
  let hs = [g] |> tee { |x| }
  let h = hs[0]
  h(1)
}
print f"{go(f)}"
""", "2\n"],
  ] {
    let script = test.temp_file(ctx, name: "empty-observer-stage.xsh", contents: bytes.from_text(case[0]))?
    let xsh = ctx.xsh_bin
    let direct = run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
    let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
    for output in [direct, frames] {
      assert output.status.ok, output.stderr
      assert output.stdout == case[1], output.stdout + output.stderr
    }
  }
}
