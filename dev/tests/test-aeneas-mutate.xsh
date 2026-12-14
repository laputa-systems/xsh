# The literal replacement that `dev/verify/aeneas/mutant.sh` applies to a copy
# of the slice.

pure mutator(ctx: TestContext) -> Path {
  fp"{ctx.file.parent().parent()}/verify/aeneas/mutate.xsh"
}

test test_replaces_every_occurrence_of_a_literal_and_keeps_the_rest { |ctx|
  let root = test.temp_dir(ctx, name: "aeneas-mutate")?
  let target = fp"{root}/arith.rs"
  target.write("a => left.checked_add(right),\nb => left.checked_add(right),\n// (x|y) $1 \\n *\n", mode: 0o640)
  let script = mutator(ctx)
  let out = run.capture --text $ctx.xsh_bin $script -- $target "left.checked_add(right)" "Some(left.wrapping_add(right))"
  assert out.status.exited_with(0), out.stderr
  assert out.stdout == "" and out.stderr == "", out.stderr
  assert target.read_text()? == "a => Some(left.wrapping_add(right)),\nb => Some(left.wrapping_add(right)),\n// (x|y) $1 \\n *\n"
  assert fs.stat(target)?.mode % 4096 == 0o640

  # The pattern is a literal, not a regular expression, and the replacement
  # is not expanded.
  let literal = run.capture --text $ctx.xsh_bin $script -- $target "(x|y)" "$1&"
  assert literal.status.exited_with(0), literal.stderr
  assert "// $1& $1 \\n *" in target.read_text()?
}

test test_a_missing_file_fails_without_creating_it { |ctx|
  let root = test.temp_dir(ctx, name: "aeneas-mutate-missing")?
  let target = fp"{root}/absent.rs"
  let script = mutator(ctx)
  let out = run.capture --text $ctx.xsh_bin $script -- $target a b
  assert !out.status.exited_with(0)
  assert "absent.rs" in out.stderr, out.stderr
  assert !target.exists()?
}

test test_missing_operands_are_a_usage_error { |ctx|
  let script = mutator(ctx)
  let out = run.capture --text $ctx.xsh_bin $script -- only-a-file
  assert out.status.exited_with(2), out.stderr
  assert "usage: mutate FILE ORIGINAL REPLACEMENT" in out.stderr, out.stderr
}
