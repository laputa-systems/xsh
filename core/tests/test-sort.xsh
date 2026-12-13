use core.lib.text_a2 as text

test test_sort_unique_reverse { |ctx|
  let input = test.temp_file(ctx, name: "sort.txt", contents: b"b\na\nb\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -u -r $input
  let output_lines = output.lines().collect()
  assert output_lines[0] == "b"
  assert output_lines[1] == "a"
  let keyed = test.temp_file(ctx, name: "keyed.txt", contents: b"b,20\na,3\nc,1\n")?
  let by_second = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -t, -k2 -n $keyed
  let by_second_lines = by_second.lines().collect()
  assert by_second_lines[0] == "c,1"
  assert by_second_lines[2] == "b,20"
}

test test_sort_fold_case_uses_raw_line_as_tie_breaker { |ctx|
  let root = test.temp_dir(ctx, name: "sort-fold-case-tie")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"A\na\n_\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-f"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"A\na\n_\n"
  assert stderr.read_bytes()?.is_empty()

  let unique_input = b"a\n_\n"
  let unique = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-fu"], root,
    {LC_ALL: "C"}, unique_input, stdout, stderr))?
  assert unique.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\n_\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_dictionary_and_nonprinting_order { |ctx|
  let root = test.temp_dir(ctx, name: "sort-character-order")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let dictionary_input = b"./bbc\nbbd\nbbb\n"
  let dictionary = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-d"], root,
    {LC_ALL: "C"}, dictionary_input, stdout, stderr))?
  assert dictionary.exit_code()? == 0
  assert stdout.read_bytes()? == b"bbb\n./bbc\nbbd\n"
  assert stderr.read_bytes()?.is_empty()

  let nonprinting_input = bytes.from_text("a👦🏻aa\naaaa\n")
  let nonprinting = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-i"], root,
    {LC_ALL: "C"}, nonprinting_input, stdout, stderr))?
  assert nonprinting.exit_code()? == 0
  assert stdout.read_bytes()? == nonprinting_input
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_ignore_leading_blanks_preserves_utf8 { |ctx|
  let root = test.temp_dir(ctx, name: "sort-leading-blanks-utf8")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"é\n a\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-b"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b" a\né\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_dictionary_and_nonprinting_conflict_with_numeric { |ctx|
  let root = test.temp_dir(ctx, name: "sort-character-order-conflict")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for args in [["-dn"], ["-in"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 2
    assert stderr.read_text()? == f"sort: options '{args[0]}' are incompatible\n"
    assert stdout.read_bytes()?.is_empty()
  }
  for args in [["-dg"], ["-dM"], ["-ig"], ["-iM"], ["-k", "1d,1n"], ["-k", "1i,1M"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 2, args.join(" ")
    assert stderr.read_text()?.starts_with("sort: options '-"), args.join(" ")
    assert stdout.read_bytes()?.is_empty()
  }
  let inherited = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-d", "-k", "1,1n"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert inherited.exit_code()? == 0, stderr.read_text()?
}

test test_sort_unique_check_compares_primary_keys { |ctx|
  let root = test.temp_dir(ctx, name: "sort-unique-check-keys")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for args in [["-t,", "-k2,2n"], ["-t,", "-k2,2g"], ["-t,", "-k2,2V"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "--check", "-u", @args], root, {LC_ALL: "C"}, b"a,1\nb,1\n", stdout, stderr))?
    assert result.exit_code()? == 1
    assert stdout.read_bytes()?.is_empty()
    assert stderr.read_bytes()? == b"sort: -:2: disorder: b,1\n"
  }
}

test test_sort_multiple_key_fields_and_check { |ctx|
  let root = test.temp_dir(ctx, name: "sort-multiple-key-fields")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"b 2 9\na 2 3\nc 1 5\nd 2\n"
  let expected = b"c 1 5\nb 2 9\na 2 3\nd 2\n"
  for args in [["-k2,2n", "-k3,3nr"], ["-k2,2g", "-k3,3gr"]] {
    let sorted = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root, {LC_ALL: "C"}, input, stdout, stderr))?
    assert sorted.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == expected
    let checked = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "--check", @args], root, {LC_ALL: "C"}, expected, stdout, stderr))?
    assert checked.exit_code()? == 0, stderr.read_text()?
    assert stderr.read_bytes()?.is_empty()
  }
  let separated = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-t,", "-k2,2", "-k1,1"], root, {LC_ALL: "C"},
    b"x,,z\n,,\na,1\na,1,\n,0,\n,,2\n", stdout, stderr))?
  assert separated.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == b",,\n,,2\nx,,z\n,0,\na,1\na,1,\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_keys_with_utf8_neighbors { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-utf8-neighbors")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"é,7,x\nz,7é,1\nb,2,é\nc,10,z\n"
  let cases = [
    {args: ["-t,", "-k2,2n", "-r"], input: b",7é,1\n", expected: b",7é,1\n"},
    {args: ["-t,", "-k2,2n", "-r"], input: input, expected: b"c,10,z\né,7,x\nz,7é,1\nb,2,é\n"},
    {args: ["-t,", "-k2.1,2.1n"], input: input, expected: b"c,10,z\nb,2,é\nz,7é,1\né,7,x\n"},
    {args: ["-t,", "-k2.2,2n"], input: input, expected: b"b,2,é\nc,10,z\nz,7é,1\né,7,x\n"},
  ]
  for case in cases {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args], root, {LC_ALL: "C"}, case.input, stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == case.expected
    assert stderr.read_bytes()?.is_empty()
  }
}

test test_sort_numeric_rejects_leading_plus_and_uses_line_tie_break { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-plus")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n"], root,
    {LC_ALL: "C"}, b"+2\n+1\n+10\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"+1\n+10\n+2\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_general_numeric_exponents_and_extremes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-numeric")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"1\n2e3\n1e-5\n0\n-1.7976931348623157e+308\n1.7976931348623157e+308\nNaN\ninf\n-inf\n64e+\n10E\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-g"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"NaN\n-inf\n-1.7976931348623157e+308\n0\n1e-5\n1\n10E\n64e+\n2e3\n1.7976931348623157e+308\ninf\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_general_numeric_stable_equal_values { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-numeric-stable")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"1.0\n1\n1e0\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-gs"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == input
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_general_numeric_orders_past_double_precision { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-precision")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-g"], root,
    {LC_ALL: "C"}, b"10.000000000000004\n10\n1.0000000000000002e1\n-10.000000000000004\n-10\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"-10.000000000000004\n-10\n10\n1.0000000000000002e1\n10.000000000000004\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_general_numeric_invalid_values_precede_nan_and_numbers { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-invalid")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-g"], root,
    {LC_ALL: "C"}, b"\nword\nNaN\n-inf\n-2\n0\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"\nword\nNaN\n-inf\n-2\n0\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_month_order_stability_and_uniqueness { |ctx|
  let root = test.temp_dir(ctx, name: "sort-month-mode")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"JAn\nMAY\n000may\nJun\nFeb\nJul 2\nJul 1\nJul 3\n asdf\n"
  for args in [["-M"], ["--month-sort"], ["--sort=month"], ["--sort=mont"], ["--sort=m"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root,
      {LC_ALL: "C"}, input, stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == b" asdf\n000may\nJAn\nFeb\nMAY\nJun\nJul 1\nJul 2\nJul 3\n"
    assert stderr.read_bytes()?.is_empty()
  }

  let stable = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-Ms"], root,
    {LC_ALL: "C"}, b"Jul 2\nJul 1\nJul 3\n", stdout, stderr))?
  assert stable.exit_code()? == 0
  assert stdout.read_bytes()? == b"Jul 2\nJul 1\nJul 3\n"
  assert stderr.read_bytes()?.is_empty()

  let unique = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-Mu"], root,
    {LC_ALL: "C"}, b"JUNNNN\n\nAPR\nMAY\nJUN\nAUG\n", stdout, stderr))?
  assert unique.exit_code()? == 0
  assert stdout.read_bytes()? == b"\nAPR\nMAY\nJUNNNN\nAUG\n"
  assert stderr.read_bytes()?.is_empty()

  let sorted = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-cM"], root,
    {LC_ALL: "C"}, b"Jan\nFeb\n", stdout, stderr))?
  assert sorted.exit_code()? == 0
  assert stdout.read_bytes()?.is_empty()
  assert stderr.read_bytes()?.is_empty()

  let disorder = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-cM"], root,
    {LC_ALL: "C"}, b"Feb\nJan\n", stdout, stderr))?
  assert disorder.exit_code()? == 1
  assert stdout.read_bytes()?.is_empty()
  assert stderr.read_text()? == "sort: -:2: disorder: Jan\n"

  let duplicate = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-cuM"], root,
    {LC_ALL: "C"}, b"Jan\nJAN\n", stdout, stderr))?
  assert duplicate.exit_code()? == 1
  assert stdout.read_bytes()?.is_empty()
  assert stderr.read_text()? == "sort: -:2: disorder: JAN\n"
}

test test_sort_files0_from_reads_raw_file_name_lists { |ctx|
  let root = test.temp_dir(ctx, name: "sort-files0-from")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  let names = fp"{root}/names0"
  first.write("mango\nkiwi")
  second.write("apple\nbanana\n")
  names.write(bytes.concat([first.bytes(), b"\0", second.bytes(), b"\0"]))

  let from_file = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--files0-from", names], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert from_file.exit_code()? == 0
  assert stdout.read_bytes()? == b"apple\nbanana\nkiwi\nmango\n"
  assert stderr.read_bytes()?.is_empty()

  let from_stdin = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--files0-from=-"], root,
    {LC_ALL: "C"}, bytes.concat([first.bytes(), b"\0", second.bytes()]), stdout, stderr))?
  assert from_stdin.exit_code()? == 0
  assert stdout.read_bytes()? == b"apple\nbanana\nkiwi\nmango\n"
  assert stderr.read_bytes()?.is_empty()

  let invalid = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--files0-from=-"], root,
    {LC_ALL: "C"}, b"first\0\0second\0", stdout, stderr))?
  assert invalid.exit_code()? == 2
  assert stdout.read_bytes()?.is_empty()
  assert stderr.read_text()? == "sort: -:2: invalid zero-length file name\n"
}

