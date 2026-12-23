test test_fold_width { |ctx|
  let input = test.temp_file(ctx, name: "wide.txt", contents: b"abcdef\n")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w 3 $input
  assert "abc" in output
  assert "def" in output
}

test test_fold_preserves_final_record_and_wraps_blanks { |ctx|
  let input = test.temp_file(ctx, name: "words", contents: b"ab cd ef")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -s -w 5 $input
  assert output == "ab \ncd ef"
}

test test_fold_unicode_display_and_character_width { |ctx|
  let input = test.temp_file(ctx, name: "wide", contents: b"\xe4\xb8\xad\xe4\xb8\xad\xe4\xb8\xad\n")?
  let columns = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w 4 $input
  assert columns == "中中\n中\n"
  let chars = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -c -w 4 $input
  assert chars == "中中中\n"
}

test test_fold_starts_columns_again_for_each_unterminated_file { |ctx|
  let first = test.temp_file(ctx, name: "first", contents: b"a")?
  let second = test.temp_file(ctx, name: "second", contents: b"b")?
  let output = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w1 $first $second
  assert output == "ab"
}

test test_fold_preserves_a_character_split_between_input_chunks { |ctx|
  let prefix = ["a" for _ in range(65535)].join("")
  let input = test.temp_file(ctx, name: "unicode", contents: bytes.concat([bytes.from_text(prefix), b"\xe4\xb8\xadb\n"]))?
  let output = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -c -w65536 $input
  assert output == prefix + "中\nb\n"
}


test test_fold_c_locale_counts_unicode_bytes { |ctx|
  let input = test.temp_file(ctx, name: "unicode-bytes", contents: b"\xe4\xb8\xad\xe4\xb8\xad\n")?
  let output = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w2 $input
  assert output.status.exited_with(0)
  assert output.stdout == b"\xe4\xb8\n\xad\xe4\n\xb8\xad\n"
}

test test_fold_unicode_blank_wrap { |ctx|
  let input = test.temp_file(ctx, name: "unicode-blanks", contents: b"abcdefghijklmnop\xe2\x80\x82qrstuvwxyz\n")?
  let output = run.text LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -sw10 $input
  assert output == "abcdefghij\nklmnop\u{2002}\nqrstuvwxyz\n"
}


test test_fold_zero_width_buffer_flush_preserves_columns { |ctx|
  let zeroes = bytes.zero(262144)?
  let data = bytes.concat([b"a ", zeroes, b"bcde"])
  let input = test.temp_file(ctx, name: "zero-width", contents: data)?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -sw4 $input
  assert output.status.exited_with(0)
  assert output.stdout == bytes.concat([b"a ", zeroes, b"bc\nde"])
}


test test_fold_zero_width_chunk_preserves_following_wrap { |ctx|
  let zeroes = bytes.zero(65535)?
  let input = test.temp_file(ctx, name: "zero-width-chunk", contents: bytes.concat([b"a", zeroes, b"b\n"]))?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w1 $input
  assert output.status.exited_with(0)
  assert output.stdout == bytes.concat([b"a", zeroes, b"\nb\n"])
}

test test_fold_reads_raw_operands_and_keeps_going_after_an_error { |ctx|
  let root = test.temp_dir(ctx, name: "fold-raw-operands")?
  let raw = bytes.concat([root.bytes(), b"/file\xff"]) as Path
  if let Err(failure) = raw.write(b"abcdef\n") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let option_like = bytes.concat([root.bytes(), b"/-file\xfe"]) as Path
  option_like.write(b"ab cdef\n")
  fp"{root}/first".write(b"ab")
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let prefix: List[Union[Str, Path]] = [ctx.xsh_bin, fp"{ctx.core_dir}/fold.xsh", "--"]
  let files: List[Union[Str, Path]] = ["-w3", "first", b"missing\xff" as Path, b"file\xff" as Path]
  let files_plan = process.command_argv(ctx.xsh_bin, prefix.extend(files), root, {LC_ALL: "C"}, b"", out, err)
  let files_status = process.run(files_plan)?
  assert files_status.exited_with(1)
  assert out.read_bytes()? == b"ababc\ndef\n"
  assert err.read_bytes()? == b"fold: 'missing'$'\\377': No such file or directory\n"
  let dashed: List[Union[Str, Path]] = ["-sw3", "--", b"-file\xfe" as Path]
  let dashed_plan = process.command_argv(ctx.xsh_bin, prefix.extend(dashed), root, {LC_ALL: "C"}, b"", out, err)
  let dashed_status = process.run(dashed_plan)?
  assert dashed_status.exited_with(0)
  assert out.read_bytes()? == b"ab \ncde\nf\n"
  assert err.read_bytes()? == b""
}
