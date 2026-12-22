use support.requires

type Ran = {status: Int, stdout: Bytes, stderr: Str}

proc invoke(ctx: TestContext, args: List[Str], input = b"", sink: Path? = null, applet = "basenc") [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "basenc")?
  let out = sink ?? fp"{root}/out"
  let err = fp"{root}/err"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/{applet}.xsh".display()].extend(args)
  let status = process.run(process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C"}, input, out, err))?
  Ok({status: status.exit_code()?, stdout: if sink == null { out.read_bytes()? } else { b"" }, stderr: err.read_text()?})
}

test test_basenc_all_binary_encodings { |ctx|
  for kind in ["base64", "base64url", "base32", "base32hex", "base16", "base2msbf", "base2lsbf", "z85", "base58"] {
    let encoded = invoke(ctx, [f"--{kind}"], b"\0\xff\xfe\0")?
    assert encoded.status == 0, encoded.stderr
    let decoded = invoke(ctx, [f"--{kind}", "-d"], encoded.stdout)?
    assert decoded.status == 0, decoded.stderr
    assert decoded.stdout == b"\0\xff\xfe\0", kind
  }
}

test test_basenc_last_selector_and_garbage { |ctx|
  assert invoke(ctx, ["--base32", "--base16"], b"foo")?.stdout == b"666F6F\n"
  assert invoke(ctx, ["--base16", "-di"], b"66!6f6F")?.stdout == b"foo"
  let bad = invoke(ctx, ["--z85"], b"123")?
  assert bad.status == 1
  assert bad.stderr == "basenc: invalid input (length must be multiple of 4 characters)\n"
}

test test_basenc_decode_error_preserves_prefix { |ctx|
  let bad = invoke(ctx, ["--base32", "-d"], b"MZXW6===!")?
  assert bad.status == 1
  assert bad.stdout == b"foo"
  assert bad.stderr == "basenc: invalid input\n"
}

test test_basenc_z85_does_not_ignore_nul { |ctx|
  let invalid = "basenc: invalid input\n"
  let prefix = b"\x86O\xd2o"
  for sample in [
    {encoded: b"\0Hello", decoded: b""},
    {encoded: b"He\0llo", decoded: b""},
    {encoded: b"Hello\0", decoded: prefix},
    {encoded: b"Hello\0World", decoded: prefix},
    {encoded: b"HelloWo\0rld", decoded: prefix},
  ] {
    for args in [["--z85", "-d"], ["--z85", "-di"], ["--z85", "-d", "--ignore-garbage"]] {
      assert invoke(ctx, args, sample.encoded)? == {status: 1, stdout: sample.decoded, stderr: invalid}
    }
  }

  let good = invoke(ctx, ["--z85", "-di"], b"Hello\xff\t\nWorld")?
  assert good == {status: 0, stdout: b"\x86O\xd2o\xb5Y\xf7[", stderr: ""}
  assert invoke(ctx, ["--base64", "-di"], b"Z\0g==")? == {status: 0, stdout: b"f", stderr: ""}
  assert invoke(ctx, ["--base58", "-di"], b"11\x005R")? == {status: 0, stdout: b"\0\0\x01\0", stderr: ""}
}

test test_basenc_base16_reports_write_error { |ctx|
  guard p"/dev/full".exists() else { test.skip("/dev/full is not available"); return }
  let result = invoke(ctx, ["--base16"], b"Hello, World!", sink: p"/dev/full")?
  assert result.status == 1
  assert result.stderr == "basenc: write error: No space left on device\n"
}

test test_basenc_reads_non_utf8_file_operand { |ctx|
  requires.raw_filenames(ctx)
  let root = test.temp_dir(ctx, name: "basenc-raw-operand")?
  let file = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  file.write(b"foo")
  let output = fp"{root}/out"
  let error = fp"{root}/err"
  let argv: List[Union[Str, Path]] = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/basenc.xsh".display(), file, "--base64"]
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {LC_ALL: "C", XSH_EXECUTION_PHRASE: ""}, b"", output, error)
  let status = process.run(plan)?
  assert status.exit_code()? == 0, error.read_text()?
  assert output.read_bytes()? == b"Zm9v\n"
  assert error.read_text()? == ""
}

test test_basenc_wrap_width_is_decimal { |ctx|
  let hex = invoke(ctx, ["--base64", "-w", "0x0"], b"foo")?
  assert hex.status == 1
  assert hex.stdout == b""
  assert hex.stderr == "basenc: invalid wrap size: '0x0'\n", hex.stderr
  assert invoke(ctx, ["--base64", "-w", "0"], b"foo")?.stdout == b"Zm9v"
}

test test_basenc_base64url_rejects_standard_alphabet_before_output { |ctx|
  let slash = invoke(ctx, ["--base64url", "-d"], b"VA/c8A+vSg==")?
  assert slash.status == 1
  assert slash.stdout == b"", "GNU writes nothing for a base64url block with '/'"
  assert slash.stderr == "basenc: invalid input\n", slash.stderr
}

test test_basenc_base58_invalid_byte_outputs_nothing { |ctx|
  let trailing = invoke(ctx, ["--base58", "-d"], b"2NEpo7TZRRrLZSi2U ")?
  assert trailing.status == 1
  assert trailing.stdout == b"", "base58 converts only after the whole input is valid"
}

