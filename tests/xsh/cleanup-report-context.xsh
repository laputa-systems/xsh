# Xsh.Results.Diagnostics.cleanup_report_messages: rendering sees the active
# contexts inner-first and reports the secondary error separately.
test test_cleanup_report_renders_active_contexts_in_unwind_order { |ctx|
  let nested = test.expect(
    ctx,
    r"""
let value = ctx "outer" {
  ctx "inner" {
    defer { assert false, "cleanup failure" }
    assert false, "body failure"
    9
  }
}
print $value
""",
    status: 3,
    stderr: [
      "cleanup error [AssertionError.Failed]",
      "assertion failed: false: cleanup failure (ctx: inner) (ctx: outer)",
      "err: AssertionError.Failed: assertion failed: false: body failure (ctx: inner) (ctx: outer)",
    ],
  )?
  assert nested.stdout == ""

  let unscoped = test.expect(
    ctx,
    r"""
let value = {
  defer { assert false, "cleanup failure" }
  assert false, "body failure"
  9
}
print $value
""",
    status: 3,
    stderr: [
      "cleanup error [AssertionError.Failed]",
      "assertion failed: false: cleanup failure",
      "err: AssertionError.Failed: assertion failed: false: body failure",
    ],
  )?
  assert unscoped.stdout == ""
  assert "(ctx:" not in unscoped.stderr
}
