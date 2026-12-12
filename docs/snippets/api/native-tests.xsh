use version

test parses_semver { |ctx|
  let v = version.parse("1.2.3")?
  assert v.major == 1
  assert v.minor == 2, f"minor of {ctx.name}"
}

test runs_script [fs, process, error] { |ctx|
  test.expect(ctx, "print \"hi\"", status: 0, stdout: ["hi"])?
}
