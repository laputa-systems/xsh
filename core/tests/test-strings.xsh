type Ran = {status: Int, stdout: Str, stderr: Str}

proc strings(ctx: TestContext, args: List[Str], input = b"", cwd: Path? = null) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "strings")?
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), fp"{ctx.core_dir}/strings.xsh".display(), "--"].extend(args), cwd ?? root, {LC_ALL: "C"}, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

test test_strings_min_len { |ctx|
  let input = test.temp_file(ctx, name: "strings.bin", contents: b"\0hello\0xy\0there\0")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/strings.xsh" -- -n 5 $input
  assert "hello" in output
  assert "there" in output
  assert ! ("xy" in output)
  for least in [["-2"], ["--bytes=2"], ["-a", "-n2"]] {
    assert strings(ctx, [@least, input.display()])?.stdout == "hello\nxy\nthere\n"
  }
}

test test_strings_shows_where_each_string_starts { |ctx|
  let data = b"abcd\0xabcd\x01\x80abcd\tef\n0123456789"
  assert strings(ctx, [], data)?.stdout == "abcd\nxabcd\nabcd\tef\n0123456789\n"
  assert strings(ctx, ["-t", "d"], data)?.stdout == "      0 abcd\n      5 xabcd\n     12 abcd\tef\n     20 0123456789\n"
  assert strings(ctx, ["-tx"], data)?.stdout == "      0 abcd\n      5 xabcd\n      c abcd\tef\n     14 0123456789\n"
  assert strings(ctx, ["-o", "-s", "|"], data)?.stdout == "      0 abcd|      5 xabcd|     14 abcd\tef|     24 0123456789|"
}

test test_strings_reads_each_file_and_reports_the_ones_it_cannot { |ctx|
  let root = test.temp_dir(ctx, name: "strings-files")?
  fp"{root}/a".write("first\n")
  fp"{root}/b".write("second\n")
  let named = strings(ctx, ["-f", "a", "missing", "b"], cwd: root)?
  assert named.stdout == "a: first\nb: second\n"
  assert named.stderr == "strings: missing: No such file or directory\n"
  assert named.status == 1
}

test test_strings_refuses_bad_options { |ctx|
  for args in [["-n", "0"], ["-n", "x"], ["-t", "q"], ["--bogus"]] {
    let result = strings(ctx, args)?
    assert result.status == 1 and result.stdout == "", args[0]
  }
}
