const SHOW_BYTE_ARGUMENTS = """
proc main(...argv: List[Bytes]) {
  for word in argv { print word.hex() }
}
"""

test test_path_target_shorthand_and_compound_interpolation { |ctx|
  let root = test.temp_dir(ctx, name: "path-target-shorthand")?
  let show = fp"{root}/argv.xsh"
  show.write(SHOW_BYTE_ARGUMENTS)
  let target = ctx.xsh_bin
  let label = p"bin/tool"
  let output = run.text $target $show "${label} suffix"
  assert output == "62696e2f746f6f6c20737566666978\n", output
}

test test_path_literals_and_compound_argv_keep_native_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "native-path-argv")?
  let show = fp"{root}/argv.xsh"
  show.write(SHOW_BYTE_ARGUMENTS)
  let target = ctx.xsh_bin
  let raw = b"raw\xff name/'\"" as Path
  let composed = fp"prefix/{raw}/../end"
  let expected_path = b"prefix/raw\xff name/'\"/../end" as Path
  assert composed == expected_path
  let expected = "2d2d7461726765743d726177ff206e616d652f2722\n"
  let direct = run.text $target $show "--target=$raw"
  assert direct == expected, direct
  let spliced = run.text $target $show @([raw, p""])
  assert spliced == "726177ff206e616d652f2722\n\n", spliced
  let human = run.text $target $show f"--target={raw}"
  assert human == "2d2d7461726765743d726177efbfbd206e616d652f2722\n", human
  let stdout = fp"{root}/argv.out"
  let stderr = fp"{root}/argv.err"
  let stored = process.command_argv(target, [target, show, fp"--target={raw}"], stdout:, stderr:)
  let status = process.run(stored)?
  assert status.ok, stderr.read_text()?
  assert stdout.read_text()? == expected
  assert stderr.read_bytes()? == b""
}

test test_path_interpolation_keeps_native_filename_and_redirection_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "native-path-redirection")?
  let name = b"source\xff name" as Path
  let destination = b"output\xff name" as Path
  let source = fp"{root}/{name}"
  match source.write(b"native contents") {
    Ok(_) => {}
    Err(failure) => {
      # Darwin EILSEQ: only skip when the host rejects this exact filename.
      if system.uname()?.sysname == "Darwin" and failure.errno == 92 {
        test.skip("host filesystem rejected invalid UTF-8 filename")
        return
      }
      assert false, failure.message
    }
  }
  assert source.read_bytes()? == b"native contents"
  let direct = run.bytes cat < "$root/$name"
  assert direct == b"native contents"
  let command = process.command_argv("cat", ["cat"], stdin: fp"{root}/{name}", stdout: fp"{root}/{destination}")
  let status = process.run(command)?
  assert status.ok
  assert fp"{root}/{destination}".read_bytes()? == b"native contents"
  let entries = fs.children(root)? |> map { .path.bytes() } |> collect()
  assert entries |> any { .ends_with(b"/source\xff name") }
  assert entries |> any { .ends_with(b"/output\xff name") }
}
