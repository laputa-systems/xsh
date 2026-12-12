proc greeting(name: Str) -> Str {
  f"hello {name}"
}

test greets_by_name { |ctx|
  assert greeting("ada") == "hello ada", f"greeting in {ctx.name}"
}

test runs_script [fs, process, error] { |ctx|
  test.expect(ctx, "print \"hi\"", status: 0, stdout: ["hi"])?
}