test test_basenc_nonzero_padding_bits_are_invalid { |ctx|
  let base64 = invoke(ctx, ["--base64", "-d"], b"SB==")?
  assert base64.status == 1
  assert base64.stdout == b"H", "GNU writes the bytes decoded before the invalid final symbol"
  assert base64.stderr == "basenc: invalid input\n", base64.stderr

  let base32 = invoke(ctx, ["--base32", "-d"], b"MZXW5===")?
  assert base32.status == 1
  assert base32.stdout == b"fon"
  assert base32.stderr == "basenc: invalid input\n", base32.stderr
  assert invoke(ctx, ["--base32", "-d"], b"MZXW4===")?.stdout == b"fon"
}

test test_basenc_base58_large_zero_input_preserves_default_wrapping { |ctx|
  let root = test.temp_dir(ctx, name: "basenc-large-zeros")?
  let input = fp"{root}/zeros"
  input.write(b"")
  let size: Int = 20MiB
  input.truncate(size)
  let output = fp"{root}/encoded"
  let result = invoke(ctx, ["--base58", input.display()], sink: output)?
  assert result.status == 0, result.stderr
  assert result.stderr == ""
  let encoded = output.read_bytes()?
  assert encoded.len() == size + (size + 75) / 76
  let line = bytes.from_text(["1" for _ in range(76)].join("") + "\n")
  let lines = size / 76
  assert bytes.repeat_prefix_count(encoded, line)? == lines
  let tail = bytes.from_text(["1" for _ in range(size % 76)].join("") + "\n")
  assert encoded[lines * 77..] == tail
}

test test_basenc_base58_leading_zeros_keep_nonzero_suffix { |ctx|
  for example in [
    {input: b"", encoded: b""},
    {input: b"\0", encoded: b"1"},
    {input: b"\0\0\x01\0", encoded: b"115R"},
    {input: b"\x01\0", encoded: b"5R"},
  ] {
    let result = invoke(ctx, ["--base58", "-w0"], example.input)?
    assert result.status == 0, result.stderr
    assert result.stdout == example.encoded
  }
}


test test_basenc_byte_lookup_preserves_garbage_and_padding { |ctx|
  let bad = invoke(ctx, ["--base64", "-d"], b"Zm9v\xffYmFy")?
  assert bad.status == 1
  assert bad.stdout == b"foo"
  assert bad.stderr == "basenc: invalid input\n"
  let skipped = invoke(ctx, ["--base64", "-di"], b"MTIzNA==\xffQUJD")?
  assert skipped.status == 0, skipped.stderr
  assert skipped.stdout == b"1234ABC"
  let hex = invoke(ctx, ["--base16", "-di"], b"61aB\xffCd")?
  assert hex.status == 0, hex.stderr
  assert hex.stdout == b"a\xab\xcd"
}

test test_basenc_only_line_feed_is_implicit_on_decode { |ctx|
  for sample in [
    {applet: "base64", kind: "", encoded: b"Zg==", decoded: b"f"},
    {applet: "base32", kind: "", encoded: b"MY======", decoded: b"f"},
    {applet: "basenc", kind: "base64", encoded: b"//8=", decoded: b"\xff\xff"},
    {applet: "basenc", kind: "base64url", encoded: b"__8=", decoded: b"\xff\xff"},
    {applet: "basenc", kind: "base32", encoded: b"MY======", decoded: b"f"},
    {applet: "basenc", kind: "base32hex", encoded: b"CO======", decoded: b"f"},
    {applet: "basenc", kind: "base16", encoded: b"666F", decoded: b"fo"},
    {applet: "basenc", kind: "base2msbf", encoded: b"01100110", decoded: b"f"},
    {applet: "basenc", kind: "base2lsbf", encoded: b"01100110", decoded: b"f"},
    {applet: "basenc", kind: "z85", encoded: b"Hello", decoded: b"\x86O\xd2o"},
    {applet: "basenc", kind: "base58", encoded: b"115R", decoded: b"\0\0\x01\0"},
  ] {
    let args = if sample.kind == "" { ["-d"] } else { [f"--{sample.kind}", "-d"] }
    let head = sample.encoded[..1]
    let tail = sample.encoded[1..]
    let split_cr = bytes.concat([head, b"\r", tail])
    let split_lf = bytes.concat([head, b"\n", tail])
    let crlf = bytes.concat([sample.encoded, b"\r\n"])
    let message = f"{sample.applet}: invalid input\n"

    let invalid = invoke(ctx, args, split_cr, applet: sample.applet)?
    assert invalid == {status: 1, stdout: b"", stderr: message}, sample.kind
    let prefix = if sample.kind == "base58" { b"" } else { sample.decoded }
    assert invoke(ctx, args, crlf, applet: sample.applet)? == {status: 1, stdout: prefix, stderr: message}, sample.kind

    let good = {status: 0, stdout: sample.decoded, stderr: ""}
    assert invoke(ctx, args, split_lf, applet: sample.applet)? == good, sample.kind
    assert invoke(ctx, [@args, "-i"], split_cr, applet: sample.applet)? == good, sample.kind
    assert invoke(ctx, [@args, "--ignore-garbage"], crlf, applet: sample.applet)? == good, sample.kind
  }
}
