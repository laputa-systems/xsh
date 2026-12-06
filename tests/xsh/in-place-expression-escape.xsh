test test_completed_escape_leaves_the_context_once { |ctx|
  let source = r"""proc trigger(xs: List[Int]) -> Result[Int] {
  let _ = try {
    ctx "leaked-ctx" {
      BODY
    }
  }
  defer { error.fail("cleanup failed")? }
  error.fail("primary")?
  Ok(0)
}
let _ = trigger([])?
"""
  let failures = collect {
    for body in [
      "let x = xs.get(0)? + 1; x",
      "let x: Int = xs.get(0)? + 1; x",
      "let x: Bool = xs.get(0)? == 0; if x { 1 } else { 0 }",
      "var x = 0; x = xs.get(0)? + 1; x",
      "var x = false; x = xs.get(0)? == 0; if x { 1 } else { 0 }",
      "var x = 0; x += xs.get(0)? + 1; x",
      "var x = [0]; let ys: List[List[Int]] = []; x = x + ys.get(0)?; x.len()",
      "if xs.get(0)? == 0 { print 0 }; 0",
      "let x = if xs.get(0)? == 0 { process.current_pid()? } else { 0 }; x",
      "let x = {first: xs.get(0)? + 1, later: process.current_pid()?}; x.first",
    ] {
      let output = test.expect(
        ctx,
        source.replace("BODY", with: body),
        status: 3,
        stderr: ["cleanup failed", "err: validation: primary"],
      )?
      if "(ctx: leaked-ctx)" in output.stderr { yield body }
    }
  }
  assert failures == [], failures.join("\n")
}
