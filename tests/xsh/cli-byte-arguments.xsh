type CliBytes = {status: Int, stdout: Bytes, stderr: Bytes}

proc invoke_bytes(target: Path, root: Path, argv: List[Bytes]) [fs, process, error] -> Result[CliBytes] {
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let words = [word as Path for word in argv]
  let command = process.command_argv(target, [target, @words], cwd: root, stdout:, stderr:)
  let status = process.run(command)?
  Ok({status: status.exit_code()?, stdout: stdout.read_bytes()?, stderr: stderr.read_bytes()?})
}

test test_xsh_reports_non_utf8_script_argument_without_panicking { |ctx|
  let root = test.temp_dir(ctx, name: "invalid-raw-argv")?
  fp"{root}/main.xsh".write("print \"ready\"\n")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"main.xsh", b"raw\xffarg"])?
  assert output.status == 2
  assert output.stdout == b""
  assert output.stderr == b"xsh: argument 2 is not valid UTF-8\n"
}

test test_xsh_write_stderr_bytes_preserves_raw_bytes_and_output_order { |ctx|
  let root = test.temp_dir(ctx, name: "raw-stderr")?
  fp"{root}/stderr.xsh".write(r"""
io.write_stderr("prefix:")?
io.write_stderr_bytes(b"\0\xa1\xff")?
io.write_stderr_bytes(bytes.zero(131072)?)?
io.flush_stderr()?
io.write_stderr_bytes(b"")?
io.write_stderr_bytes(b"tail\xa1")?
io.write_stderr("suffix")?
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"stderr.xsh"])?
  assert output.status == 0
  assert output.stdout == b""
  assert output.stderr == bytes.concat([b"prefix:\0\xa1\xff", bytes.zero(131072)?, b"tail\xa1suffix"])
}

test test_xsh_byte_main_receives_exact_os_arguments { |ctx|
  let root = test.temp_dir(ctx, name: "byte-main")?
  fp"{root}/bytes.xsh".write(r"""
proc main(...argv: List[Bytes]) [io, error] {
  for word in argv {
    io.write_stdout_bytes(word)?
    io.write_stdout_bytes(b"\0")?
  }
}
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"bytes.xsh", b"raw\xffarg", b"\xc3\xa9", b"", b"--literal"])?
  assert output.status == 0
  assert output.stdout == b"raw\xffarg\0\xc3\xa9\0\0--literal\0"
  assert output.stderr == b""
  let empty = invoke_bytes(ctx.xsh_bin, root, [b"bytes.xsh"])?
  assert empty == {status: 0, stdout: b"", stderr: b""}
  let separator = invoke_bytes(ctx.xsh_bin, root, [b"--", b"bytes.xsh", b"--", b"raw\xff"])?
  assert separator == {status: 0, stdout: b"--\0raw\xff\0", stderr: b""}
}

test test_xsh_text_main_rejects_invalid_utf8_before_top_level_effects { |ctx|
  let root = test.temp_dir(ctx, name: "text-main")?
  fp"{root}/text.xsh".write(r"""
print "top-level ran"
proc main(...argv: List[Str]) { print argv.len() }
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"text.xsh", b"raw\xffarg"])?
  assert output == {status: 2, stdout: b"", stderr: b"xsh: argument 2 is not valid UTF-8\n"}
}

test test_xsh_byte_main_context_is_shared_by_imported_argument_readers { |ctx|
  let root = test.temp_dir(ctx, name: "imported-byte-arguments")?
  fp"{root}/words.xsh".write(r"""
##! Read the entry's byte arguments.
## Return the unchanged arguments.
export pure incoming() -> List[Bytes] { args }
""")
  fp"{root}/main.xsh".write(r"""
use words
type ByteWords = List[Bytes]
proc main(...argv: ByteWords) [io, error] {
  assert args == argv
  assert words.incoming() == argv
  io.write_stdout_bytes(argv[0])?
}
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"main.xsh", b"argument\xff"])?
  assert output == {status: 0, stdout: b"argument\xff", stderr: b""}
}