test test_sort_merge_orders_sorted_inputs_with_sort_options { |ctx|
  let root = test.temp_dir(ctx, name: "sort-merge")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let first = fp"{root}/first"
  let second = fp"{root}/second"

  first.write("alpha\ngamma\n")
  second.write("beta\ndelta\n")
  let merged = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert merged.exit_code()? == 0
  assert stdout.read_bytes()? == b"alpha\nbeta\ndelta\ngamma\n"
  assert stderr.read_bytes()?.is_empty()

  let checked = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "-c", first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert checked.exit_code()? == 0
  assert stdout.read_bytes()?.is_empty()
  assert stderr.read_bytes()?.is_empty()

  first.write("9\n5\n1\n")
  second.write("8\n4\n2\n")
  let reversed = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "-r", first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert reversed.exit_code()? == 0
  assert stdout.read_bytes()? == b"9\n8\n5\n4\n2\n1\n"
  assert stderr.read_bytes()?.is_empty()

  first.write("01 apple\n2 pear\n")
  second.write("1 banana\n3 plum\n")
  let stable = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "-s", "-n", "-k1,1", first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert stable.exit_code()? == 0
  assert stdout.read_bytes()? == b"01 apple\n1 banana\n2 pear\n3 plum\n"
  assert stderr.read_bytes()?.is_empty()

  first.write(b"alpha\0gamma\0")
  second.write(b"beta\0delta\0")
  let zero_terminated = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "-z", first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert zero_terminated.exit_code()? == 0
  assert stdout.read_bytes()? == b"alpha\0beta\0delta\0gamma\0"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_merge_unique_and_output_file { |ctx|
  let root = test.temp_dir(ctx, name: "sort-merge-unique-output")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  let output = fp"{root}/output"

  first.write("1\n3\n5\n")
  second.write("1.0\n2\n3.0\n")
  let unique = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "-n", "-u", first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert unique.exit_code()? == 0
  assert stdout.read_bytes()? == b"1\n2\n3\n5\n"
  assert stderr.read_bytes()?.is_empty()

  output.write("stale contents that must be truncated\n")
  let redirected = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "-o", output, first], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert redirected.exit_code()? == 0
  assert stdout.read_bytes()?.is_empty()
  assert output.read_bytes()? == b"1\n3\n5\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_version_order_follows_filenvercmp { |ctx|
  let input = test.temp_file(ctx, name: "versions", contents: b"x0a\nx\nx0~\nx~\nx5\na1\na01\na1.\n.\n..\n.x\n0~\n~\n.x000~10\n..0\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -V -s $input
  assert output == ".\n..\n.x000~10\n.x\n..0\n~\n0~\na1\na01\na1.\nx~\nx0~\nx\nx0a\nx5\n"
  let reversed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -V -s -r $input
  assert reversed == "x5\nx0a\nx\nx0~\nx~\na1.\na1\na01\n0~\n~\n..0\n.x\n.x000~10\n..\n.\n"
}

test test_sort_version_unique_and_reverse_keep_equal_lines_in_input_order { |ctx|
  let input = test.temp_file(ctx, name: "versions", contents: b"a1\nb\na01\na\na1.\na\nc\n")?
  let unique = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -V -u $input
  assert unique == "a\na1\na1.\nb\nc\n"
  let stable_reverse = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -s -V -r $input
  assert stable_reverse == "c\nb\na1.\na1\na01\na\na\n"
}

test test_sort_general_numeric_keeps_values_beyond_double_range_apart { |ctx|
  let input = test.temp_file(ctx, name: "floats", contents: b"2.2250738585072014e-308\n-3.3621031431120935063e-4932\n1e400\n-inf\n1e10\n1e1\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -s -g $input
  assert output == "-inf\n-3.3621031431120935063e-4932\n2.2250738585072014e-308\n1e1\n1e10\n1e400\n"
  let tiny = test.temp_file(ctx, name: "tiny", contents: b"3.3621031431120935063e-4932\n0\n")?
  let tiny_sorted = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -g $tiny
  assert tiny_sorted == "0\n3.3621031431120935063e-4932\n"
}

test test_sort_merge_temp_directory_failure_names_the_directory { |ctx|
  let root = test.temp_dir(ctx, name: "sort-temp-missing")?
  let missing = fp"{root}/missing"
  let first = test.temp_file(ctx, name: "first", contents: b"a\n")?
  let second = test.temp_file(ctx, name: "second", contents: b"b\n")?
  let third = test.temp_file(ctx, name: "third", contents: b"c\n")?
  let error = test.temp_path(ctx, name: "temp-error")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- -m --batch-size=2 -T $missing $first $second $third 2> $error
  assert status.exited_with(2)
  assert error.read_text()?.starts_with(f"sort: cannot create temporary file in '{missing}': ")
}

test test_sort_files0_from_extra_operand_has_usage_hint { |ctx|
  let list = test.temp_file(ctx, name: "list", contents: b"a\0")?
  let error = test.temp_path(ctx, name: "files0-error")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/sort.xsh" -- --files0-from $list no-such 2> $error
  assert status.exited_with(2)
  assert error.read_text()?.ends_with("file operands cannot be combined with --files0-from\nTry 'sort --help' for more information.\n")
}

test test_sort_batch_size_validation { |ctx|
  let root = test.temp_dir(ctx, name: "sort-batch-size")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"

  let minimum = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--batch-size=0"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert minimum.exit_code()? == 2
  assert stderr.read_text()? == "sort: invalid --batch-size argument '0'\nsort: minimum --batch-size argument is '2'\n"
  assert stdout.read_bytes()?.is_empty()

  let invalid = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "--batch-size=a"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert invalid.exit_code()? == 2
  assert stderr.read_text()? == "sort: invalid --batch-size argument 'a'\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_buffer_size_rejects_percent_after_suffix { |ctx|
  let root = test.temp_dir(ctx, name: "sort-buffer-size-percent")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--buffer-size=0x123%"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 2
  assert stderr.read_text()? == "sort: invalid suffix in -S argument '0x123%'\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_buffer_size_accepts_leading_blanks { |ctx|
  let root = test.temp_dir(ctx, name: "sort-buffer-size-blanks")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"b\na\n")?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-S", " 5K", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == "a\nb\n"
}

test test_sort_batched_merge_progresses_under_small_descriptor_limit { |ctx|
  guard p"/bin/sh".exists() else { test.skip("requires /bin/sh"); return }
  let root = test.temp_dir(ctx, name: "sort-batch-descriptors")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  let third = fp"{root}/third"
  first.write("a\n")
  second.write("b\n")
  third.write("c\n")
  let status = process.run(process.command_argv(p"/bin/sh",
    ["sh", "-c", "exec 3<&- 4<&- 5<&- 6<&-; ulimit -n 7 && exec \"$@\"", "sort-limit", ctx.xsh_bin, "--", script,
      "--batch-size=2", "-m", first, second, third],
    root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert status.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == "a\nb\nc\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_random_order_is_seeded_by_the_random_source { |ctx|
  let root = test.temp_dir(ctx, name: "sort-random-source")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"b\na\nc\nd\n")?
  let source = test.temp_file(ctx, name: "source", contents: b"0123456789abcdef")?
  let short = test.temp_file(ctx, name: "short", contents: b"0123456789abcde")?
  let first = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-R", f"--random-source={source}", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert first.exit_code()? == 0, stderr.read_text()?
  let first_out = stdout.read_text()?
  let second = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-R", f"--random-source={source}", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert second.exit_code()? == 0
  assert stdout.read_text()? == first_out
  assert first_out.lines().len() == 4

  let too_short = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-R", f"--random-source={short}", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert too_short.exit_code()? == 2
  assert stderr.read_text()? == f"sort: '{short}': end of file\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_random_option_conflicts_match_gnu { |ctx|
  let root = test.temp_dir(ctx, name: "sort-random-conflicts")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let cases = [["-nR"], ["--sort=random", "-n"], ["-dfgiMnR"]]
  let letters = ["-nR", "-nR", "-dfgMnR"]
  for index in range(cases.len()) {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @cases[index]], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 2
    assert stderr.read_text()? == f"sort: options '{letters[index]}' are incompatible\n"
    assert stdout.read_bytes()?.is_empty()
  }
}

test test_sort_buffer_size_spills_sorted_runs { |ctx|
  let root = test.temp_dir(ctx, name: "sort-buffer-spill")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let payload = text.padding(200, "x")
  let expected_lines = collect {
    for index in range(400) { yield f"{index:04} {payload}" }
  }
  let input_lines = collect {
    for index in range(400) { yield expected_lines[399 - index] }
  }
  let input = bytes.from_text(input_lines.join("\n") + "\n")
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-S", "1K", "-T", root], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == bytes.from_text(expected_lines.join("\n") + "\n")
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_sigint_removes_external_runs { |ctx|
  let root = test.temp_dir(ctx, name: "sort-buffer-spill-sigint")?
  let input = fp"{root}/input"
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let payload = text.padding(200, "x")
  let lines = collect {
    for index in range(30000) { yield f"{index:05} {payload}" }
  }
  input.write_lines(lines)

  let child = spawn run @(["/bin/sh", "-c", "error_file=$1; shift; exec \"$@\" 2>\"$error_file\"", "sort-test",
    stderr.display(), ctx.xsh_bin.display(), "--", script.display(), "-S1", "-T", root.display(),
    "-o", stdout.display(), input.display()]) ?
  var saw_run = false
  for _ in range(500) {
    if fs.files(root, hidden: true)? |> any .name.starts_with("run-") {
      saw_run = true
      break
    }
    time.sleep(10ms)
  }
  assert saw_run, "sort did not write its first spill run"
  process.kill(child.pid, signal: "INT")
  assert (wait child?).shell_code()? == 130
  assert stderr.read_text()?.is_empty(), "SIGINT emitted a cleanup diagnostic"
  assert ! (fs.files(root, hidden: true)? |> any .name.starts_with("run-")), "SIGINT left spill files behind"
}

test test_sort_buffer_size_requires_temporary_directory_when_spilling { |ctx|
  let root = test.temp_dir(ctx, name: "sort-buffer-spill-error")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let payload = text.padding(200, "x")
  let input_lines = collect {
    for index in range(400) { yield f"{399 - index:04} {payload}" }
  }
  let input = bytes.from_text(input_lines.join("\n") + "\n")
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-S1K", "-T", fp"{root}/missing"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 2
  assert "cannot create temporary file" in stderr.read_text()?
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_merge_batch_size_merges_multiple_passes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-merge-batches")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let inputs = ["a\ng\n", "b\nh\n", "c\ni\n", "d\nj\n", "e\nk\n", "f\nl\n"]
  let paths = collect {
    for index in range(inputs.len()) {
      let input_path = fp"{root}/input{index}"
      input_path.write(inputs[index])
      yield input_path.display()
    }
  }
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "--batch-size=2", @paths], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\nb\nc\nd\ne\nf\ng\nh\ni\nj\nk\nl\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_separator_null_and_invalid_character_counts { |ctx|
  let root = test.temp_dir(ctx, name: "sort-separator")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"a\0z\nb\0a\n"
  let null_separator = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-k2", "-t", "\\0"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert null_separator.exit_code()? == 0
  assert stdout.read_bytes()? == b"b\0a\na\0z\n"
  assert stderr.read_bytes()?.is_empty()

  let multiple_keys = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-k1,1", "-k3,3", "-t", "\\0"], root,
    {LC_ALL: "C"}, b"z\0a\0b\nz\0b\0a\na\0z\0z\n", stdout, stderr))?
  assert multiple_keys.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\0z\0z\nz\0b\0a\nz\0a\0b\n"
  assert stderr.read_bytes()?.is_empty()

  let attached_equals = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-t=", "-k2"], root,
    {LC_ALL: "C"}, b"a=b=c\nb=a=d\n", stdout, stderr))?
  assert attached_equals.exit_code()? == 0
  assert stdout.read_bytes()? == b"b=a=d\na=b=c\n"
  assert stderr.read_bytes()?.is_empty()

  for separator in ["==", "=a"] {
    let invalid = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-t", separator, "-k2"], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert invalid.exit_code()? == 2
    let expected = if separator == "==" { "sort: multi-character tab '=='\n" } else { "sort: multi-character tab '=a'\n" }
    assert stderr.read_text()? == expected
    assert stdout.read_bytes()?.is_empty()
  }
}

test test_sort_field_separator_is_the_long_form_of_t { |ctx|
  let root = test.temp_dir(ctx, name: "sort-field-separator")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"b:2\na:1\nc:3\n"
  for args in [["--field-separator=:", "-k2"], ["--field-separator", ":", "-k2"], ["-t:", "--field-separator=:", "-k2"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root,
      {LC_ALL: "C"}, input, stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == b"a:1\nb:2\nc:3\n"
    assert stderr.read_bytes()?.is_empty()
  }

  let null_separator = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--field-separator=\\0", "-k2"], root,
    {LC_ALL: "C"}, b"a\0z\nb\0a\n", stdout, stderr))?
  assert null_separator.exit_code()? == 0
  assert stdout.read_bytes()? == b"b\0a\na\0z\n"

  for case in [
    {args: ["--field-separator="], message: "sort: empty tab\n"},
    {args: ["-t:", "--field-separator=,"], message: "sort: incompatible tabs\n"},
  ] {
    let invalid = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert invalid.exit_code()? == 2
    assert stderr.read_text()? == case.message, case.message
    assert stdout.read_bytes()?.is_empty()
  }
}

