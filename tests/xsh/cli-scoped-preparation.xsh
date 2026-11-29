test signature_cli_selection_and_stops { |ctx|
  let source = """
    pure helper() -> Str { "selected" }
    cli main one() { print (helper()) }
    cli main two() { print "two" }
    """
  let selected = test.run_script(ctx, source, ["one"], {}, b"", "sample.xsh")?
  assert selected.status == 0
  assert selected.stdout == "selected\n"
  assert selected.stderr == ""
  let help = test.run_script(ctx, source, ["--help"], {}, b"", "sample.xsh")?
  let usage = "usage: sample.xsh-2 COMMAND [ARGS]...\n\ncommands:\n  one\n  two\n\nRun `sample.xsh-2 COMMAND --help` for the arguments of a command.\n"
  assert help.status == 0
  assert help.stdout == usage
  assert help.stderr == ""
  let invalid = test.run_script(ctx, source, ["nope"], {}, b"", "sample.xsh")?
  assert invalid.status == 2
  assert invalid.stdout == ""
  assert invalid.stderr == "unknown subcommand `nope`\n\n" + usage.replace("sample.xsh-2", with: "sample.xsh-3")
}

test script_without_signature_cli_keeps_preparation { |ctx|
  let source = "pure helper() -> Str { \"ordinary\" }\nprint (helper())\n"
  let result = test.run_script(ctx, source)?
  assert result.status == 0
  assert result.stdout == "ordinary\n"
  assert result.stderr == ""
}