test test_xsh_byte_main_opens_non_utf8_path_without_display_conversion { |ctx|
  guard system.uname()?.sysname != "Darwin" else {
    test.skip("APFS rejects file names that are not valid UTF-8")
    return
  }
  let root = test.temp_dir(ctx, name: "raw-path-entry")?
  let leaf = b"file\xff" as Path
  let file = fp"{root}/{leaf}"
  file.write(b"payload\0\xff\n")
  fp"{root}/read.xsh".write(r"""
proc main(...argv: List[Bytes]) [fs, io, error] {
  let target = Path.parse_bytes(argv[0])?
  io.write_stdout_bytes(target.read_bytes()?)?
}
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"read.xsh", b"file\xff"])?
  assert output == {status: 0, stdout: b"payload\0\xff\n", stderr: b""}
}

test test_xsh_rejects_mixed_byte_entry_signature_before_effects { |ctx|
  let root = test.temp_dir(ctx, name: "mixed-entry")?
  fp"{root}/mixed.xsh".write(r"""
print "must not run"
proc main(prefix: Str, ...argv: List[Bytes]) { print argv.len() }
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"mixed.xsh", b"prefix", b"operand"])?
  assert output.status == 2
  assert output.stdout == b""
  let diagnostic = output.stderr as Str
  assert "single spread parameter" in diagnostic, diagnostic
}

test test_xsh_byte_main_explicit_dispatch_uses_the_same_contextual_arguments { |ctx|
  let root = test.temp_dir(ctx, name: "explicit-byte-entry")?
  fp"{root}/explicit.xsh".write(r"""
proc main(...argv: List[Bytes]) [io, error] { io.write_stdout_bytes(argv[0])? }
main(@args)?
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"explicit.xsh", b"explicit\xff"])?
  assert output == {status: 0, stdout: b"explicit\xff", stderr: b""}
}

test test_xsh_text_entry_imports_keep_their_text_argument_contract { |ctx|
  let root = test.temp_dir(ctx, name: "imported-text-arguments")?
  fp"{root}/words.xsh".write(r"""
##! Read the entry's text arguments.
## Return the unchanged arguments.
export pure incoming() -> List[Str] { args }
""")
  fp"{root}/main.xsh".write(r"""
use words
proc main(...argv: List[Str]) { assert words.incoming() == argv; print argv[0] }
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"main.xsh", b"text-\xc3\xa9"])?
  assert output == {status: 0, stdout: b"text-\xc3\xa9\n", stderr: b""}
}

test test_xsht_trace_binds_utf8_words_as_bytes_for_a_byte_entry { |ctx|
  let root = test.temp_dir(ctx, name: "traced-byte-entry")?
  fp"{root}/traced.xsh".write(r"""
proc main(...argv: List[Bytes]) { assert argv[0] == b"value"; assert args == argv }
""")
  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let output = invoke_bytes(xsht, root, [b"trace", b"traced.xsh", b"--", b"value"])?
  let diagnostic = output.stderr as Str
  assert output.status == 0, diagnostic
}

test test_xsh_byte_entry_rejects_imported_readers_with_a_text_argument_contract { |ctx|
  let root = test.temp_dir(ctx, name: "incompatible-import")?
  fp"{root}/words.xsh".write(r"""
##! Read text arguments.
## Return arguments as text.
export pure incoming() -> List[Str] { args }
""")
  fp"{root}/main.xsh".write(r"""
use words
print "must not run"
proc main(...argv: List[Bytes]) { print words.incoming().len() }
""")
  let output = invoke_bytes(ctx.xsh_bin, root, [b"main.xsh", b"word\xff"])?
  assert output.status == 2
  assert output.stdout == b""
  let diagnostic = output.stderr as Str
  assert "List[Str]" in diagnostic and "List[Bytes]" in diagnostic, diagnostic
}

test test_xsh_reports_launcher_output_failures_without_panicking { |ctx|
  guard system.uname()?.sysname == "Linux" else {
    test.skip("requires Linux /dev/full")
    return
  }
  let root = test.temp_dir(ctx, name: "launcher-output-failure")?
  let stderr = fp"{root}/stderr"
  for flag in ["--help", "-h", "--version", "-V", "--build-info"] {
    let command = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin, fp"{flag}"], cwd: root, stdout: fp"/dev/full", stderr:)
    let status = process.run(command)?
    let diagnostic = stderr.read_text()?
    assert status.exited_with(1), diagnostic
    assert diagnostic.starts_with("xsh: failed to write stdout:"), diagnostic
  }
}