test test_sort_parallel_is_validated_and_does_not_change_output { |ctx|
  let root = test.temp_dir(ctx, name: "sort-parallel")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"b\na\n"
  for value in ["1", "+2", " 3", "\t4", "4096"] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, f"--parallel={value}"], root,
      {LC_ALL: "C"}, input, stdout, stderr))?
    assert result.exit_code()? == 0, value
    assert stdout.read_bytes()? == b"a\nb\n", value
    assert stderr.read_bytes()?.is_empty()
  }

  let separate = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--parallel", "2"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert separate.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\nb\n"

  for case in [
    ["0", "sort: number in parallel must be nonzero\n"],
    ["+0", "sort: number in parallel must be nonzero\n"],
    ["NaN", "sort: invalid --parallel argument 'NaN'\n"],
    ["-1", "sort: invalid --parallel argument '-1'\n"],
    ["", "sort: invalid --parallel argument ''\n"],
    ["+", "sort: invalid --parallel argument '+'\n"],
    ["1x", "sort: invalid suffix in --parallel argument '1x'\n"],
    ["2 ", "sort: invalid suffix in --parallel argument '2 '\n"],
  ] {
    let invalid = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, f"--parallel={case[0]}"], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert invalid.exit_code()? == 2, case[0]
    assert stderr.read_text()? == case[1], case[0]
    assert stdout.read_bytes()?.is_empty()
  }

  let later_invalid = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--parallel=2", "--parallel=x"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert later_invalid.exit_code()? == 2
  assert stderr.read_text()? == "sort: invalid --parallel argument 'x'\n"
}

test test_sort_key_option_suffixes_and_blank_boundaries { |ctx|
  let root = test.temp_dir(ctx, name: "sort-key-options")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let numeric_input = b"aa 3 cc\ndd 1 ff\ngg 2 cc\n"
  for args in [["-k", "2,2n"], ["-k", "2n,2"], ["-k", "2,2", "-n"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root,
      {LC_ALL: "C"}, numeric_input, stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == b"dd 1 ff\ngg 2 cc\naa 3 cc\n"
    assert stderr.read_bytes()?.is_empty()
  }

  let blank_start_input = b"aa   3 cc\ndd  1 ff\ngg         2 cc\n"
  for args in [["-k", "2b,2"], ["-k", "2,2", "-b"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root,
      {LC_ALL: "C"}, blank_start_input, stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == b"dd  1 ff\ngg         2 cc\naa   3 cc\n"
    assert stderr.read_bytes()?.is_empty()
  }

  let blank_end = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-k", "1,2.1b", "-s"], root,
    {LC_ALL: "C"}, b"a  b\na b\na   b\n", stdout, stderr))?
  assert blank_end.exit_code()? == 0
  assert stdout.read_bytes()? == b"a   b\na  b\na b\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_key_spec_rejects_invalid_numbers_and_characters { |ctx|
  let root = test.temp_dir(ctx, name: "sort-key-invalid")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let cases = [
    ["1.", "invalid number after '.': invalid count at start of ''"],
    ["1.1x", "stray character in field spec: invalid field specification '1.1x'"],
    ["0.1", "field number is zero: invalid field specification '0.1'"],
    ["1.0", "character offset is zero: invalid field specification '1.0'"],
    ["0", "field number is zero: invalid field specification '0'"],
    ["2.,3", "invalid number after '.': invalid count at start of ',3'"],
    ["2,", "invalid number after ',': invalid count at start of ''"],
    ["1.1,-k0", "invalid number after ',': invalid count at start of '-k0'"],
  ]
  for case in cases {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-k", case[0]], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 2
    assert stderr.read_text()? == f"sort: {case[1]}\n"
    assert stdout.read_bytes()?.is_empty()
  }
}

test test_sort_merge_reports_stdout_write_failure { |ctx|
  guard p"/dev/full".exists() else { test.skip("requires /dev/full"); return }
  let root = test.temp_dir(ctx, name: "sort-merge-write-failure")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  first.write("a\n")
  second.write("b\n")
  let status = process.run(process.command_argv(p"/bin/sh",
    ["sh", "-c", "exec \"$@\" > /dev/full", "sort-full", ctx.xsh_bin, "--", script, "-m", first, second],
    root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert status.exit_code()? == 2, stderr.read_text()?
  assert stderr.read_text()? == "sort: fflush failed: 'standard output': No space left on device\nsort: write error\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_general_numeric_hexadecimal_values { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-hex")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"0x123\n0x0\n0x2p10\n0x9p-10\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-g"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"0x0\n0x9p-10\n0x123\n0x2p10\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_general_numeric_mode_aliases_and_conflict { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-mode")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for mode in ["--sort=g", "--sort=general", "--sort=general-numeric", "--sort=general-numeri"] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, mode], root,
      {LC_ALL: "C"}, b"1e2\n2\n", stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == b"2\n1e2\n"
    assert stderr.read_bytes()?.is_empty()
  }

  let conflict = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-ng"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert conflict.exit_code()? == 2
  assert stderr.read_text()? == "sort: options '-gn' are incompatible\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_general_numeric_unique_compares_values { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-unique")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-gu"], root,
    {LC_ALL: "C"}, b"1.0\n1\n1e0\n2\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"1.0\n2\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_uses_decimal_values_and_prefixes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-decimal")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"8.013\n1.444\n1.58590\n-8.90880\n1.040000000\n-.05\n10x\n2x\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"-8.90880\n-.05\n1.040000000\n1.444\n1.58590\n2x\n8.013\n10x\n"
  assert stderr.read_bytes()?.is_empty()

  let fields = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-t", "|", "-k2,2n"], root, {LC_ALL: "C"},
    b"z|2\na|2x\nb|999999999999999999\nc|1000000000000000000\nd|01\n", stdout, stderr))?
  assert fields.exit_code()? == 0
  assert stdout.read_bytes()? == b"d|01\na|2x\nz|2\nb|999999999999999999\nc|1000000000000000000\n"
  assert stderr.read_bytes()?.is_empty()

  let debug = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--debug", "-n"], root,
    {LC_ALL: "C"}, b"  2x\n  1x\n", stdout, stderr))?
  assert debug.exit_code()? == 0
  assert stdout.read_bytes()? == b"  1x\n  _\n____\n  2x\n  _\n____\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_integer_prefix_ties_and_reverse { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-integer-prefix")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"2,z\n01,z\n1,a\n10,x\n1,b\n"
  for args in [["-n"], ["-n", "-r"], ["-n", "-s"], ["-n", "-u"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root, {LC_ALL: "C"}, input, stdout, stderr))?
    assert result.exit_code()? == 0
    let expected = if args == ["-n"] { b"01,z\n1,a\n1,b\n2,z\n10,x\n" } else if args == ["-n", "-r"] {
      b"10,x\n2,z\n1,b\n1,a\n01,z\n"
    } else { b"01,z\n1,a\n1,b\n2,z\n10,x\n" }
    if args == ["-n", "-u"] { assert stdout.read_bytes()? == b"01,z\n2,z\n10,x\n" } else {
      assert stdout.read_bytes()? == expected
    }
    assert stderr.read_bytes()?.is_empty()
  }
  let keyed = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-t,", "-k2,2n", "-r"], root,
    {LC_ALL: "C"}, b"b,01\na,1\nc,2\nd,10\n", stdout, stderr))?
  assert keyed.exit_code()? == 0
  assert stdout.read_bytes()? == b"d,10\nc,2\nb,01\na,1\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_key_with_grouping_locale { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-grouped-key")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for case in [
    {input: b"b:01\na:1\nc:20\nd:2x\n", expected: b"a:1\nb:01\nd:2x\nc:20\n"},
    {input: b"b:1,234\na:12\nc:2\n", expected: b"c:2\na:12\nb:1,234\n"},
    {input: b"b:1.9\na:1.10\nc:2\n", expected: b"a:1.10\nb:1.9\nc:2\n"},
  ] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-t:", "-k2,2n"], root,
      {LC_ALL: "en_US.UTF-8"}, case.input, stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == case.expected
    assert stderr.read_bytes()?.is_empty()
  }
}

test test_sort_numeric_preserves_decimal_precision_and_uniqueness { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-precision")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let precise = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n"], root,
    {LC_ALL: "C"}, b"1.0000000000000000002\n1.0000000000000000001\n", stdout, stderr))?
  assert precise.exit_code()? == 0
  assert stdout.read_bytes()? == b"1.0000000000000000001\n1.0000000000000000002\n"
  assert stderr.read_bytes()?.is_empty()

  let unique = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-nu"], root,
    {LC_ALL: "C"}, b"1e0\n1.0\n1\n", stdout, stderr))?
  assert unique.exit_code()? == 0
  assert stdout.read_bytes()? == b"1e0\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_unique_debug_annotates_only_the_numeric_key { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-unique-debug")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-nu", "--debug"], root,
    {LC_ALL: "C"}, b"4\n2\n4\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"2\n_\n4\n_\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_unique_keeps_first_equal_line_when_reversed { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-unique-first")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"1\n00000001\n576,446.890\n576,446.88800000\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-nur"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"576,446.890\n1\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_key_character_offset { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-key-offset")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-k1.2"], root,
    {LC_ALL: "C"}, b"19\n21\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"21\n19\n"
  assert stderr.read_bytes()?.is_empty()

  let reverse_key = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-k1r"], root,
    {LC_ALL: "C"}, b"19\n21\n3\n", stdout, stderr))?
  assert reverse_key.exit_code()? == 0
  assert stdout.read_bytes()? == b"3\n21\n19\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_numeric_key_offsets_match_gnu_in_utf8_locale { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-key-utf8-locale-offset")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for args in [["-n", "-k1.2"], ["-n", "-k1.2,1.3"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin.display(), "--", script.display()].extend(args), root,
      {LC_ALL: "C.UTF-8"}, bytes.from_text("é10\né2\n"), stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == bytes.from_text("é10\né2\n")
    assert stderr.read_bytes()?.is_empty()
  }
}

test test_sort_numeric_key_offset_can_start_inside_utf8 { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-key-utf8-offset")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-k1.2"], root,
    {LC_ALL: "C"}, b"é2\na1\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"é2\na1\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_human_numeric_units_and_aliases { |ctx|
  let root = test.temp_dir(ctx, name: "sort-human-numeric")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"1G\n1000M\n999K\n1K\n1\n"
  for option in ["-h", "--human-numeric-sort", "--sort=human-numeric", "--sort=human-numeri", "--sort=human", "--sort=h"] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, option], root,
      {LC_ALL: "C"}, input, stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == b"1\n1K\n999K\n1000M\n1G\n"
    assert stderr.read_bytes()?.is_empty()
  }
}

test test_sort_human_numeric_unique_and_stable_zeros { |ctx|
  let root = test.temp_dir(ctx, name: "sort-human-numeric-zero")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let stable_input = b"0M\n0K\n-0K\n-P\n-0M\n"
  let stable = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-hs"], root,
    {LC_ALL: "C"}, stable_input, stdout, stderr))?
  assert stable.exit_code()? == 0
  assert stdout.read_bytes()? == stable_input
  assert stderr.read_bytes()?.is_empty()

  let unique = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-hu"], root,
    {LC_ALL: "C"}, b"0M\n0K\n-P\n1K\n", stdout, stderr))?
  assert unique.exit_code()? == 0
  assert stdout.read_bytes()? == b"0M\n1K\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_human_numeric_option_conflicts { |ctx|
  let root = test.temp_dir(ctx, name: "sort-human-numeric-conflicts")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for pair in [["-hn", "-hn"], ["-hg", "-gh"], ["-hd", "-dh"], ["-hi", "-hi"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, pair[0]], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 2
    assert stderr.read_text()? == f"sort: options '{pair[1]}' are incompatible\n"
    assert stdout.read_bytes()?.is_empty()
  }
}

