test signature_cli_selection_and_stops { |ctx|
  let source = """
    pure helper() -> Str { "selected" }
    cli main one() { print (helper()) }
    cli main two() { print "two" }
    """
  let selected = test.expect(ctx, source, status: 0, args: ["one"], env: {}, stdin: b"", name: "sample.xsh")?
  assert selected.stdout == "selected\n"
  assert selected.stderr == ""
  let help = test.run_script(ctx, source, ["--help"], {}, b"", "sample.xsh")?
  let usage = "usage: sample.xsh-2 COMMAND [ARGS]...\n\ncommands:\n  one\n  two\n\nRun `sample.xsh-2 COMMAND --help` for the arguments of a command.\n"
  assert help.status == 0
  assert help.stdout == usage
  assert help.stderr == ""
  let invalid = test.expect(ctx, source, status: 2, args: ["nope"], env: {}, stdin: b"", name: "sample.xsh")?
  assert invalid.stdout == ""
  assert invalid.stderr == "unknown subcommand `nope`\n\n" + usage.replace("sample.xsh-2", with: "sample.xsh-3")
}

test script_without_signature_cli_keeps_preparation { |ctx|
  let source = "pure helper() -> Str { \"ordinary\" }\nprint (helper())\n"
  let result = test.expect(ctx, source, status: 0)?
  assert result.stdout == "ordinary\n"
  assert result.stderr == ""
}
