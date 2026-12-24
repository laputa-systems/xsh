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

test test_fold_backspace_uses_the_previous_character_width { |ctx|
  let input = test.temp_file(ctx, name: "backspace-widths", contents: b"\xe4\xb8\xad\x08ABC\na\xcc\x80\x08BCD\na\xe4\xb8\xad\x08\x08cd\n")?
  let columns = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w3 $input
  assert columns.status.exited_with(0)
  assert columns.stderr == b""
  assert columns.stdout == b"\xe4\xb8\xad\x08ABC\na\xcc\x80\x08BC\nD\na\xe4\xb8\xad\x08\n\x08cd\n"
}

test test_fold_preserves_backspace_width_after_a_word_wrap { |ctx|
  let input = test.temp_file(ctx, name: "backspace-word", contents: b"a \xe4\xb8\xad\x08ABCD\n")?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -sw4 $input
  assert output.status.exited_with(0)
  assert output.stderr == b""
  assert output.stdout == b"a \n\xe4\xb8\xad\x08ABCD\n"
}

test test_fold_preserves_backspace_width_across_input_chunks { |ctx|
  let zeroes = bytes.zero(65533)?
  let input = test.temp_file(ctx, name: "backspace-chunk", contents: bytes.concat([zeroes, b"\xe4\xb8\xad\x08ABC\n"]))?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w3 $input
  assert output.status.exited_with(0)
  assert output.stderr == b""
  assert output.stdout == bytes.concat([zeroes, b"\xe4\xb8\xad\x08ABC\n"])
}

test test_fold_preserves_backspace_width_between_inputs { |ctx|
  let first = test.temp_file(ctx, name: "wide-final", contents: b"\xe4\xb8\xad")?
  let second = test.temp_file(ctx, name: "tab-backspace", contents: b"\t\x08XYZ\n")?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w8 $first $second
  assert output.status.exited_with(0)
  assert output.stderr == b""
  assert output.stdout == b"\xe4\xb8\xad\t\x08XY\nZ\n"
}

test test_fold_recounts_the_whole_retained_word_before_wrapping { |ctx|
  let input = test.temp_file(ctx, name: "backspace-replay", contents: b"ab a\xe4\xb8\xad\x08\x08XYZUVX\n")?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -sw7 $input
  assert output.status.exited_with(0)
  assert output.stderr == b""
  assert output.stdout == b"ab \na\xe4\xb8\xad\x08\x08XYZUVX\n"
}

test test_fold_counts_nonprinting_controls_without_changing_nul_width { |ctx|
  let wide = b"\xe4\xb8\xad"
  let input = test.temp_file(ctx, name: "control-width", contents: bytes.concat([
    wide, b"\x08\x01", wide, b"\n", wide, b"\x08\x7f", wide, b"\n",
    wide, b"\x08\xc2\x89", wide, b"\n", wide, b"\x08\0", wide, b"\n",
  ]))?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -w2 $input
  assert output.status.exited_with(0)
  assert output.stderr == b""
  assert output.stdout == bytes.concat([
    wide, b"\x08\x01\n", wide, b"\n", wide, b"\x08\x7f\n", wide, b"\n",
    wide, b"\x08\xc2\x89\n", wide, b"\n", wide, b"\x08\0", wide, b"\n",
  ])
}

test test_fold_recounts_invalid_bytes_in_a_retained_word { |ctx|
  let input = test.temp_file(ctx, name: "malformed-replay", contents: b"a \x08\xff\x01AB\n")?
  let output = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -sw2 $input
  assert output.status.exited_with(0)
  assert output.stderr == b""
  assert output.stdout == b"a \n\x08\xff\x01A\nB\n"
  let byte_locale = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -sw2 $input
  assert byte_locale.status.exited_with(0)
  assert byte_locale.stderr == b""
  assert byte_locale.stdout == b"a \n\x08\xff\x01\nAB\n"
}

test test_fold_counts_bytes_without_splitting_utf8_characters { |ctx|
  let input = test.temp_file(ctx, name: "byte-mode", contents: b"\xe4\xb8\xad\xe4\xb8\xad\n")?
  let utf8 = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -bw2 $input
  assert utf8.status.exited_with(0) and utf8.stderr == b""
  assert utf8.stdout == b"\xe4\xb8\xad\n\xe4\xb8\xad\n"
  let byte = run.capture --bytes LC_ALL=C ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -bw2 $input
  assert byte.status.exited_with(0) and byte.stderr == b""
  assert byte.stdout == b"\xe4\xb8\n\xad\xe4\n\xb8\xad\n"

  let mixed = test.temp_file(ctx, name: "mixed", contents: b"a\xe2\x80\x83b\xc3\xa7d e\n")?
  let wrapped = run.capture --bytes LC_ALL=C.UTF-8 ${ctx.xsh_bin} fp"{ctx.core_dir}/fold.xsh" -- -bsw4 $mixed
  assert wrapped.status.exited_with(0) and wrapped.stderr == b""
  assert wrapped.stdout == b"a\xe2\x80\x83\nb\xc3\xa7d\n e\n"
}