test test_sort_stable_preserves_equal_primary_keys { |ctx|
  let root = test.temp_dir(ctx, name: "sort-stable-tie")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let numeric = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-ns"], root,
    {LC_ALL: "C"}, b"1\n01\n", stdout, stderr))?
  assert numeric.exit_code()? == 0
  assert stdout.read_bytes()? == b"1\n01\n"
  assert stderr.read_bytes()?.is_empty()

  let folded = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-fs"], root,
    {LC_ALL: "C"}, b"a\nA\n", stdout, stderr))?
  assert folded.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\nA\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_version_order_and_stability { |ctx|
  let root = test.temp_dir(ctx, name: "sort-version-order")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"0.1\n0.02\n0.2\n0.002\n0.3\n"
  let sorted = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-V"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert sorted.exit_code()? == 0
  assert stdout.read_bytes()? == b"0.1\n0.002\n0.02\n0.2\n0.3\n"
  assert stderr.read_bytes()?.is_empty()

  let mode = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--sort=version"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert mode.exit_code()? == 0
  assert stdout.read_bytes()? == b"0.1\n0.002\n0.02\n0.2\n0.3\n"
  assert stderr.read_bytes()?.is_empty()

  let stable = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-V", "--stable"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert stable.exit_code()? == 0
  assert stdout.read_bytes()? == input
  assert stderr.read_bytes()?.is_empty()

  let leading_dots = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-V"], root,
    {LC_ALL: "C"}, b".\n..\n.a\na\n0\n", stdout, stderr))?
  assert leading_dots.exit_code()? == 0
  assert stdout.read_bytes()? == b".\n..\n.a\n0\na\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_debug_annotates_ordering_keys { |ctx|
  let root = test.temp_dir(ctx, name: "sort-debug-keys")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let plain = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--debug"], root,
    {LC_ALL: "C"}, b"b\na\n", stdout, stderr))?
  assert plain.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\n_\nb\n_\n"
  assert stderr.read_bytes()?.is_empty()

  let folded = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-f", "--debug"], root,
    {LC_ALL: "C"}, b"a\nA\n", stdout, stderr))?
  assert folded.exit_code()? == 0
  assert stdout.read_bytes()? == b"A\n_\n_\na\n_\n_\n"
  assert stderr.read_bytes()?.is_empty()

  let version = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-V", "--debug"], root,
    {LC_ALL: "C"}, b"\n\t\t\t1.12.4\n", stdout, stderr))?
  assert version.exit_code()? == 0
  assert stdout.read_bytes()? == b"\n^ no match for key\n^ no match for key\n>>>1.12.4\n_________\n_________\n"
  assert stderr.read_bytes()?.is_empty()

  let unicode = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-k2,2", "--debug"], root,
    {LC_ALL: "C"}, b"é x\n", stdout, stderr))?
  assert unicode.exit_code()? == 0
  assert stdout.read_bytes()? == b"é x\n  __\n____\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_checks_all_input_paths_before_opening_fifo { |ctx|
  let root = test.temp_dir(ctx, name: "sort-input-check")?
  let fifo = fp"{root}/FIFO"
  let missing = fp"{root}/missing"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  fs.mkfifo(fifo, mode: 0o600)
  let plan = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin, fp"{ctx.core_dir}/sort.xsh", fifo, missing],
    root,
    {LC_ALL: "C"},
    b"",
    stdout,
    stderr,
    timeout: 2s,
  )
  let status = process.run(plan)?

  assert status.exited_with(2), stderr.read_text()?
  assert stderr.read_text()? == f"sort: cannot read: {missing}: No such file or directory\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_check_reports_first_disorder_and_silent_mode { |ctx|
  let root = test.temp_dir(ctx, name: "sort-check")?
  let input = test.temp_file(ctx, name: "input", contents: b"1\n3\n2\n0\n")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let failed = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--check=diagnose-first", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert failed.exit_code()? == 1
  assert stderr.read_text()? == f"sort: {input}:3: disorder: 2\n"
  assert stdout.read_bytes()?.is_empty()

  let quiet_out = fp"{root}/quiet-stdout"
  let quiet_err = fp"{root}/quiet-stderr"
  let quiet = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-C", input], root,
    {LC_ALL: "C"}, b"", quiet_out, quiet_err))?
  assert quiet.exit_code()? == 1
  assert quiet_err.read_bytes()?.is_empty()
  assert quiet_out.read_bytes()?.is_empty()

  let sorted_input = test.temp_file(ctx, name: "sorted-input", contents: b"1\n2\n3\n")?
  let sorted = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-c", sorted_input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert sorted.exit_code()? == 0
  assert stderr.read_bytes()?.is_empty()
  assert stdout.read_bytes()?.is_empty()

}

test test_sort_check_conflicting_modes_match_gnu { |ctx|
  let root = test.temp_dir(ctx, name: "sort-check-conflict")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-c", "-C"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 2
  assert stderr.read_text()? == "sort: options '-cC' are incompatible\n"
  assert stdout.read_bytes()?.is_empty()

  let long_check = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--check", "-C"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert long_check.exit_code()? == 2
  assert stderr.read_text()? == "sort: options '-cC' are incompatible\n"
}

test test_sort_bare_check_leaves_following_operand_as_input { |ctx|
  let root = test.temp_dir(ctx, name: "sort-bare-check")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"1\n3\n2\n")?
  let failed = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--check", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert failed.exit_code()? == 1
  assert stderr.read_text()? == f"sort: {input}:3: disorder: 2\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_reports_default_stdout_write_failure { |ctx|
  guard p"/dev/full".exists() else { test.skip("requires /dev/full"); return }
  let root = test.temp_dir(ctx, name: "sort-default-write-failure")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let status = process.run(process.command_argv(p"/bin/sh",
    ["sh", "-c", "exec \"$@\" > /dev/full", "sort-full", ctx.xsh_bin, "--", script],
    root, {LC_ALL: "C"}, b"hello\n", stdout, stderr))?
  assert status.exit_code()? == 2, stderr.read_text()?
  assert stderr.read_text()? == "sort: fflush failed: 'standard output': No space left on device\nsort: write error\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_debug_shows_every_tab_as_a_marker { |ctx|
  let root = test.temp_dir(ctx, name: "sort-debug-tabs")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"A\tchr10\n\tb\n")?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-s", "--debug", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == ">b\n__\nA>chr10\n_______\n"
}

test test_sort_debug_underline_ignores_nul_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-debug-nul")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"\0\ta\n")?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-s", "-k2b,2", "--debug", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == b"\0>a\n _\n"
}

test test_sort_blank_debug_annotations_skip_leading_blanks { |ctx|
  let root = test.temp_dir(ctx, name: "sort-blank-debug")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"  a\nb\n")?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-b", "--debug", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stderr.read_bytes()?.is_empty()
  assert stdout.read_text()? == "  a\n  _\n___\nb\n_\n_\n"
}

test test_sort_check_zero_terminated_records { |ctx|
  let root = test.temp_dir(ctx, name: "sort-check-zero")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let input = test.temp_file(ctx, name: "input", contents: b"1\x002\x000\x00")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let failed = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-z", "-c", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert failed.exit_code()? == 1
  assert stderr.read_bytes()? == bytes.from_text(f"sort: {input}:3: disorder: 0\0")
  assert stdout.read_bytes()?.is_empty()

  let sorted_input = test.temp_file(ctx, name: "sorted-input", contents: b"1\x002\x003\x00")?
  let sorted = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-z", "-c", sorted_input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert sorted.exit_code()? == 0
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_zero_terminated_output { |ctx|
  let root = test.temp_dir(ctx, name: "sort-zero-output")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let input = test.temp_file(ctx, name: "input", contents: b"b\x00a\x00")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-z", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\x00b\x00"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_keeps_unterminated_input_files_separate { |ctx|
  let root = test.temp_dir(ctx, name: "sort-input-boundaries")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let first = test.temp_file(ctx, name: "first", contents: b"a\nb")?
  let second = test.temp_file(ctx, name: "second", contents: b"b")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\nb\nb\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_ignores_leading_blanks_before_raw_tie_break { |ctx|
  let root = test.temp_dir(ctx, name: "sort-leading-blanks")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let input = test.temp_file(ctx, name: "input", contents: b" z\na\nx\n x\n")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-b", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"a\n x\nx\n z\n"
  assert stderr.read_bytes()?.is_empty()

  let unsorted = test.temp_file(ctx, name: "unsorted", contents: b" z\na\n")?
  let checked = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-b", "-c", unsorted], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert checked.exit_code()? == 1
  assert stderr.read_text()? == f"sort: {unsorted}:2: disorder: a\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_version_option { |ctx|
  let root = test.temp_dir(ctx, name: "sort-version")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--version"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0
  assert "sort" in stdout.read_text()?
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_output_alias_and_duplicate_rules { |ctx|
  let root = test.temp_dir(ctx, name: "sort-output-options")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let input = test.temp_file(ctx, name: "input", contents: b"b\na\n")?
  let alias_output = fp"{root}/alias-output"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"

  let via_alias = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--output", alias_output, input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert via_alias.exit_code()? == 0
  assert stdout.read_bytes()?.is_empty()
  assert alias_output.read_bytes()? == b"a\nb\n"
  assert stderr.read_bytes()?.is_empty()

  let long_dash = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--output", "--dash-file", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert long_dash.exit_code()? == 0
  assert fp"{root}/--dash-file".read_bytes()? == b"a\nb\n"

  let short_dash = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-o", "--another-dash-file", input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert short_dash.exit_code()? == 0
  assert fp"{root}/--another-dash-file".read_bytes()? == b"a\nb\n"

  let same_output = fp"{root}/same-output"
  let repeated = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-o", same_output, "-o", same_output, input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert repeated.exit_code()? == 0
  assert same_output.read_bytes()? == b"a\nb\n"

  let first_output = fp"{root}/first-output"
  let second_output = fp"{root}/second-output"
  let conflicting = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-o", first_output, "-o", second_output, input], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert conflicting.exit_code()? == 2
  assert stderr.read_text()? == "sort: multiple output files specified\n"
}

test test_sort_reports_output_open_failure { |ctx|
  let root = test.temp_dir(ctx, name: "sort-output-open-error")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let output = fp"{root}/missing-directory/output"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-o", output], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 2
  assert stderr.read_text()? == f"sort: open failed: {output}: No such file or directory\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_compress_program_wraps_every_spilled_run { |ctx|
  guard p"/bin/sh".exists() else { test.skip("requires /bin/sh"); return }
  let root = test.temp_dir(ctx, name: "sort-compress-spill")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let calls = fp"{root}/calls"
  let temp = test.temp_dir(ctx, name: "sort-compress-spill-tmp")?
  let compressor = fp"{root}/compress"
  compressor.write(f"#!/bin/sh\necho \"$*\" >> {calls}\ncat\n", mode: 0o755)
  let numbers = collect { for n in range(1, 20001) { yield f"{20001 - n}" } }
  let input = test.temp_file(ctx, name: "input", contents: bytes.from_text(numbers.join("\n") + "\n"))?
  let expected = collect { for n in range(1, 20001) { yield f"{n}" } }
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-S", "10", "-T", temp,
      "--compress-program", compressor, input],
    root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == expected.join("\n") + "\n"
  assert stderr.read_bytes()?.is_empty()
  let log = calls.read_text()?
  assert "-d\n" in log, "spilled runs are read back through the decompress mode"
  assert log.lines().len() > 2, "each spilled run is written through the compress program"
}

test test_sort_compress_program_wraps_batched_merge_runs { |ctx|
  guard p"/bin/sh".exists() else { test.skip("requires /bin/sh"); return }
  let root = test.temp_dir(ctx, name: "sort-compress-merge")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let calls = fp"{root}/calls"
  let temp = test.temp_dir(ctx, name: "sort-compress-merge-tmp")?
  let compressor = fp"{root}/compress"
  compressor.write(f"#!/bin/sh\necho \"$*\" >> {calls}\ncat\n", mode: 0o755)
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  let third = fp"{root}/third"
  first.write("1\n4\n")
  second.write("2\n5\n")
  third.write("3\n6\n")
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-m", "--batch-size=2", "-T", temp,
      "--compress-program", compressor, first, second, third],
    root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == "1\n2\n3\n4\n5\n6\n"
  assert stderr.read_bytes()?.is_empty()
  assert "-d\n" in calls.read_text()?, "intermediate merge runs are read back through the decompress mode"
}

# origin: uutils test_sort::test_compress_fail
test test_sort_compress_program_missing_is_reported_and_sorting_continues { |ctx|
  let root = test.temp_dir(ctx, name: "sort-compress-missing")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let temp = test.temp_dir(ctx, name: "sort-compress-missing-tmp")?
  let numbers = collect { for n in range(1, 20001) { yield f"{20001 - n}" } }
  let input = test.temp_file(ctx, name: "input", contents: bytes.from_text(numbers.join("\n") + "\n"))?
  let expected = collect { for n in range(1, 20001) { yield f"{n}" } }
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-S", "10", "-T", temp,
      "--compress-program", "sort-no-such-compress-program", input],
    root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stderr.read_text()? == "sort: could not run compress program 'sort-no-such-compress-program': No such file or directory\n"
  assert stdout.read_text()? == expected.join("\n") + "\n"
}

test test_sort_compress_program_failure_stops_the_sort { |ctx|
  guard p"/bin/sh".exists() else { test.skip("requires /bin/sh"); return }
  let root = test.temp_dir(ctx, name: "sort-compress-failure")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let temp = test.temp_dir(ctx, name: "sort-compress-failure-tmp")?
  let compressor = fp"{root}/compress"
  compressor.write("#!/bin/sh\nexit 3\n", mode: 0o755)
  let numbers = collect { for n in range(1, 20001) { yield f"{20001 - n}" } }
  let input = test.temp_file(ctx, name: "input", contents: bytes.from_text(numbers.join("\n") + "\n"))?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-S", "10", "-T", temp,
      "--compress-program", compressor, input],
    root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 2
  assert stderr.read_text()?.ends_with("terminated abnormally\n")
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_legacy_plus_key_is_read_unless_posix2_forbids_it { |ctx|
  let root = test.temp_dir(ctx, name: "sort-legacy-key")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"1 c\n2 a\n3 b\n")?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "+1", "-2", input], root,
    {LC_ALL: "C", _POSIX2_VERSION: "200809"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == "2 a\n3 b\n1 c\n"
  assert stderr.read_bytes()?.is_empty()

  let withdrawn = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "+1", input], root,
    {LC_ALL: "C", _POSIX2_VERSION: "200112"}, b"", stdout, stderr))?
  assert withdrawn.exit_code()? == 2
  assert stderr.read_text()? == f"sort: cannot read: +1: No such file or directory\n"
}

