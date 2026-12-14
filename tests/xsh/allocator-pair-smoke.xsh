test ordinary_child_stdout_agrees { |ctx|
  let expected = env.get("XSH_ALLOCATOR_PAIR_CHILD")?
  assert ctx.xsh_bin.display() == expected
  let result = test.run_xsh(ctx, r"""
let rows = [{name: "one", value: 19}, {name: "two", value: 23}]
let sum = rows[0].value + rows[1].value
print ${sum}
""")?
  assert result.success, result.stderr
  assert result.stdout == "42\n", result.stdout
  assert result.stderr == "", result.stderr
}
