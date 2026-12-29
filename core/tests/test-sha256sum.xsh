use support.requires

type Ran = {status: Int, stdout: Bytes, stderr: Str}

# Capture the real applet and its stdin without involving an external checksum.
proc invoke(ctx: TestContext, args: List[Str], input: Bytes) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "sha256sum-run")?
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let script = fp"{ctx.core_dir}/sha256sum.xsh"
  let plan = process.command_argv(ctx.xsh_bin,
    [ctx.xsh_bin.display(), script.display(), "--"].extend(args),
    root, {LC_ALL: "C"}, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

test test_sha256sum_stdin_known_vector { |ctx|
  let result = invoke(ctx, [], b"abc")?
  assert result.status == 0
  assert result.stdout == b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  -\n"
  assert result.stderr == ""
}

test test_sha256sum_continues_after_unreadable_file { |ctx|
  let file = test.temp_file(ctx, name: "sha256sum-data", contents: b"abc")?
  let missing = test.temp_path(ctx, name: "sha256sum-missing")
  let result = invoke(ctx, [missing.display(), file.display()], b"")?
  assert result.status == 1
  assert ! result.stdout.is_empty()
  assert result.stderr.find("No such file or directory") != null
}

test test_sha256sum_check_and_strict_status { |ctx|
  let file = test.temp_file(ctx, name: "sha256sum-verify", contents: b"abc")?
  let list = test.temp_file(ctx, name: "sha256sum-list", contents: bytes.from_text(f"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  {file}\n"))?
  let checked = invoke(ctx, ["-c", list.display()], b"")?
  assert checked.status == 0
  assert checked.stdout == bytes.from_text(f"{file}: OK\n")
  let quiet = invoke(ctx, ["-c", "--quiet", list.display()], b"")?
  assert quiet.status == 0
  assert quiet.stdout == b""
  let malformed = test.temp_file(ctx, name: "sha256sum-bad-list", contents: bytes.from_text(f"junk\nba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  {file}\n"))?
  let strict = invoke(ctx, ["-c", "--strict", "--status", malformed.display()], b"")?
  assert strict.status == 1
  assert strict.stdout == b""
}

test test_sha256sum_zero_binary_and_tagged { |ctx|
  let binary = invoke(ctx, ["-bz"], b"abc")?
  assert binary.status == 0
  assert binary.stdout == b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad *-\0"
  let tagged = invoke(ctx, ["--tag"], b"abc")?
  assert tagged.status == 0
  assert tagged.stdout == b"SHA256 (-) = ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n"
}

# All conventional checksum wrappers share the byte-preserving operand path.
proc raw_checksum_run(
  ctx: TestContext,
  root: Path,
  name: Str,
  args: List[Union[Str, Path]],
) [fs, process, error] -> Result[Ran] {
  let out = fp"{root}/out"
  let err = fp"{root}/err"
  let script = fp"{ctx.core_dir}/{name}.xsh"
  let argv: List[Union[Str, Path]] = [ctx.xsh_bin, script, "--"]
  let status = process.run(process.command_argv(ctx.xsh_bin, argv.extend(args), root, {LC_ALL: "C"}, b"", out, err))?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

test test_checksums_preserve_raw_file_operands { |ctx|
  requires.raw_filenames(ctx)
  let root = test.temp_dir(ctx, name: "checksums-raw")?
  let name = b"raw\xff" as Path
  (bytes.concat([root.bytes(), b"/raw\xff"]) as Path).write(b"abc")
  let cases = [
    {name: "md5sum", digest: "900150983cd24fb0d6963f7d28e17f72"},
    {name: "sha1sum", digest: "a9993e364706816aba3e25717850c26c9cd0d89d"},
    {name: "sha224sum", digest: "23097d223405d8228642a477bda255b32aadbce4bda0b3f7e36c9da7"},
    {name: "sha256sum", digest: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"},
    {name: "sha384sum", digest: "cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7"},
    {name: "sha512sum", digest: "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"},
    {name: "b2sum", digest: "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"},
  ]
  for item in cases {
    let expected = bytes.concat([bytes.from_text(item.digest), b"  raw\xff\n"])
    assert raw_checksum_run(ctx, root, item.name, [name])? == {status: 0, stdout: expected, stderr: ""}
  }
  assert raw_checksum_run(ctx, root, "cksum", [name])? == {status: 0, stdout: b"1219131554 3 raw\xff\n", stderr: ""}
  let dash = b"-raw\xff" as Path
  (bytes.concat([root.bytes(), b"/-raw\xff"]) as Path).write(b"abc")
  let expected = b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  -raw\xff\n"
  assert raw_checksum_run(ctx, root, "sha256sum", ["--", dash])? == {status: 0, stdout: expected, stderr: ""}
  fp"{root}/-".write(b"abc")
  let named_dash = b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  ./-\n"
  assert raw_checksum_run(ctx, root, "sha256sum", ["./-"])? == {status: 0, stdout: named_dash, stderr: ""}
  let stdin_dash = b"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  -\n"
  assert raw_checksum_run(ctx, root, "sha256sum", ["-"])? == {status: 0, stdout: stdin_dash, stderr: ""}
}

test test_checksum_raw_name_escaping_and_verification_list { |ctx|
  requires.raw_filenames(ctx)
  let root = test.temp_dir(ctx, name: "checksums-raw-format")?
  let name = b"raw\xff\n\\" as Path
  (bytes.concat([root.bytes(), b"/raw\xff\n\\"]) as Path).write(b"abc")
  let digest = b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
  let normal = bytes.concat([b"\\", digest, b"  raw\xff\\n\\\\\n"])
  assert raw_checksum_run(ctx, root, "sha256sum", [name])? == {status: 0, stdout: normal, stderr: ""}
  let zero = bytes.concat([digest, b"  raw\xff\n\\\0"])
  assert raw_checksum_run(ctx, root, "sha256sum", ["-z", name])? == {status: 0, stdout: zero, stderr: ""}
  let tagged = bytes.concat([b"\\SHA256 (raw\xff\\n\\\\) = ", digest, b"\n"])
  assert raw_checksum_run(ctx, root, "sha256sum", ["--tag", name])? == {status: 0, stdout: tagged, stderr: ""}
  let manifest = bytes.concat([root.bytes(), b"/list\xff"]) as Path
  for record in [normal, tagged] {
    manifest.write(record)
    let checked = raw_checksum_run(ctx, root, "sha256sum", ["-c", b"list\xff" as Path])?
    assert checked == {status: 0, stdout: b"'raw'$'\\377\\n''\\': OK\n", stderr: ""}
  }
  manifest.write(bytes.concat([b"\\", digest, b"  raw\xff\\q\n"]))
  let malformed = raw_checksum_run(ctx, root, "sha256sum", ["-c", "-w", b"list\xff" as Path])?
  assert malformed.status == 1
  assert malformed.stdout == b""
  assert malformed.stderr == "sha256sum: 'list'$'\\377': 1: improperly formatted SHA256 checksum line\nsha256sum: 'list'$'\\377': no properly formatted checksum lines found\n"
  let missing = raw_checksum_run(ctx, root, "sha256sum", [b"missing\xff" as Path, name])?
  assert missing.status == 1
  assert missing.stdout == normal
  assert missing.stderr == "sha256sum: 'missing'$'\\377': No such file or directory\n"
}