test test_sort_legacy_plus_key_saturates_oversized_positions { |ctx|
  let root = test.temp_dir(ctx, name: "sort-legacy-saturate")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = test.temp_file(ctx, name: "input", contents: b"bb\naa\n")?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "+0.18446744073709551615R", input], root,
    {LC_ALL: "C", _POSIX2_VERSION: "200809"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == "aa\nbb\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_multi_character_tab_is_a_gnu_diagnostic { |ctx|
  let root = test.temp_dir(ctx, name: "sort-multi-character-tab")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for case in [
    {args: ["-t", "ab"], message: "sort: multi-character tab 'ab'\n"},
    {args: ["-tab"], message: "sort: multi-character tab 'ab'\n"},
    {args: ["--field-separator=ab"], message: "sort: multi-character tab 'ab'\n"},
    {args: ["--field-separator", "ab"], message: "sort: multi-character tab 'ab'\n"},
    {args: ["-t", "\\0x"], message: "sort: multi-character tab '\\\\0x'\n"},
    {args: ["-t", "\\\\0"], message: "sort: multi-character tab '\\\\\\\\0'\n"},
    {args: ["-t", "é"], message: "sort: multi-character tab '\\303\\251'\n"},
    {args: ["-t:", "-tab"], message: "sort: multi-character tab 'ab'\n"},
  ] {
    let invalid = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-k2", @case.args], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert invalid.exit_code()? == 2, case.message
    assert stderr.read_text()? == case.message, case.message
    assert stdout.read_bytes()?.is_empty()
  }
}

test test_sort_long_options_accept_unambiguous_prefixes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-long-prefixes")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"b:2\na:1\nc:3\n"
  for args in [["--field-sep=:", "-k2"], ["--field-sep", ":", "--ke=2,2"], ["--par=1", "--field-s=:", "--key=2"]] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @args], root,
      {LC_ALL: "C"}, input, stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == b"a:1\nb:2\nc:3\n"
    assert stderr.read_bytes()?.is_empty()
  }
}

test test_sort_help_prints_gnu_usage { |ctx|
  let root = test.temp_dir(ctx, name: "sort-help")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--he"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  let text = stdout.read_text()?
  assert text.starts_with("Usage: sort [OPTION]... [FILE]...\n")
  assert text.ends_with("or available locally via: info '(coreutils) sort invocation'\n")
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_unrecognized_long_option_is_a_gnu_usage_error { |ctx|
  let root = test.temp_dir(ctx, name: "sort-unrecognized")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--misspelled"], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 2
  assert stderr.read_text()? == "sort: unrecognized option '--misspelled'\nTry 'sort --help' for more information.\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_debug_general_numeric_key_consumes_only_number { |ctx|
  let root = test.temp_dir(ctx, name: "sort-debug-general-key")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", fp"{ctx.core_dir}/sort.xsh", "-s", "-k2g", "--debug"], root,
    {LC_ALL: "C"}, b"a\t 1.2junk\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"a> 1.2junk\n   ___\n"
}

test test_sort_buffer_size_and_file_list_diagnostics { |ctx|
  let root = test.temp_dir(ctx, name: "sort-operand-diagnostics")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for case in [
    {args: ["-S", "asd"], message: "invalid -S argument 'asd'"},
    {args: ["-S", "100f"], message: "invalid suffix in -S argument '100f'"},
    {args: ["-S", "340282366920938463463374607431768211455%"], message: "invalid suffix in -S argument '340282366920938463463374607431768211455%'"},
    {args: ["-S", "1Y"], message: "-S argument '1Y' too large"},
    {args: ["--files0-from", "."], message: "cannot read file names from '.'"},
  ] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args], root,
      {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 2
    assert stderr.read_text()? == f"sort: {case.message}\n"
    assert stdout.read_bytes()?.is_empty()
  }
}

test test_sort_merge_reports_large_stdout_write_failure { |ctx|
  guard p"/dev/full".exists() else { test.skip("requires /dev/full"); return }
  let root = test.temp_dir(ctx, name: "sort-large-merge-write-failure")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let input = fp"{root}/input"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  input.write(text.padding(10000, "000000\n"))
  let result = process.run(process.command_argv(p"/bin/sh",
    ["sh", "-c", "exec \"$@\" > /dev/full", "sort-full", ctx.xsh_bin, "--", script, "-m", input],
    root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 2, stderr.read_text()?
  assert stderr.read_text()? == "sort: write failed: 'standard output': No space left on device\nsort: write error\n"
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_general_numeric_rounds_to_native_precision { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-native-precision")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"3.000000000000000000000000000000000000000000000000000000000000000004\n3\n"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", fp"{ctx.core_dir}/sort.xsh", "-gs"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == input
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_general_numeric_overflow_equals_infinity { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-native-range")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", fp"{ctx.core_dir}/sort.xsh", "-gu"], root,
    {LC_ALL: "C"}, b"1e6000\ninf\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"1e6000\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_general_numeric_prepares_spilled_and_merge_keys { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-native-runs")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/sort.xsh"
  let first = fp"{root}/first"
  let second = fp"{root}/second"
  let finite = "a 1.000000000000000000000000000000000000000000000000000000000000000004"
  first.write(f"{finite}\nc inf\n")
  second.write("b 1\nd 1e6000\n")
  let merged = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", "-s", "-k2g", first, second], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert merged.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == f"{finite}\nb 1\nc inf\nd 1e6000\n"
  let input = bytes.from_text(text.padding(1000, f"{finite}\nb 1\nc inf\nd 1e6000\n"))
  let spilled = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-k2g", "-u", "-S1K", "-T", root], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert spilled.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_text()? == f"{finite}\nc inf\n"
}

test test_sort_general_numeric_c_locale_preserves_non_ascii_whitespace { |ctx|
  let root = test.temp_dir(ctx, name: "sort-general-c-whitespace")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", fp"{ctx.core_dir}/sort.xsh", "-gs"], root,
    {LC_ALL: "C"}, b"1\n 1\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b" 1\n1\n"
  assert stderr.read_bytes()?.is_empty()
}

test test_sort_locale_numeric_decimal_point_and_category_precedence { |ctx|
  let root = test.temp_dir(ctx, name: "sort-locale-decimal")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/sort.xsh"
  for mode in ["-gs", "-ns", "-hs"] {
    let comma = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, mode], root,
      {LC_ALL: "", LC_NUMERIC: "fr_FR.UTF-8", LANG: "C"}, b"1,9\n1,10\n", stdout, stderr))?
    assert comma.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == b"1,10\n1,9\n"
    let period = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, mode], root,
      {LC_ALL: "fr_FR.UTF-8", LC_NUMERIC: "C"}, b"1.9\n1.10\n", stdout, stderr))?
    assert period.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == b"1.9\n1.10\n"
  }
  let key_only = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-k1n"], root,
    {LC_ALL: "", LC_NUMERIC: "fr_FR.UTF-8", LANG: "C"}, b"-1,9\n-1,1\n", stdout, stderr))?
  assert key_only.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == b"-1,9\n-1,1\n"
}

test test_sort_locale_month_abbreviations { |ctx|
  let root = test.temp_dir(ctx, name: "sort-locale-months")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/sort.xsh"
  let hungarian = if system.uname()?.sysname == "Linux" { {locale: "hu_HU.UTF-8", input: "jún\njan\nfebr\n", expected: "jan\nfebr\njún\n"} } else { {locale: "hu_HU.UTF-8", input: "jún.\njan.\nfebr.\n", expected: "jan.\nfebr.\njún.\n"} }
  for case in [
    {locale: "fr_FR.UTF-8", input: "juin\nav   ril\nmars\n", expected: "av   ril\nmars\njuin\n"},
    hungarian,
    {locale: "ja_JP.UTF-8", input: "12月\n2月\n1月\n", expected: "1月\n2月\n12月\n"},
  ] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-M"], root,
      {LC_ALL: "", LC_TIME: case.locale, LC_NUMERIC: "C", LANG: "C"}, bytes.from_text(case.input), stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_text()? == case.expected
  }
}

test test_sort_human_numeric_plus_is_not_a_number { |ctx|
  let root = test.temp_dir(ctx, name: "sort-human-plus")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", fp"{ctx.core_dir}/sort.xsh", "-hs"], root,
    {LC_ALL: "C"}, b"1\n+1234\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"+1234\n1\n"
}

test test_sort_numeric_locale_grouping_uses_only_single_byte_separator { |ctx|
  let root = test.temp_dir(ctx, name: "sort-locale-grouping")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  for case in [
    {locale: "en_US.UTF-8", input: "12\n1,234\n", expected: "12\n1,234\n"},
    {locale: "fr_FR.UTF-8", input: "12\n1 234\n", expected: "1 234\n12\n"},
  ] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", fp"{ctx.core_dir}/sort.xsh", "-ns"], root,
      {LC_ALL: case.locale}, bytes.from_text(case.input), stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_text()? == case.expected
  }
}

