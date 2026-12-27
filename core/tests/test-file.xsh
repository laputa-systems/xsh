type Ran = {status: Int, stdout: Str, stderr: Str}

proc invoke(ctx: TestContext, args: List[Str], input = b"", vars: Record = {LC_ALL: "C", TERM: "xterm"}, cwd: Path? = null) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "file-capture")?
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let script = fp"{ctx.core_dir}/file.xsh"
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display(), script.display(), "--"].extend(args), cwd ?? root, vars, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?.utf8()?, stderr: err.read_text()?})
}

test test_file_magic_and_mime { |ctx|
  let png = test.temp_file(ctx, name: "image.dat", contents: b"\x89PNG\r\n\x1a\n")?
  assert invoke(ctx, ["-b", png.display()])?.stdout == "PNG image data\n"
  assert invoke(ctx, ["-bi", png.display()])?.stdout == "image/png; charset=binary\n"
  let text = test.temp_file(ctx, name: "plain", contents: b"hello\n")?
  assert invoke(ctx, ["--mime-type", text.display()])?.stdout.ends_with("text/plain\n")
}

test test_file_stdin_and_empty { |ctx|
  assert invoke(ctx, ["-b", "-"], b"#!/bin/xsh\n")?.stdout == "/bin/xsh script, ASCII text executable\n"
  let empty = test.temp_file(ctx, name: "empty")?
  assert invoke(ctx, ["-b", empty.display()])?.stdout == "empty\n"
}

test test_file_symlink_and_error_status { |ctx|
  let root = test.temp_dir(ctx, name: "file-links")?
  let plain = fp"{root}/plain"
  plain.write("hello\n")
  let link = fp"{root}/link"
  link.symlink(to: plain)
  assert invoke(ctx, ["-b", link.display()])?.stdout.starts_with("symbolic link to ")
  assert invoke(ctx, ["-bL", link.display()])?.stdout == "ASCII text\n"
  let missing = fp"{root}/missing"
  assert invoke(ctx, [missing.display()])?.status == 0
  assert invoke(ctx, ["-E", missing.display()])?.status == 1
}

test test_file_archive_and_binary_magic { |ctx|
  assert invoke(ctx, ["-bi", "-"], b"\x1f\x8b\x08\0")?.stdout == "application/gzip; charset=binary\n"
  assert invoke(ctx, ["-b", "-"], b"hello\0binary")?.stdout == "data\n"
  assert invoke(ctx, ["-b", "-"], b"{\"field\":1}\n")?.stdout == "JSON text data\n"
}

test test_file_text_longer_than_the_sample_stays_text { |ctx|
  let root = test.temp_dir(ctx, name: "file-long")?
  for index, line in ["aé", "日", "a😀"] {
    let name = f"text{index}"
    fp"{root}/{name}".write(line.repeat(9000)?)
    assert invoke(ctx, ["-b", name], cwd: root)?.stdout == "Unicode text, UTF-8 text\n", name
  }
  # A character that never ends isn't text, wherever the file stops.
  assert invoke(ctx, ["-b", "-"], b"text\xff")?.stdout == "data\n"
}

test test_file_lines_up_the_results { |ctx|
  let root = test.temp_dir(ctx, name: "file-columns")?
  fp"{root}/a".write("x\n")
  fp"{root}/long".symlink(to: p"nowhere")
  let args = ["a", "long"]
  assert invoke(ctx, args, cwd: root)?.stdout == "a:    ASCII text\nlong: broken symbolic link to nowhere\n"
  assert invoke(ctx, ["-N", @args], cwd: root)?.stdout == "a: ASCII text\nlong: broken symbolic link to nowhere\n"
}

test test_file_names_what_is_not_a_regular_file { |ctx|
  let dir = test.temp_dir(ctx, name: "special")?
  fp"{dir}/d".mkdir()
  fs.mkfifo(fp"{dir}/pipe", mode: 0o600)
  fp"{dir}/lost".symlink(to: fp"nowhere")
  fp"{dir}/found".symlink(to: fp"d")
  let names = ["d", "pipe", "lost", "found", "none", "/dev/null"]
  # The descriptions stand in one column, unless -N or one name asks for less.
  assert invoke(ctx, names, cwd: dir)?.stdout == "d:         directory\npipe:      fifo (named pipe)\nlost:      broken symbolic link to nowhere\nfound:     symbolic link to d\nnone:      cannot open 'none' (No such file or directory)\n/dev/null: character special (1/3)\n"
  assert invoke(ctx, ["-N", "-i", @names], cwd: dir)?.stdout == "d: inode/directory; charset=binary\npipe: inode/fifo; charset=binary\nlost: inode/symlink; charset=binary\nfound: inode/symlink; charset=binary\nnone: cannot open 'none' (No such file or directory)\n/dev/null: inode/chardevice; charset=binary\n"
  assert invoke(ctx, ["-b", @names[..2]], cwd: dir)?.stdout == "directory\nfifo (named pipe)\n"
  assert invoke(ctx, ["-0", @names[..2]], cwd: dir)?.stdout == "d\0: directory\npipe\0: fifo (named pipe)\n"
}