test test_sort_key_fields_exclude_leading_blank_pseudo_field { |ctx|
  let root = test.temp_dir(ctx, name: "sort-leading-blank-fields")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", fp"{ctx.core_dir}/sort.xsh", "-s", "-k2g", "--debug"], root,
    {LC_ALL: "C"}, b"  a 2\n  z 1\n", stdout, stderr))?
  assert result.exit_code()? == 0
  assert stdout.read_bytes()? == b"  z 1\n    _\n  a 2\n    _\n"
}

test test_sort_debug_locale_uses_terminal_columns { |ctx|
  let root = test.temp_dir(ctx, name: "sort-debug-locale-columns")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/sort.xsh"
  for case in [
    {input: "1²\t2\n", expected: "1²>2\n   _\n"},
    {input: "界\t2\n", expected: "界>2\n   _\n"},
    {input: "á\t2\n", expected: "á>2\n  _\n"},
  ] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-s", "-k2g", "--debug"], root,
      {LC_ALL: "", LC_CTYPE: "fr_FR.UTF-8", LC_NUMERIC: "C", LANG: "C"}, bytes.from_text(case.input), stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_text()? == case.expected
  }
}

test test_sort_single_byte_locale_key_offset_counts_raw_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-single-byte-key-offset")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let separator = bytes.from_ints([160])?
  let input = bytes.concat([separator, b"2\n", separator, b"1\n"])
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-n", "-k1.2"], root,
    {LC_ALL: "sv_SE"}, input, stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == bytes.concat([separator, b"1\n", separator, b"2\n"])
}

test test_sort_invalid_utf8_stdin_and_zero_terminated_roundtrip { |ctx|
  let root = test.temp_dir(ctx, name: "sort-invalid-utf8-stdin")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let high = bytes.from_ints([160])?
  let first = bytes.concat([b"a", high, b"x"])
  let second = bytes.concat([b"z", high, b"x"])
  for case in [
    {args: [], input: bytes.concat([second, b"\n", first, b"\n"]), expected: bytes.concat([first, b"\n", second, b"\n"])},
    {args: ["-z"], input: bytes.concat([second, b"\0", first, b"\0"]), expected: bytes.concat([first, b"\0", second, b"\0"])},
  ] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin.display(), "--", script.display()].extend(case.args), root,
      {LC_ALL: "C"}, case.input, stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == case.expected
  }
}

test test_sort_stable_byte_order_distinguishes_invalid_and_valid_utf8 { |ctx|
  let root = test.temp_dir(ctx, name: "sort-byte-identity")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let invalid = bytes.from_ints([160])?
  let valid = bytes.from_ints([194, 160])?
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-s"], root,
    {LC_ALL: "C.UTF-8"}, bytes.concat([valid, b"\n", invalid, b"\n"]), stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == bytes.concat([invalid, b"\n", valid, b"\n"])
}

test test_sort_numeric_last_resort_compares_original_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-numeric-invalid-tie")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let invalid = bytes.from_ints([255])?
  let input = bytes.concat([b"1", invalid, b"\n1z\n"])
  for case in [
    {args: ["-n"], expected: bytes.concat([b"1z\n1", invalid, b"\n"])},
    {args: ["-nr"], expected: bytes.concat([b"1", invalid, b"\n1z\n"])},
  ] {
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin.display(), "--", script.display()].extend(case.args), root,
      {LC_ALL: "C"}, input, stdout, stderr))?
    assert result.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == case.expected
  }
}

test test_sort_check_reports_invalid_record_bytes_verbatim { |ctx|
  let root = test.temp_dir(ctx, name: "sort-check-invalid-record")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let high = bytes.from_ints([255, 10, 128, 10])?
  let source = fp"{root}/input"
  source.write(high)
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-c", "-s", source], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 1
  assert stderr.read_bytes()? == bytes.concat([
    bytes.from_text(f"sort: {source}:2: disorder: "),
    bytes.from_ints([128])?,
    b"\n",
  ])
  assert stdout.read_bytes()?.is_empty()
}

test test_sort_debug_preserves_invalid_record_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-debug-invalid-record")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let high = bytes.from_ints([255])?
  let input = bytes.concat([b"a\n", high, b"\n"])
  let result = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "--debug"], root,
    {LC_ALL: "C"}, input, stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == bytes.concat([b"a\n_\n", high, b"\n_\n"])
}

test test_sort_invalid_utf8_spill_and_merge_roundtrip { |ctx|
  let root = test.temp_dir(ctx, name: "sort-invalid-utf8-external")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let high = bytes.from_ints([160])?
  let tail = bytes.from_text(["x" for _ in range(128)].join(""))
  let first = bytes.concat([b"a", high, tail])
  let second = bytes.concat([b"z", high, tail])
  let input = collect {
    for _ in range(260) {
      yield @[second, b"\n", first, b"\n"]
    }
  }
  let expected = collect {
    for _ in range(260) { yield @[first, b"\n"] }
    for _ in range(260) { yield @[second, b"\n"] }
  }
  let source = fp"{root}/source"
  source.write(bytes.concat(input))
  let spilled = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-S", "1K", source], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert spilled.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == bytes.concat(expected)

  let left = fp"{root}/left"
  let right = fp"{root}/right"
  left.write(bytes.concat([first, b"\n", second, b"\n"]))
  let third = bytes.concat([b"b", high, tail])
  let fourth = bytes.concat([b"y", high, tail])
  right.write(bytes.concat([third, b"\n", fourth, b"\n"]))
  let merged = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-m", left, right], root,
    {LC_ALL: "C"}, b"", stdout, stderr))?
  assert merged.exit_code()? == 0, stderr.read_text()?
  assert stdout.read_bytes()? == bytes.concat([first, b"\n", third, b"\n", fourth, b"\n", second, b"\n"])
}

test test_sort_integer_key_file_operands_match_general_rules { |ctx|
  let root = test.temp_dir(ctx, name: "sort-integer-key-file")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let cases = [
    {args: ["-n"], input: b"10\n-3\n2\n-3\n0\n", expected: b"-3\n-3\n0\n2\n10\n"},
    {args: ["-n"], input: b"3\n1", expected: b"1\n3\n"},
    {args: ["-n"], input: b"1000000000000000000\n5\n-100000000000000000\n", expected: b"-100000000000000000\n5\n1000000000000000000\n"},
    {args: ["-nr"], input: b"1,b\n2,a\n1,a\n", expected: b"2,a\n1,b\n1,a\n"},
    {args: ["-t", ",", "-k2,2n"], input: b"b,2\na,2\nc,-1\nd,10\n", expected: b"c,-1\na,2\nb,2\nd,10\n"},
    {args: ["-t", ",", "-k2,2n", "-r"], input: b"b,2\na,2\nc,-1\nd,10\n", expected: b"d,10\nb,2\na,2\nc,-1\n"},
    {args: ["-t", ",", "-k2,2n"], input: b"x,007\ny,5\nz,-0\n", expected: b"z,-0\ny,5\nx,007\n"},
    {args: ["-t", ",", "-k2,2n"], input: b"\"q\",3\nr,1\n", expected: b"r,1\n\"q\",3\n"},
    {args: ["-t", ",", "-k2,2n"], input: b"a,2\nb\nc,1\n", expected: b"b\nc,1\na,2\n"},
    {args: ["-t", ",", "-k2,2n"], input: b"a,2\n\nc,1\n", expected: b"\nc,1\na,2\n"},
    {args: ["-n"], input: b"2\r\n1\r\n", expected: b"1\r\n2\r\n"},
  ]
  for case in cases {
    let input = fp"{root}/input"
    input.write(case.input)
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args, f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == case.expected
    assert stderr.read_bytes()?.is_empty()
  }
}

test test_sort_key_columns_match_general_rules { |ctx|
  let root = test.temp_dir(ctx, name: "sort-key-columns")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let cases = [
    {args: ["-k2,2nr", "-k1,1"], input: b"b 3\na 3\nc -1\nd 2.5\ne\nf 10\ng 2.50\nh 2.5\n", expected: b"f 10\na 3\nb 3\nd 2.5\ng 2.50\nh 2.5\ne\nc -1\n"},
    {args: ["-s", "-k2,2n"], input: b"x 2\ny 1\nz 2\nw 1\nv 02\n", expected: b"y 1\nw 1\nx 2\nz 2\nv 02\n"},
    {args: ["-s", "-r", "-k2,2n"], input: b"x 2\ny 1\nz 2\nw 1\nv 02\n", expected: b"x 2\nz 2\nv 02\ny 1\nw 1\n"},
    {args: ["-r", "-k2,2n"], input: b"x 2\ny 1\nz 2\nw 1\nv 02\n", expected: b"z 2\nx 2\nv 02\ny 1\nw 1\n"},
    {args: ["-t:", "-k3,3", "-k1,1r"], input: b"b:1:z\na:2:y\nc:3\nd:4:z\ne:5:\n:6:y\n", expected: b"e:5:\nc:3\na:2:y\n:6:y\nd:4:z\nb:1:z\n"},
    {args: ["-t:", "-k2,3"], input: b"a:b:c:d\nx:b:a:z\ny:a:z\nz\n", expected: b"z\ny:a:z\nx:b:a:z\na:b:c:d\n"},
    {args: ["-t:", "-k3,2"], input: b"a:b:c\nb:a:z\n", expected: b"a:b:c\nb:a:z\n"},
    {args: ["-t:", "-k2"], input: b"a:y:1\nb:x:2\nc:x\nd\n", expected: b"d\nc:x\nb:x:2\na:y:1\n"},
    {args: ["-k2,2"], input: b"a  zz\nb y\nc   y\n d x\n", expected: b"c   y\na  zz\n d x\nb y\n"},
    {args: ["-k2,2b"], input: b"a  zz\nb y\nc   y\n d x\n", expected: b"c   y\na  zz\n d x\nb y\n"},
    {args: ["-k2b"], input: b"a  zz\nb y\nc   y\n d x\n", expected: b" d x\nb y\nc   y\na  zz\n"},
    {args: ["-b"], input: b"  b\na\n\tb\n c\n", expected: b"a\n\tb\n  b\n c\n"},
    {args: ["-k2"], input: b"a  zz\nb y\nc   y\n d x\n", expected: b"c   y\na  zz\n d x\nb y\n"},
    {args: ["-f", "-k1,1"], input: b"b\nA\na\nB\n_\n", expected: b"A\na\nB\nb\n_\n"},
    {args: ["-d", "-k1,1"], input: b"a-b\nab\na b\nA_c\n", expected: b"A_c\na b\na-b\nab\n"},
    {args: ["-i"], input: b"a\x01b\nab\nab\x02c\n", expected: b"a\x01b\nab\nab\x02c\n"},
    {args: ["-fr"], input: b"b\nA\na\nB\n_\n", expected: b"_\nb\nB\na\nA\n"},
    {args: ["-M"], input: b"Mar\nJAN\nfoo\n feb\nJan x\n", expected: b"foo\nJAN\nJan x\n feb\nMar\n"},
    {args: ["-k2,2M", "-r"], input: b"x Mar\ny JAN\nz foo\nw feb\n", expected: b"x Mar\nw feb\ny JAN\nz foo\n"},
    {args: ["-h"], input: b"1K\n1M\n2k\n999\n1G\n-1K\n", expected: b"-1K\n999\n1K\n2k\n1M\n1G\n"},
    {args: ["-V", "-r"], input: b"1.10\n1.9\n1.2.10\n1.2.9\n", expected: b"1.10\n1.9\n1.2.10\n1.2.9\n"},
    {args: ["-g"], input: b"1e2\n9\n-5\n0.5\nabc\n+3\n", expected: b"abc\n-5\n0.5\n+3\n9\n1e2\n"},
    {args: ["-u", "-k2,2n"], input: b"a 2\nb 1\nc 2.0\nd 1\ne 3\n", expected: b"b 1\na 2\ne 3\n"},
    {args: ["-k1.2,1.3"], input: b"xba\nyab\nzaa\nwb\n", expected: b"zaa\nyab\nwb\nxba\n"},
    {args: ["-k1.2n"], input: b"x5\nx10\nx-3\nx\n", expected: b"x-3\nx\nx5\nx10\n"},
    {args: ["-k2,2nr", "-k3,3n"], input: b"a 1 9\nb 1 3\nc 2 5\nd 1 3\ne 2\n", expected: b"e 2\nc 2 5\nb 1 3\nd 1 3\na 1 9\n"},
    {args: ["-k2,2n"], input: b"a 1,000\nb 999\nc 1000.5\n", expected: b"a 1,000\nb 999\nc 1000.5\n"},
    {args: ["-n", "-k2"], input: b"a 3\nb 20\nc 1\n", expected: b"c 1\na 3\nb 20\n"},
    {args: ["-k1,1"], input: b"\xff 1\na 2\n\xfe 3\n", expected: b"a 2\n\xfe 3\n\xff 1\n"},
    {args: ["-k2,2nr"], input: b"\xc3\xa9 1\nz 2\n\xc3\x89 3\n\xe6\x97\xa5 2\n", expected: b"\xc3\x89 3\nz 2\n\xe6\x97\xa5 2\n\xc3\xa9 1\n"},
    {args: ["-z", "-k2,2n"], input: b"a 3\0b 1\nc\0c 2\0", expected: b"b 1\nc\0c 2\0a 3\0"},
    {args: ["-k2,2n", "-k1,1"], input: b"b 0.0010\na 1e3\nc -0.5\nd 0\ne -0\nf -.5\ng .5\nh 5.\n", expected: b"c -0.5\nf -.5\nd 0\ne -0\nb 0.0010\ng .5\na 1e3\nh 5.\n"},
    {args: ["-u", "-k1,1", "-k2,2n"], input: b"a 2\nb 1\na 2.0\na 3\nb 1\nb 01\nc\n", expected: b"a 2\na 3\nb 1\nc\n"},
    {args: ["-u", "-s", "-k2,2nr"], input: b"x 2\ny 1\nz 2.0\nw 1\nv 3\n", expected: b"v 3\nx 2\ny 1\n"},
    {args: ["-u", "-t:", "-k2,2"], input: b"a:y:1\nb:x:2\nc:x:3\nd:y\ne\nf\n", expected: b"e\nb:x:2\na:y:1\n"},
    {args: ["-u", "-f", "-k1,1"], input: b"b\nB\na\nA\nb x\n", expected: b"a\nb\n"},
    {args: ["-u", "-r", "-k2,2b"], input: b"a  z\nb z\nc y\nd   y\n", expected: b"b z\nc y\na  z\nd   y\n"},
  ]
  for case in cases {
    let input = fp"{root}/input"
    input.write(case.input)
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args, f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == 0
    assert stdout.read_bytes()? == case.expected, case.args.join(" ")
    assert stderr.read_bytes()?.is_empty()
  }
}

test test_sort_check_reports_first_disorder_for_key_columns { |ctx|
  let root = test.temp_dir(ctx, name: "sort-check-columns")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = fp"{root}/input"
  let cases = [
    {args: ["-c"], input: b"a\nb\nb\nc\n", number: 0, line: b""},
    {args: ["-c"], input: b"a\nc\nb\nd\n", number: 3, line: b"b"},
    {args: ["-c"], input: b"a\nc\nb", number: 3, line: b"b"},
    {args: ["-c"], input: b"a\n\n", number: 2, line: b""},
    {args: ["-c"], input: b"a\r\nb\r\na\r\n", number: 3, line: b"a\r"},
    {args: ["-c"], input: b"a\n\xff\nb\n", number: 3, line: b"b"},
    {args: ["-c", "-r"], input: b"c\nb\na\n", number: 0, line: b""},
    {args: ["-c", "-r"], input: b"c\nb\nd\n", number: 3, line: b"d"},
    {args: ["-c", "-u"], input: b"a\nb\nb\nc\n", number: 3, line: b"b"},
    {args: ["-c", "-u", "-r"], input: b"c\nb\nb\n", number: 3, line: b"b"},
    {args: ["-c", "-u"], input: b"a\nb\nc\n", number: 0, line: b""},
    {args: ["-c", "-n"], input: b"-5\n0\n7\n10\n", number: 0, line: b""},
    {args: ["-c", "-n"], input: b"1\n2\n10\n9\n", number: 4, line: b"9"},
    {args: ["-c", "-n"], input: b"1\n1\n01\n", number: 3, line: b"01"},
    {args: ["-c", "-n", "-r"], input: b"5\n3\n", number: 0, line: b""},
    {args: ["-c", "-n", "-r"], input: b"3\n5\n", number: 2, line: b"5"},
    {args: ["-c", "-k2,2n", "-t,"], input: b"a,1\nb,1\n", number: 0, line: b""},
    {args: ["-c", "-k2,2n", "-t,"], input: b"b,1\na,1\n", number: 2, line: b"a,1"},
    {args: ["-c", "-k2,2n", "-t,"], input: b"x,-5\ny,3\nz,10\nw,2\n", number: 4, line: b"w,2"},
    {args: ["-c", "-k2,2n", "-t,"], input: b"x,3\ny,\nz,10\n", number: 2, line: b"y,"},
    {args: ["-c", "-k2,2", "-t,"], input: b"x,b\ny,a\n", number: 2, line: b"y,a"},
    {args: ["-c", "-k2,2", "-t,", "-r"], input: b"y,a\nx,b\n", number: 2, line: b"x,b"},
    {args: ["-c", "-k2,2", "-t,"], input: b"a,\xc3\xa9\nb,z\n", number: 2, line: b"b,z"},
    {args: ["-c", "-k2,2", "-t,"], input: b"a,b\nc\n", number: 2, line: b"c"},
    {args: ["-c", "-k2,2", "-t,"], input: b"a,\"y\nb,\"x\n", number: 2, line: b"b,\"x"},
  ]
  for position in range(cases.len()) {
    let case = cases[position]
    input.write(case.input)
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args, f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    let label = f"case {position}: {case.args.join(" ")}"
    assert stdout.read_bytes()?.is_empty(), label
    if case.number == 0 {
      assert result.exit_code()? == 0, label
      assert stderr.read_bytes()?.is_empty(), label
    } else {
      assert result.exit_code()? == 1, label
      assert stderr.read_bytes()? == bytes.concat([bytes.from_text(f"sort: {input}:{case.number}: disorder: "), case.line, b"\n"]), label
    }
  }

  input.write(b"b,1\na,1\n")
  let quiet_failure = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-C", "-k2,2n", "-t,", f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert quiet_failure.exit_code()? == 1
  assert stderr.read_bytes()?.is_empty()

  let rows = [f"{index:05}" for index in range(300)]
  var broken = rows
  broken[136] = "00000"
  broken[250] = "00001"
  input.write(bytes.from_text(broken.join("\n") + "\n"))
  let first_of_two = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-c", f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert first_of_two.exit_code()? == 1
  assert stderr.read_text()? == f"sort: {input}:137: disorder: 00000\n"
  let numbers = [f"{index * 3 - 100}" for index in range(300)]
  var out_of_order = numbers
  out_of_order[299] = "-100"
  input.write(bytes.from_text(out_of_order.join("\n") + "\n"))
  let last = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-c", "-n", f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert last.exit_code()? == 1
  assert stderr.read_text()? == f"sort: {input}:300: disorder: -100\n"
}

test test_sort_merge_keeps_ties_and_unsorted_inputs_in_merge_order { |ctx|
  let root = test.temp_dir(ctx, name: "sort-merge-columns")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let cases = [
    {args: ["-m"], files: [b"a\nc\ne\n", b"b\nd\n", b"a\nf\n"], expected: b"a\na\nb\nc\nd\ne\nf\n"},
    {args: ["-m"], files: [b"a\nc", b"b\nd"], expected: b"a\nb\nc\nd\n"},
    {args: ["-m"], files: [b"", b"b\n", b""], expected: b"b\n"},
    {args: ["-m"], files: [b"", b""], expected: b""},
    {args: ["-m"], files: [b"b\na\n", b"c\n"], expected: b"b\na\nc\n"},
    {args: ["-m"], files: [b"a\n\xff\n", b"b\n"], expected: b"a\nb\n\xff\n"},
    {args: ["-m", "-r"], files: [b"e\nc\na\n", b"f\nb\n"], expected: b"f\ne\nc\nb\na\n"},
    {args: ["-m", "-u"], files: [b"a\nb\nb\n", b"b\nc\n"], expected: b"a\nb\nc\n"},
    {args: ["-m", "-n"], files: [b"-5\n0\n7\n", b"-5\n3\n10\n"], expected: b"-5\n-5\n0\n3\n7\n10\n"},
    {args: ["-m", "-n"], files: [b"1\n01\n", b"1\n"], expected: b"1\n01\n1\n"},
    {args: ["-m", "-n", "-r"], files: [b"10\n3\n", b"7\n-1\n"], expected: b"10\n7\n3\n-1\n"},
    {args: ["-m", "-k2,2n", "-t,"], files: [b"a,1\nb,3\n", b"c,1\nd,2\n"], expected: b"a,1\nc,1\nd,2\nb,3\n"},
    {args: ["-m", "-k2,2n", "-t,", "-r"], files: [b"b,3\na,1\n", b"d,2\nc,1\n"], expected: b"b,3\nd,2\nc,1\na,1\n"},
    {args: ["-m", "-k2,2", "-t,"], files: [b"b,a\nc,b\n", b"a,a\nd,c\n"], expected: b"a,a\nb,a\nc,b\nd,c\n"},
    {args: ["-m", "-k2,2", "-t,"], files: [b"x,b\nw,a\n", b"y,a\n"], expected: b"y,a\nx,b\nw,a\n"},
    {args: ["-m", "-s", "-k2,2", "-t,"], files: [b"z,a\nb,b\n", b"a,a\nc,b\n"], expected: b"z,a\na,a\nb,b\nc,b\n"},
    {args: ["-m", "-s", "-k1,1"], files: [b"a 2\nb 1\n", b"a 1\nb 2\n"], expected: b"a 2\na 1\nb 1\nb 2\n"},
  ]
  for position in range(cases.len()) {
    let case = cases[position]
    let operands = collect {
      for index in range(case.files.len()) {
        let operand = fp"{root}/input-{index}"
        operand.write(case.files[index])
        yield f"{operand}"
      }
    }
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args, @operands], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    let label = f"case {position}: {case.args.join(" ")}"
    assert result.exit_code()? == 0, label
    assert stdout.read_bytes()? == case.expected, label
    assert stderr.read_bytes()?.is_empty(), label
  }
}

test test_sort_check_spans_report_the_first_disorder_across_span_boundaries { |ctx|
  let root = test.temp_dir(ctx, name: "sort-check-spans")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = fp"{root}/input"
  let pad = ["x" for _ in range(80)].join("")
  let kinds = [
    {args: ["-c"], rows: [f"\u{e9}-{index:06}-{pad}" for index in range(400)], smaller: "\u{e9}-000000"},
    {args: ["-c", "-r"], rows: [f"\u{e9}-{1000 - index:06}-{pad}" for index in range(400)], smaller: "\u{e9}-999999"},
    {args: ["-c", "-n"], rows: [f"{100000000000000000 + index * 7}" for index in range(1300)], smaller: "-5"},
    {args: ["-c", "-k2,2n", "-t,"], rows: [f"r,{1000 + index * 7},{pad}" for index in range(400)], smaller: "r,-5"},
    {args: ["-c", "-k2,2", "-t,"], rows: [f"r,{index:06}\u{e9},{pad}" for index in range(400)], smaller: "r,000000"},
  ]
  for kind in kinds {
    input.write(bytes.from_text(kind.rows.join("\n") + "\n"))
    let sorted = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @kind.args, f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    assert sorted.exit_code()? == 0, kind.args.join(" ")
    assert stderr.read_bytes()?.is_empty(), kind.args.join(" ")
    var total = 0
    var boundary = 0
    for index in range(kind.rows.len()) {
      total += kind.rows[index].byte_len() + 1
      if total > 16384 {
        boundary = index
        break
      }
    }
    assert boundary > 0 and boundary + 3 < kind.rows.len(), kind.args.join(" ")
    for position in [boundary - 1, boundary, boundary + 1, boundary + 2] {
      var rows = kind.rows
      rows[position] = kind.smaller
      input.write(bytes.from_text(rows.join("\n") + "\n"))
      let failed = process.run(process.command_argv(ctx.xsh_bin,
        [ctx.xsh_bin, "--", script, @kind.args, f"{input}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
      assert failed.exit_code()? == 1, f"{kind.args.join(" ")} {position}"
      assert stderr.read_text()? == f"sort: {input}:{position + 1}: disorder: {kind.smaller}\n", f"{kind.args.join(" ")} {position}"
      assert stdout.read_bytes()?.is_empty()
    }
  }
}

test test_sort_large_runs_merge_and_check_like_the_ordinary_routes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-large-runs")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let sorted_file = fp"{root}/sorted"
  let kinds = [
    {args: [], rows: [f"w{index:05}" for index in range(2000)], runs: [f"w{index:05}" for index in range(2000)]},
    {args: ["-r"], rows: [f"w{1999 - index:05}" for index in range(2000)], runs: [f"w{1999 - index:05}" for index in range(2000)]},
    {args: ["-n"], rows: [f"{index * 3 - 1000}" for index in range(2000)], runs: [f"{index * 3 - 1000}" for index in range(2000)]},
    {args: ["-t,", "-k2,2n"], rows: [f"r{index * 7 % 13},{index * 3 - 1000}" for index in range(2000)], runs: [f"r{index * 7 % 13},{index * 3 - 1000}" for index in range(2000)]},
    {args: ["-t,", "-k2,2"], rows: [f"r,{index:05}\u{e9}" for index in range(2000)], runs: [f"r,{index:05}\u{e9}" for index in range(2000)]},
    {args: ["-u"], rows: [f"w{index:05}" for index in range(1200)], runs: [f"w{index / 2:05}" for index in range(2400)]},
  ]
  for kind in kinds {
    for part in range(3) {
      let owned = [kind.runs[index] for index in range(kind.runs.len()) if index % 3 == part]
      fp"{root}/run-{part}".write(bytes.from_text(owned.join("\n") + "\n"))
    }
    let operands = [f"{root}/run-{part}" for part in range(3)]
    let merged = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-m", @kind.args, @operands], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    assert merged.exit_code()? == 0, kind.args.join(" ")
    assert stdout.read_bytes()? == bytes.from_text(kind.rows.join("\n") + "\n"), kind.args.join(" ")
    assert stderr.read_bytes()?.is_empty(), kind.args.join(" ")

    sorted_file.write(bytes.from_text(kind.rows.join("\n") + "\n"))
    let checked = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-c", @kind.args, f"{sorted_file}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    assert checked.exit_code()? == 0, kind.args.join(" ")
    assert stderr.read_bytes()?.is_empty(), kind.args.join(" ")

    var swapped = kind.rows
    swapped[1000] = kind.rows[1001]
    swapped[1001] = kind.rows[1000]
    sorted_file.write(bytes.from_text(swapped.join("\n") + "\n"))
    let failed = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, "-c", @kind.args, f"{sorted_file}"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    assert failed.exit_code()? == 1, kind.args.join(" ")
    assert stderr.read_text()? == f"sort: {sorted_file}:1002: disorder: {kind.rows[1000]}\n", kind.args.join(" ")
    assert stdout.read_bytes()?.is_empty(), kind.args.join(" ")
  }
}

test test_sort_bulk_helper_matches_the_ordinary_routes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-bulk-helper")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let helper = fp"{ctx.core_dir}/lib/sort_bulk.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let long_a = ["a" for _ in range(20000)].join("")
  let long_b = ["b" for _ in range(20000)].join("")
  let cases = [
    {args: ["-c"], files: [b""]},
    {args: ["-c"], files: [b"a\n"]},
    {args: ["-c"], files: [b"a"]},
    {args: ["-c"], files: [b"b\na"]},
    {args: ["-c"], files: [b"a\nb"]},
    {args: ["-c"], files: [b"\n\n"]},
    {args: ["-c"], files: [b"a\n\xff\n"]},
    {args: ["-c"], files: [b"b\r\na\r\n"]},
    {args: ["-C"], files: [b"b\na\n"]},
    {args: ["-c", "-u"], files: [b"a\na\n"]},
    {args: ["-c", "-u"], files: [b"a\nb\n"]},
    {args: ["-c", "-s"], files: [b"a\na\nb\n"]},
    {args: ["-c", "-s"], files: [b"b\na\n"]},
    {args: ["-c", "-s", "-u"], files: [b"a\na\n"]},
    {args: ["-c", "-r", "-u"], files: [b"b\nb\na\n"]},
    {args: ["-c", "-n"], files: [b"1\n01\n"]},
    {args: ["-c", "-n"], files: [b"2\n10\n9"]},
    {args: ["-c", "-n", "-u"], files: [b"1\n1\n"]},
    {args: ["-c", "-t,", "-k2,2n"], files: [b"b,1\na,1\n"]},
    {args: ["-c", "-t,", "-k2,2"], files: [b"a,b\nc\n"]},
    {args: ["-c", "-t,", "-k2,2", "-u"], files: [b"x,a\ny,a\n"]},
    {args: ["-c"], files: [bytes.from_text(f"{long_a}\n{long_b}\n")]},
    {args: ["-c"], files: [bytes.from_text(f"{long_b}\n{long_a}\n")]},
    {args: ["-m"], files: [b"", b""]},
    {args: ["-m"], files: [b"a", b""]},
    {args: ["-m"], files: [b"a\nc", b"b"]},
    {args: ["-m"], files: [b"b\na\n", b"c\n"]},
    {args: ["-m"], files: [b"a\n\xff\n", b"b\n"]},
    {args: ["-m", "-u"], files: [b"a\nb\n", b"a\nb\n"]},
    {args: ["-m", "-u", "-r"], files: [b"b\na\n", b"b\na\n"]},
    {args: ["-m", "-s"], files: [b"a\nb\n", b"a\n"]},
    {args: ["-m", "-n"], files: [b"3\n1\n", b"2\n"]},
    {args: ["-m", "-n"], files: [b"-1\n5\n", b"0\n7"]},
    {args: ["-m", "-t,", "-k2,2n"], files: [b"a,2\nb,1\n", b"c,1\n"]},
    {args: ["-m", "-t,", "-k2,2"], files: [b"a,b\nb,a\n", b"c,a\n"]},
    {args: ["-m", "-t,", "-k2,2"], files: [b"a,a\nb,b\n", b"c,a\n"]},
    {args: ["-m"], files: [bytes.from_text(f"{long_a}\n{long_b}\n"), bytes.from_text(f"{long_a}\n")]},
  ]
  let handled = collect {
    for position in range(cases.len()) {
      let case = cases[position]
      let operands = collect {
        for index in range(case.files.len()) {
          fp"{root}/input-{index}".write(case.files[index])
          yield f"input-{index}"
        }
      }
      let label = f"case {position}: {case.args.join(" ")}"
      let ordinary = process.run(process.command_argv(ctx.xsh_bin,
        [ctx.xsh_bin, "--", script, @case.args, @operands], root, {LC_ALL: "C"}, b"", stdout, stderr))?
      let expected = {code: ordinary.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?}
      let bulk = process.run(process.command_argv(ctx.xsh_bin,
        [ctx.xsh_bin, "--", helper, "sort", @case.args, @operands], root, {LC_ALL: "C"}, b"", stdout, stderr))?
      let code = bulk.exit_code()?
      if code != 99 {
        assert {code: code, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?} == expected, label
        yield position
      }
    }
  }
  assert handled == [0, 1, 2, 3, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 16, 18, 21, 22, 23, 24, 25, 28, 29, 30, 32, 35, 36]
}

test test_sort_large_check_and_merge_edges_keep_the_ordinary_results { |ctx|
  let root = test.temp_dir(ctx, name: "sort-large-edges")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let rows = [f"w{index:05}" for index in range(2000)].join("\n") + "\n"
  let doubled = [f"w{index / 2:05}" for index in range(4000)].join("\n") + "\n"
  let cases = [
    {args: ["-m"], files: [rows, "z\ny\n"], code: 0, stdout: rows + "z\ny\n", stderr: ""},
    {args: ["-m", "-u", "-s"], files: [doubled, rows], code: 0, stdout: rows, stderr: ""},
    {args: ["-c"], files: [rows + "a"], code: 1, stdout: "", stderr: "sort: input-0:2001: disorder: a\n"},
    {args: ["-c", "-s"], files: [doubled], code: 0, stdout: "", stderr: ""},
    {args: ["-c", "-u"], files: [doubled], code: 1, stdout: "", stderr: "sort: input-0:2: disorder: w00000\n"},
    {args: ["-c"], files: [""], code: 0, stdout: "", stderr: ""},
  ]
  for position in range(cases.len()) {
    let case = cases[position]
    let operands = collect {
      for index in range(case.files.len()) {
        fp"{root}/input-{index}".write(bytes.from_text(case.files[index]))
        yield f"input-{index}"
      }
    }
    let label = f"case {position}: {case.args.join(" ")}"
    let result = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args, @operands], root, {LC_ALL: "C"}, b"", stdout, stderr))?
    assert result.exit_code()? == case.code, label
    assert stdout.read_text()? == case.stdout, label
    assert stderr.read_text()? == case.stderr, label
  }

  fp"{root}/input-0".write(bytes.concat([bytes.from_text(rows), b"\xff\na\n"]))
  let invalid = process.run(process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin, "--", script, "-c", "input-0"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert invalid.exit_code()? == 1
  assert stderr.read_text()? == "sort: input-0:2002: disorder: a\n"
}

test test_sort_separated_key_fields_keep_undecodable_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "sort-undecodable-fields")?
  let script = fp"{ctx.core_dir}/sort.xsh"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let input = b"k\xff,2,x\n,e\xfe,,\n\xfe,1\nb,,z,\n"
  for case in [
    {args: ["-t,", "-k2,2", "-k1,1"], expected: b"b,,z,\n\xfe,1\nk\xff,2,x\n,e\xfe,,\n"},
    {args: ["-t,", "-k3,3", "-k2.1,2"], expected: b"\xfe,1\n,e\xfe,,\nk\xff,2,x\nb,,z,\n"},
  ] {
    let sorted = process.run(process.command_argv(ctx.xsh_bin,
      [ctx.xsh_bin, "--", script, @case.args], root, {LC_ALL: "C"}, input, stdout, stderr))?
    assert sorted.exit_code()? == 0, stderr.read_text()?
    assert stdout.read_bytes()? == case.expected
  }
}

test test_sort_help_says_text_order_is_bytewise_in_every_locale { |ctx|
  let root = test.temp_dir(ctx, name: "sort-help")?
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let script = fp"{ctx.core_dir}/sort.xsh"
  let result = process.run(process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, "--", script, "--help"], root, {LC_ALL: "C"}, b"", stdout, stderr))?
  assert result.exit_code()? == 0, stderr.read_text()?
  let text = stdout.read_text()?
  assert "Text comparisons use native byte values in every locale; LC_COLLATE does\nnot change the order. The locale's decimal point, thousands separator and\nmonth names still apply to numeric and month keys.\n" in text, text
  assert "affects sort order" not in text
}
