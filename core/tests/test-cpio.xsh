type Ran = {status: Int, stdout: Bytes, stderr: Str}

# Archives written by GNU cpio 2.15 (`--reproducible -R 1000:1000`) for the
# tree built by `build_tree`: inode numbers count from 0 and device numbers are 0.
const GNU_NEWC = b"07070100000000000041ED000003E8000003E8000000023A7B837200000000000000000000000000000000000000000000000400000000dir\x00\x00\x000707010000000100008180000003E8000003E8000000013A7B83720000000B000000000000000000000000000000000000000D00000000dir/data.bin\x00\x00\x00\x01\x02\xfe\xff\nabc\x00Z\x0007070100000002000081A4000003E8000003E8000000023A7B837200000000000000000000000000000000000000000000000600000000a.txt\x0007070100000002000081A4000003E8000003E8000000023A7B837200000006000000000000000000000000000000000000000900000000link.txt\x00\x00hello\n\x00\x0007070100000003000081A0000003E8000003E8000000013A7B837200000007000000000000000000000000000000000000000B00000000sp ace.txt\x00\x00\x00\x00spaced\n\x00070701000000040000A1FF000003E8000003E8000000013A7B837200000005000000000000000000000000000000000000000400000000sym\x00\x00\x00a.txt\x00\x00\x0007070100000005000081A4000003E8000003E8000000013A7B837200000000000000000000000000000000000000000000000A00000000empty.txt\x0007070100000006000011A4000003E8000003E8000000013A7B837200000000000000000000000000000000000000000000000500000000pipe\x00\x0007070100000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000B00000000TRAILER!!!\x00\x00\x00\x00"
const GNU_CRC = b"07070200000000000041ED000003E8000003E8000000023A7B837200000000000000000000000000000000000000000000000400000000dir\x00\x00\x000707020000000100008180000003E8000003E8000000013A7B83720000000B000000000000000000000000000000000000000D0000038Adir/data.bin\x00\x00\x00\x01\x02\xfe\xff\nabc\x00Z\x0007070200000002000081A4000003E8000003E8000000023A7B837200000000000000000000000000000000000000000000000600000000a.txt\x0007070200000002000081A4000003E8000003E8000000023A7B83720000000600000000000000000000000000000000000000090000021Elink.txt\x00\x00hello\n\x00\x0007070200000003000081A0000003E8000003E8000000013A7B837200000007000000000000000000000000000000000000000B0000027Asp ace.txt\x00\x00\x00\x00spaced\n\x00070702000000040000A1FF000003E8000003E8000000013A7B837200000005000000000000000000000000000000000000000400000000sym\x00\x00\x00a.txt\x00\x00\x0007070200000005000081A4000003E8000003E8000000013A7B837200000000000000000000000000000000000000000000000A00000000empty.txt\x0007070200000006000011A4000003E8000003E8000000013A7B837200000000000000000000000000000000000000000000000500000000pipe\x00\x0007070200000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000B00000000TRAILER!!!\x00\x00\x00\x00"
const GNU_ODC = b"0707070000000000000407550017500017500000020000000723670156200000400000000000dir\x000707070000000000011006000017500017500000010000000723670156200001500000000013dir/data.bin\x00\x00\x01\x02\xfe\xff\nabc\x00Z0707070000000000021006440017500017500000020000000723670156200000600000000006a.txt\x00hello\n0707070000000000021006440017500017500000020000000723670156200001100000000006link.txt\x00hello\n0707070000000000031006400017500017500000010000000723670156200001300000000007sp ace.txt\x00spaced\n0707070000000000041207770017500017500000010000000723670156200000400000000005sym\x00a.txt0707070000000000051006440017500017500000010000000723670156200001200000000000empty.txt\x000707070000000000060106440017500017500000010000000723670156200000500000000000pipe\x000707070000000000000000000000000000000000010000000000000000000001300000000000TRAILER!!!\x00"
const GNU_BIN = b"\xc7q\x00\x00\x00\x00\xedA\xe8\x03\xe8\x03\x02\x00\x00\x00{:r\x83\x04\x00\x00\x00\x00\x00dir\x00\xc7q\x00\x00\x01\x00\x80\x81\xe8\x03\xe8\x03\x01\x00\x00\x00{:r\x83\x0d\x00\x00\x00\x0b\x00dir/data.bin\x00\x00\x00\x01\x02\xfe\xff\nabc\x00Z\x00\xc7q\x00\x00\x02\x00\xa4\x81\xe8\x03\xe8\x03\x02\x00\x00\x00{:r\x83\x06\x00\x00\x00\x06\x00a.txt\x00hello\n\xc7q\x00\x00\x02\x00\xa4\x81\xe8\x03\xe8\x03\x02\x00\x00\x00{:r\x83\x09\x00\x00\x00\x06\x00link.txt\x00\x00hello\n\xc7q\x00\x00\x03\x00\xa0\x81\xe8\x03\xe8\x03\x01\x00\x00\x00{:r\x83\x0b\x00\x00\x00\x07\x00sp ace.txt\x00\x00spaced\n\x00\xc7q\x00\x00\x04\x00\xff\xa1\xe8\x03\xe8\x03\x01\x00\x00\x00{:r\x83\x04\x00\x00\x00\x05\x00sym\x00a.txt\x00\xc7q\x00\x00\x05\x00\xa4\x81\xe8\x03\xe8\x03\x01\x00\x00\x00{:r\x83\n\x00\x00\x00\x00\x00empty.txt\x00\xc7q\x00\x00\x06\x00\xa4\x11\xe8\x03\xe8\x03\x01\x00\x00\x00{:r\x83\x05\x00\x00\x00\x00\x00pipe\x00\x00\xc7q\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x00\x00\x00\x00\x00\x00\x0b\x00\x00\x00\x00\x00TRAILER!!!\x00\x00"
const NAMES = "dir\ndir/data.bin\na.txt\nlink.txt\nsp ace.txt\nsym\nempty.txt\npipe\n"
const MTIME_NS = 981173106000000000

# Runs core/cpio.xsh by its real path inside `root`, capturing both streams.
proc cpio(ctx: TestContext, root: Path, args: List[Str], input = b"") [fs, process, error] -> Result[Ran] {
  let out = fp"{root}/.out"
  let err = fp"{root}/.err"
  let argv = [ctx.xsh_bin.display(), fp"{ctx.core_dir}/cpio.xsh".display()].extend(args)
  let plan = process.command_argv(ctx.xsh_bin, argv, root, {XSH_EXECUTION_PHRASE: "", LC_ALL: "C", TZ: "UTC"}, input, out, err)
  let status = process.run(plan)?
  Ok({status: status.exit_code()?, stdout: out.read_bytes()?, stderr: err.read_text()?})
}

pure archive_of(format: Str) -> Bytes {
  match format {
    "newc" => GNU_NEWC
    "crc" => GNU_CRC
    "odc" => GNU_ODC
    else => GNU_BIN
  }
}

# The tree the GNU fixtures were made from: a hard link, a symbolic link, an
# empty file, a FIFO, an odd-sized binary file and a name with a space, all with
# one modification time.
proc build_tree(root: Path) [fs, env, error] {
  fp"{root}/dir".mkdir()
  fp"{root}/dir/data.bin".write(b"\x00\x01\x02\xfe\xff\nabc\x00Z")
  fp"{root}/a.txt".write(b"hello\n")
  fp"{root}/a.txt".hardlink(at: fp"{root}/link.txt")
  fp"{root}/sp ace.txt".write(b"spaced\n")
  fp"{root}/sym".symlink(to: p"a.txt")
  if system.uname()?.sysname != "Linux" { fp"{root}/sym".chmod(0o777, follow_symlinks: false) }
  fp"{root}/empty.txt".write(b"")
  fs.mkfifo(fp"{root}/pipe", 0o644)
  fp"{root}/dir".chmod(0o755)
  fp"{root}/dir/data.bin".chmod(0o600)
  fp"{root}/a.txt".chmod(0o644)
  fp"{root}/sp ace.txt".chmod(0o640)
  fp"{root}/empty.txt".chmod(0o644)
  fp"{root}/pipe".chmod(0o644)
  for name in ["dir/data.bin", "a.txt", "sp ace.txt", "empty.txt", "pipe", "dir"] {
    fs.set_times(fp"{root}/{name}", mtime_ns: MTIME_NS)
  }
  fs.set_times(fp"{root}/sym", mtime_ns: MTIME_NS, follow_symlinks: false)
  Ok()
}

test test_cpio_lists_gnu_archives_of_every_format { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-list")?
  for format in ["newc", "crc", "odc", "bin"] {
    let listed = cpio(ctx, root, ["-it", "--quiet"], archive_of(format))?
    assert listed.status == 0, format
    assert listed.stdout == bytes.from_text(NAMES), format
    assert listed.stderr == "", format
  }
  let verbose = cpio(ctx, root, ["-itvn", "--quiet"], GNU_ODC)?
  let lines = verbose.stdout.utf8()?.split("\n")
  assert lines[0] == "drwxr-xr-x   2 1000     1000            0 Feb  3  2001 dir"
  assert lines[1] == "-rw-------   1 1000     1000           11 Feb  3  2001 dir/data.bin"
  assert lines[2] == "-rw-r--r--   2 1000     1000            6 Feb  3  2001 a.txt"
  assert lines[5] == "lrwxrwxrwx   1 1000     1000            5 Feb  3  2001 sym -> a.txt"
  assert lines[7] == "prw-r--r--   1 1000     1000            0 Feb  3  2001 pipe"
}

test test_cpio_extracts_gnu_archives_of_every_format { |ctx|
  for format in ["newc", "crc", "odc", "bin"] {
    let root = test.temp_dir(ctx, name: f"cpio-extract-{format}")?
    let ran = cpio(ctx, root, ["-idm", "--quiet"], archive_of(format))?
    assert ran.status == 0, format
    assert ran.stderr == "", format
    assert fp"{root}/dir/data.bin".read_bytes()? == b"\x00\x01\x02\xfe\xff\nabc\x00Z", format
    assert fp"{root}/sp ace.txt".read_text()? == "spaced\n", format
    assert fp"{root}/empty.txt".read_bytes()? == b"", format
    assert fp"{root}/sym".readlink()? == p"a.txt", format
    let first = fs.stat(fp"{root}/a.txt")?
    let second = fs.stat(fp"{root}/link.txt")?
    assert first.ino == second.ino and first.nlink == 2, format
    assert fp"{root}/a.txt".read_text()? == "hello\n", format
    assert fs.stat(fp"{root}/pipe")?.kind == "fifo", format
    assert fs.stat(fp"{root}/dir/data.bin")?.mode.bit_and(0o777) == 0o600, format
    assert fs.stat(fp"{root}/a.txt")?.mtime_ns == MTIME_NS, format
    assert fs.stat(fp"{root}/dir")?.mtime_ns == MTIME_NS, format
  }
}

test test_cpio_creates_archives_byte_identical_to_gnu { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-create")?
  build_tree(root)
  for format in ["newc", "crc", "odc", "bin"] {
    let ran = cpio(ctx, root, ["-o", "-H", format, "--reproducible", "-R", "1000:1000", "--quiet"], bytes.from_text(NAMES))?
    assert ran.status == 0, format
    assert ran.stderr == "", format
    # GNU pads to 512-byte blocks; the fixture keeps only the part up to the trailer.
    let expected = archive_of(format)
    assert ran.stdout[0..expected.len()] == expected, format
    assert ran.stdout.len() % 512 == 0, format
    assert is_zero_tail(ran.stdout, expected.len()), format
  }
}

pure is_zero_tail(data: Bytes, from: Int) -> Bool {
  for index in range(from, data.len()) {
    return false when data.byte_at(index) != 0
  }
  true
}

test test_cpio_round_trips_through_every_format { |ctx|
  let _ = test.temp_dir(ctx, name: "cpio-roundtrip")?
  let source = test.temp_dir(ctx, name: "cpio-roundtrip-src")?
  let every_byte = collect {
    for value in range(256) { yield value }
  }
  fp"{source}/all bytes".write(bytes.from_ints(every_byte)?)
  fp"{source}/line\nbreak".write(b"newline in the name")
  fp"{source}/odd".write(b"123")
  fp"{source}/dir".mkdir()
  fp"{source}/dir/-dash".write(b"x")
  let names = b"all bytes\0line\nbreak\0odd\0dir\0dir/-dash\0"
  for format in ["newc", "crc", "odc", "bin"] {
    let packed_archive = cpio(ctx, source, ["-o0", "-H", format, "--quiet"], names)?
    assert packed_archive.status == 0, format
    let out = test.temp_dir(ctx, name: f"cpio-roundtrip-{format}")?
    let ran = cpio(ctx, out, ["-id", "--quiet"], packed_archive.stdout)?
    assert ran.status == 0, format
    assert fp"{out}/all bytes".read_bytes()? == bytes.from_ints(every_byte)?, format
    assert fp"{out}/line\nbreak".read_bytes()? == b"newline in the name", format
    assert fp"{out}/odd".read_bytes()? == b"123", format
    assert fp"{out}/dir/-dash".read_bytes()? == b"x", format
    let listed = cpio(ctx, out, ["-it0", "--quiet"], packed_archive.stdout)?
    assert listed.stdout == names, format
  }
}

test test_cpio_creates_block_padded_archives_and_counts_blocks { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-blocks")?
  fp"{root}/f".write(b"data")
  let plain = cpio(ctx, root, ["-o", "-H", "newc"], b"f\n")?
  assert plain.stdout.len() == 512
  assert plain.stderr == "1 block\n"
  let big = cpio(ctx, root, ["-oB", "-H", "newc"], b"f\n")?
  assert big.stdout.len() == 5120
  assert big.stderr == "1 block\n"
  let sized = cpio(ctx, root, ["-o", "-H", "newc", "--block-size=3"], b"f\n")?
  assert sized.stdout.len() == 1536
  let bytes_io = cpio(ctx, root, ["-o", "-H", "newc", "-C", "100"], b"f\n")?
  assert bytes_io.stdout.len() == 300
  assert bytes_io.stderr == "3 blocks\n"
  let quiet = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"f\n")?
  assert quiet.stderr == ""
  let listed = cpio(ctx, root, ["-it"], plain.stdout)?
  assert listed.stderr == "1 block\n"
  let listed_big = cpio(ctx, root, ["-it", "-B"], big.stdout)?
  assert listed_big.stderr == "1 block\n"
  # The trailing padding of an packed_archive counts as input only up to the block
  # holding the trailer.
  let many = cpio(ctx, root, ["-it", "-C", "64"], plain.stdout)?
  assert many.stderr == "8 blocks\n"
}

test test_cpio_default_format_is_binary_and_c_means_odc { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-defaults")?
  fp"{root}/f".write(b"data")
  let default_format = cpio(ctx, root, ["-o", "--quiet"], b"f\n")?
  assert default_format.stdout[..2] == b"\xc7\x71"
  let portable = cpio(ctx, root, ["-oc", "--quiet"], b"f\n")?
  assert portable.stdout[..6] == b"070707"
  let crc = cpio(ctx, root, ["-o", "-H", "CRC", "--quiet"], b"f\n")?
  assert crc.stdout[..6] == b"070702"
  let reversed = cpio(ctx, root, ["-o", "-H", "newc", "-c"], b"f\n")?
  assert reversed.status == 2
  assert "Archive format multiply defined" in reversed.stderr
}

test test_cpio_deferred_hard_links_in_newc { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-links")?
  fp"{root}/one".write(b"shared")
  fp"{root}/one".hardlink(at: fp"{root}/two")
  fp"{root}/one".hardlink(at: fp"{root}/three")
  # Only two of three links are named: the first listed carries the data.
  let partial = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"two\none\n")?
  let listed = cpio(ctx, root, ["-itvn", "--quiet"], partial.stdout)?
  let lines = listed.stdout.utf8()?.split("\n")
  assert lines[0].ends_with(" one") and "          0 " in lines[0]
  assert lines[1].ends_with(" two") and "          6 " in lines[1]
  # All three: the data goes with the last link, earlier names have no data and
  # are written newest first.
  let all = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"one\ntwo\nthree\n")?
  let all_listed = cpio(ctx, root, ["-itv", "-n", "--quiet"], all.stdout)?
  let all_lines = all_listed.stdout.utf8()?.split("\n")
  assert "          0 " in all_lines[0] and all_lines[0].ends_with(" two")
  assert "          0 " in all_lines[1] and all_lines[1].ends_with(" one")
  assert "          6 " in all_lines[2] and all_lines[2].ends_with(" three")
  let out = test.temp_dir(ctx, name: "cpio-links-out")?
  let ran = cpio(ctx, out, ["-idv"], all.stdout)?
  assert ran.status == 0
  assert ran.stderr == "two\none\ncpio: three linked to one\ncpio: three linked to two\nthree\n1 block\n"
  let a = fs.stat(fp"{out}/one")?
  let b = fs.stat(fp"{out}/two")?
  let c = fs.stat(fp"{out}/three")?
  assert a.ino == b.ino and b.ino == c.ino and a.nlink == 3
  assert fp"{out}/one".read_text()? == "shared"
}

test test_cpio_pass_through_copies_tree_and_keeps_links { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-pass")?
  let source = fp"{root}/src"
  source.mkdir()
  build_tree(source)
  let ran = cpio(ctx, source, ["-pdm", "--quiet", "../dest"], bytes.from_text(NAMES))?
  assert ran.status == 0
  assert ran.stderr == ""
  let dest = fp"{root}/dest"
  assert fp"{dest}/sp ace.txt".read_text()? == "spaced\n"
  assert fp"{dest}/sym".readlink()? == p"a.txt"
  assert fs.stat(fp"{dest}/a.txt")?.ino == fs.stat(fp"{dest}/link.txt")?.ino
  assert fs.stat(fp"{dest}/pipe")?.kind == "fifo"
  assert fs.stat(fp"{dest}/a.txt")?.mtime_ns == MTIME_NS
  let counted = cpio(ctx, source, ["-pd", "../dest2"], bytes.from_text(NAMES))?
  assert counted.stderr == "1 block\n"
  let linked = cpio(ctx, source, ["-pdl", "../dest3"], bytes.from_text(NAMES))?
  assert linked.stderr == "0 blocks\n"
  assert fs.stat(fp"{root}/dest3/a.txt")?.ino == fs.stat(fp"{source}/a.txt")?.ino
}

test test_cpio_extraction_policies { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-policy")?
  let packed_archive = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"")?
  assert packed_archive.status == 0
  # A name needs its directory: without -d the extraction fails and says so.
  let source = test.temp_dir(ctx, name: "cpio-policy-src")?
  fp"{source}/deep".mkdir()
  fp"{source}/deep/file".write(b"content")
  let packed = cpio(ctx, source, ["-o", "-H", "newc", "--quiet"], b"deep/file\n")?
  let out = test.temp_dir(ctx, name: "cpio-policy-out")?
  let refused = cpio(ctx, out, ["-i"], packed.stdout)?
  assert refused.status == 2
  assert "deep/file: Cannot open: No such file or directory" in refused.stderr
  let made = cpio(ctx, out, ["-id", "--quiet"], packed.stdout)?
  assert made.status == 0
  assert fp"{out}/deep/file".read_text()? == "content"
  # An existing file that is not older stays, with GNU's message and status 0.
  fp"{out}/deep/file".write(b"local")
  let kept = cpio(ctx, out, ["-id", "--quiet"], packed.stdout)?
  assert kept.status == 0
  assert "deep/file not created: newer or same age version exists" in kept.stderr
  assert fp"{out}/deep/file".read_text()? == "local"
  let forced = cpio(ctx, out, ["-idu", "--quiet"], packed.stdout)?
  assert fp"{out}/deep/file".read_text()? == "content"
  assert forced.stderr == ""
}

test test_cpio_patterns_select_and_exclude_names { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-patterns")?
  for format in ["newc", "odc"] {
    let packed_archive = archive_of(format)
    let star = cpio(ctx, root, ["-it", "--quiet", "dir/*"], packed_archive)?
    assert star.stdout == b"dir/data.bin\n"
    let question = cpio(ctx, root, ["-it", "--quiet", "?.txt", "s*"], packed_archive)?
    assert question.stdout == b"a.txt\nsp ace.txt\nsym\n"
    let bracket = cpio(ctx, root, ["-it", "--quiet", "[a-b].txt"], packed_archive)?
    assert bracket.stdout == b"a.txt\n"
    let excluded = cpio(ctx, root, ["-itf", "--quiet", "*.txt", "dir*", "s*"], packed_archive)?
    assert excluded.stdout == b"pipe\n"
    fp"{root}/patterns".write("a.txt\nlink.txt\n")
    let from_file = cpio(ctx, root, ["-it", "--quiet", "-E", "patterns", "pipe"], packed_archive)?
    assert from_file.stdout == b"a.txt\nlink.txt\npipe\n"
  }
  let out = test.temp_dir(ctx, name: "cpio-patterns-out")?
  let _ = cpio(ctx, out, ["-idv", "link.txt"], GNU_NEWC)?
  # Skipping the first link must not lose the data carried by the second.
  assert fp"{out}/link.txt".read_text()? == "hello\n"
  assert ! fp"{out}/a.txt".exists()?
}

test test_cpio_absolute_names_and_no_absolute_filenames { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-absolute")?
  fp"{root}/inner".mkdir()
  fp"{root}/inner/file".write(b"in")
  let names = f"{root}/inner/file\n"
  let packed = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], bytes.from_text(names))?
  let listed = cpio(ctx, root, ["-it", "--quiet"], packed.stdout)?
  assert listed.stdout == bytes.from_text(names)
  let out = test.temp_dir(ctx, name: "cpio-absolute-out")?
  let ran = cpio(ctx, out, ["-id", "--no-absolute-filenames"], packed.stdout)?
  assert ran.status == 0
  assert "Removing leading `/' from member names" in ran.stderr
  let relative = f"{root}/inner/file".byte_slice(1)
  assert fp"{out}/{relative}".read_text()? == "in"
  # Without the option the archived absolute name is used as it is.
  fp"{root}/inner/file".remove()
  let _ = cpio(ctx, out, ["-id", "--quiet", "--absolute-filenames"], packed.stdout)?
  assert fp"{root}/inner/file".read_text()? == "in"
  # ".." components are cut together with everything before them.
  let dots = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"inner/../inner/file\n")?
  let cut = cpio(ctx, out, ["-it", "--no-absolute-filenames", "--quiet"], dots.stdout)?
  assert cut.stdout == b"inner/file\n"
}

test test_cpio_verbose_names_directory_and_archive_files { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-files")?
  let source = test.temp_dir(ctx, name: "cpio-files-src")?
  fp"{source}/a".write(b"A")
  fp"{source}/b".write(b"B")
  let made = cpio(ctx, root, ["-ov", "-D", f"{source}", "-H", "odc", "-O", "out.cpio"], b"a\nb\n")?
  assert made.status == 0
  assert made.stdout == b""
  assert made.stderr == "a\nb\n1 block\n"
  assert fp"{root}/out.cpio".read_bytes()?.len() == 512
  let listed = cpio(ctx, root, ["-it", "-I", "out.cpio", "--quiet"])?
  assert listed.stdout == b"a\nb\n"
  let out = fp"{root}/target"
  let extracted = cpio(ctx, root, ["-id", "-D", f"{out}", "-F", "out.cpio", "--quiet"])?
  assert extracted.status == 0
  assert fp"{out}/b".read_text()? == "B"
  let dots = cpio(ctx, root, ["-iV", "-D", f"{out}", "-F", "out.cpio", "-u", "--quiet"])?
  assert dots.stderr == "..\n"
}

test test_cpio_append_adds_to_an_archive { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-append")?
  fp"{root}/one".write(b"1")
  fp"{root}/two".write(b"22")
  fp"{root}/three".write(b"333")
  for format in ["newc", "odc", "bin", "crc"] {
    let name = f"{format}.cpio"
    let first = cpio(ctx, root, ["-o", "-H", format, "-O", name, "--quiet"], b"one\n")?
    assert first.status == 0, format
    let second = cpio(ctx, root, ["-oA", "-H", format, "-F", name, "--quiet"], b"two\nthree\n")?
    assert second.status == 0, format
    let listed = cpio(ctx, root, ["-it", "-F", name, "--quiet"])?
    assert listed.stdout == b"one\ntwo\nthree\n", format
    assert fp"{root}/{name}".read_bytes()?.len() % 512 == 0, format
  }
  let missing = cpio(ctx, root, ["-oA", "-O", "absent.cpio"], b"one\n")?
  assert missing.status == 2
  assert "Cannot open" in missing.stderr
  let unnamed = cpio(ctx, root, ["-oA"], b"one\n")?
  assert unnamed.status == 2
  assert "--append is used but no archive file name is given" in unnamed.stderr
}

test test_cpio_to_stdout_and_swapped_data { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-swap")?
  fp"{root}/word".write(b"abcdefgh")
  let packed_archive = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"word\n")?
  let plain = cpio(ctx, root, ["-i", "--to-stdout", "--quiet"], packed_archive.stdout)?
  assert plain.stdout == b"abcdefgh"
  assert cpio(ctx, root, ["-i", "--to-stdout", "-s", "--quiet"], packed_archive.stdout)?.stdout == b"badcfehg"
  assert cpio(ctx, root, ["-i", "--to-stdout", "-S", "--quiet"], packed_archive.stdout)?.stdout == b"cdabghef"
  assert cpio(ctx, root, ["-i", "--to-stdout", "-b", "--quiet"], packed_archive.stdout)?.stdout == b"dcbahgfe"
  let named = cpio(ctx, root, ["-i", "--to-stdout", "--quiet", "nomatch"], packed_archive.stdout)?
  assert named.stdout == b""
  fp"{root}/seven".write(b"abcdefg")
  let odd = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"seven\n")?
  let refused = cpio(ctx, root, ["-i", "--to-stdout", "-s", "--quiet"], odd.stdout)?
  assert refused.stdout == b"abcdefg"
  assert "cannot swap bytes of seven: odd number of bytes" in refused.stderr
  let out = test.temp_dir(ctx, name: "cpio-swap-out")?
  let _ = cpio(ctx, out, ["-id", "-b", "--quiet"], packed_archive.stdout)?
  assert fp"{out}/word".read_bytes()? == b"dcbahgfe"
}

test test_cpio_checks_crc_checksums { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-crc")?
  fp"{root}/data".write(b"checksummed")
  let packed_archive = cpio(ctx, root, ["-o", "-H", "crc", "--quiet"], b"data\n")?
  let good = cpio(ctx, root, ["-i", "--only-verify-crc", "--quiet"], packed_archive.stdout)?
  assert good.status == 0
  assert good.stderr == ""
  let listed = cpio(ctx, root, ["-iv", "--only-verify-crc", "--quiet"], packed_archive.stdout)?
  assert listed.stderr == "data\n"
  var damaged = packed_archive.stdout
  # The data starts after the 110-byte header and the 5-byte name, padded to 4.
  let at = 116
  damaged = bytes.concat([damaged[..at], b"X", damaged[at + 1..]])
  let bad = cpio(ctx, root, ["-i", "--only-verify-crc", "--quiet"], damaged)?
  assert bad.status == 0
  assert "data: checksum error (0x" in bad.stderr
  assert "should be 0x" in bad.stderr
}

test test_cpio_usage_errors_and_exit_statuses { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-usage")?
  let none = cpio(ctx, root, [])?
  assert none.status == 2
  assert none.stderr == "cpio: You must specify one of -oipt options.\nTry 'cpio --help' or 'cpio --usage' for more information.\n"
  let twice = cpio(ctx, root, ["-io"])?
  assert twice.stderr.starts_with("cpio: Mode already defined\n")
  let unknown = cpio(ctx, root, ["-x"])?
  assert unknown.status == 64
  assert unknown.stderr.starts_with("cpio: invalid option -- 'x'\nTry ")
  let long_unknown = cpio(ctx, root, ["--bogus"])?
  assert long_unknown.status == 64
  assert long_unknown.stderr.starts_with("cpio: unrecognized option '--bogus'\n")
  let ambiguous = cpio(ctx, root, ["--ver"])?
  assert ambiguous.stderr.starts_with("cpio: option '--ver' is ambiguous; possibilities: '--verbose' '--version'\n")
  let missing_value = cpio(ctx, root, ["-i", "-F"])?
  assert missing_value.stderr.starts_with("cpio: option requires an argument -- 'F'\n")
  let bad_format = cpio(ctx, root, ["-o", "-H", "zip"])?
  assert bad_format.status == 2
  assert bad_format.stderr.starts_with("cpio: invalid archive format `zip'; valid formats are:\ncrc newc odc bin ustar tar (all-caps also recognized)\n")
  let meaningless = cpio(ctx, root, ["-o", "-d"])?
  assert meaningless.stderr.starts_with("cpio: --make-directories is meaningless with --create\n")
  let bad_block = cpio(ctx, root, ["-i", "--block-size=0"])?
  assert bad_block.stderr.starts_with("cpio: invalid block size\n")
  let help = cpio(ctx, root, ["--help"])?
  assert help.status == 0
  assert help.stdout.utf8()?.starts_with("Usage: cpio [OPTION...] [destination-directory]\n")
  let version = cpio(ctx, root, ["--version"])?
  assert version.stdout.utf8()?.starts_with("cpio (")
}

test test_cpio_reports_bad_archives { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-bad")?
  let garbage = cpio(ctx, root, ["-t"], b"not an packed_archive at all\n")?
  assert garbage.status == 2
  assert garbage.stderr == "cpio: premature end of archive\n"
  let empty = cpio(ctx, root, ["-t"], b"")?
  assert empty.stderr == "cpio: premature end of archive\n"
  let cut = cpio(ctx, root, ["-t"], GNU_NEWC[..200])?
  assert cut.status == 2
  assert cut.stdout == b"dir\n"
  assert cut.stderr == "cpio: premature end of file\n"
  let junk = cpio(ctx, root, ["-t", "--quiet"], bytes.concat([b"JUNK", GNU_ODC]))?
  assert junk.status == 0
  assert junk.stderr == "cpio: warning: skipped 4 bytes of junk\n"
  assert junk.stdout == bytes.from_text(NAMES)
  let missing = cpio(ctx, root, ["-it", "-I", "nowhere.cpio"])?
  assert missing.status == 2
  assert missing.stderr == "cpio: Cannot open nowhere.cpio: No such file or directory\n"
  let absent = cpio(ctx, root, ["-o", "--quiet"], b"nonexistent\n\nf\n")?
  assert absent.status == 2
  assert "cpio: nonexistent: Cannot stat: No such file or directory\n" in absent.stderr
  assert "cpio: blank line ignored\n" in absent.stderr
}

# Swaps the bytes of each 16-bit word in data[from, from + length).
pure swap_words(data: Bytes, from: Int, length: Int) -> Bytes {
  var out = [data.byte_at(index) ?? 0 for index in range(data.len())]
  var word = from
  while word < from + length {
    out[word] = data.byte_at(word + 1) ?? 0
    out[word + 1] = data.byte_at(word) ?? 0
    word += 2
  }
  bytes.from_ints(out) ?? data
}

test test_cpio_reads_reversed_byte_order_binary_archives { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-reverse")?
  fp"{root}/ab".write(b"wxyz")
  let native = cpio(ctx, root, ["-o", "-H", "bin", "--quiet"], b"ab\n")?
  # Two 26-byte headers (file and trailer) with a 4-byte name and 4 bytes of
  # data between them, as written by a machine of the other byte order.
  let reversed = swap_words(native.stdout, 0, 26) |> swap_words(_, 34, 26)
  let listed = cpio(ctx, root, ["-it", "--quiet"], reversed)?
  assert listed.status == 0
  assert listed.stdout == b"ab\n"
  assert listed.stderr == "cpio: warning: archive header has reverse byte-order\n"
  let out = test.temp_dir(ctx, name: "cpio-reverse-out")?
  let ran = cpio(ctx, out, ["-id", "--quiet"], reversed)?
  assert ran.status == 0
  assert fp"{out}/ab".read_bytes()? == b"wxyz"
}

test test_cpio_rename_batch_file_renames_or_skips_members { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-rename")?
  fp"{root}/a".write(b"A")
  fp"{root}/b".write(b"B")
  let both = cpio(ctx, root, ["-oH", "odc", "--quiet"], b"a\nb\n")?
  fp"{root}/names".write("first\n\n")
  let out = test.temp_dir(ctx, name: "cpio-rename-out")?
  let ran = cpio(ctx, out, ["-iv", "--rename-batch-file", f"{root}/names"], both.stdout)?
  assert ran.status == 0
  assert ran.stderr == "first\n1 block\n"
  assert fp"{out}/first".read_text()? == "A"
  assert ! fp"{out}/a".exists()?
  assert ! fp"{out}/b".exists()?
}

test test_cpio_directories_keep_modes_and_times { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-dirs")?
  let source = fp"{root}/src"
  source.mkdir()
  fp"{source}/closed".mkdir()
  fp"{source}/closed/file".write(b"inside")
  fp"{source}/closed".chmod(0o555)
  fs.set_times(fp"{source}/closed", mtime_ns: MTIME_NS)
  let packed_archive = cpio(ctx, source, ["-o", "-H", "newc", "--quiet"], b"closed\nclosed/file\n")?
  fp"{source}/closed".chmod(0o755)
  let out = test.temp_dir(ctx, name: "cpio-dirs-out")?
  let ran = cpio(ctx, out, ["-idm", "--quiet"], packed_archive.stdout)?
  assert ran.status == 0
  # The directory is finished after its contents, so it can be read-only.
  assert fs.stat(fp"{out}/closed")?.mode.bit_and(0o777) == 0o555
  assert fs.stat(fp"{out}/closed")?.mtime_ns == fs.stat(fp"{source}/closed")?.mtime_ns
  assert fp"{out}/closed/file".read_text()? == "inside"
  fp"{out}/closed".chmod(0o755)
}

test test_cpio_owner_option_and_header_truncation_warnings { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-owner")?
  fp"{root}/f".write(b"x")
  let owned = cpio(ctx, root, ["-o", "-H", "newc", "-R", "7:8", "--quiet"], b"f\n")?
  let listed = cpio(ctx, root, ["-itvn", "--quiet"], owned.stdout)?
  assert "     7        8 " in listed.stdout as Str or " 7        8 " in listed.stdout as Str
  let wide = cpio(ctx, root, ["-o", "-H", "bin", "-R", "70000:1", "--renumber-inodes", "--quiet"], b"f\n")?
  assert wide.stderr == ""
  let warned = cpio(ctx, root, ["-o", "-H", "bin", "-R", "70000:1", "-W", "truncate", "--renumber-inodes", "--quiet"], b"f\n")?
  assert warned.stderr == "cpio: f: truncating uid\n"
  assert warned.stdout == wide.stdout
  let none = cpio(ctx, root, ["-o", "-H", "bin", "-R", "70000:1", "-W", "all", "-W", "none", "--quiet"], b"f\n")?
  assert none.stderr == ""
  let refused = cpio(ctx, root, ["-i", "--no-preserve-owner", "-R", "1"])?
  assert refused.status == 2
  assert refused.stderr.starts_with("cpio: --owner cannot be used with --no-preserve-owner\n")
  let unknown = cpio(ctx, root, ["-i", "-R", "no-such-user-here:"])?
  assert unknown.stderr.starts_with("cpio: no-such-user-here:: invalid user\n")
}

test test_cpio_unsupported_features_fail_explicitly { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-unsupported")?
  for args in [["-o", "-H", "tar"], ["-o", "-H", "ustar"], ["-o", "-M", "next"], ["-o", "--rsh-command=ssh"]] {
    let ran = cpio(ctx, root, args)?
    assert ran.status == 64, args.join(" ")
    assert "not supported" in ran.stderr, args.join(" ")
  }
  let remote = cpio(ctx, root, ["-o", "-O", "host:archive"], b"")?
  assert remote.status == 2
  assert remote.stderr == "cpio: host:archive: remote archives are not supported\n"
  fp"{root}/colon:name".write(b"")
  let local = cpio(ctx, root, ["-o", "--force-local", "-O", "colon:name", "--quiet"], b"")?
  assert local.status == 0
  let tarball = bytes.concat([bytes.zero(257)?, b"ustar\x0000", bytes.zero(512 - 264)?])
  let tar = cpio(ctx, root, ["-t"], tarball)?
  assert tar.status == 2
  assert tar.stderr == "cpio: tar and ustar archives are not supported\n"
}

test test_cpio_sparse_extraction_and_symlink_targets { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-sparse")?
  let hole = bytes.zero(1048576)?
  fp"{root}/holey".write(bytes.concat([b"head", hole, b"tail"]))
  fp"{root}/dotted".symlink(to: p"./holey")
  let packed_archive = cpio(ctx, root, ["-o", "-H", "newc", "--quiet"], b"holey\ndotted\n")?
  let out = test.temp_dir(ctx, name: "cpio-sparse-out")?
  let ran = cpio(ctx, out, ["-id", "--sparse", "--quiet"], packed_archive.stdout)?
  assert ran.status == 0
  assert fp"{out}/holey".read_bytes()? == fp"{root}/holey".read_bytes()?
  let probe = fp"{out}/sparse-probe"
  let _ = fs.copy_file(fp"{root}/holey", probe, sparse: "always")?
  let probe_meta = probe.metadata()?
  let sparse_supported = probe_meta.blocks_512 * 512 < probe_meta.size
  # A leading "./" is dropped from a symbolic link target when archiving.
  assert fp"{out}/dotted".readlink()? == p"holey"
  let dereferenced = cpio(ctx, root, ["-o", "-L", "-H", "newc", "--quiet"], b"dotted\n")?
  let listed = cpio(ctx, root, ["-itvn", "--quiet"], dereferenced.stdout)?
  assert listed.stdout.utf8()?.starts_with("-rw")
  if ! sparse_supported { test.skip("the filesystem allocates the holes of a sparse copy"); return }
  assert fs.stat(fp"{out}/holey")?.blocks_512 < 100
}

test test_cpio_name_lists_ignore_blank_lines_and_report_missing_files { |ctx|
  let root = test.temp_dir(ctx, name: "cpio-names")?
  fp"{root}/one".write(b"1")
  let ran = cpio(ctx, root, ["-o", "-H", "newc", "--quiet", "-v"], b"one\n\nmissing\none\n")?
  assert ran.status == 2
  assert ran.stderr == "one\ncpio: blank line ignored\ncpio: missing: Cannot stat: No such file or directory\none\n"
  let listed = cpio(ctx, root, ["-it", "--quiet"], ran.stdout)?
  assert listed.stdout == b"one\none\n"
  let null_terminated = cpio(ctx, root, ["-o0", "-H", "newc", "--quiet"], b"one\0missing\0")?
  assert null_terminated.status == 2
  assert "cpio: missing: Cannot stat" in null_terminated.stderr
}

type Member = {name: Str, mode: Int, ino: Int, nlink: Int, body: Str}

pure digits(value: Int, base: Int, width: Int) -> Str {
  var text = ""
  var left = value
  for _ in range(width) {
    text = "0123456789ABCDEF".byte_slice(left % base, length: 1) + text
    left /= base
  }
  text
}

# A newc archive of members GNU cpio itself would not write in this order.
proc crafted(members: List[Member]) [error] -> Result[Bytes] {
  let chunks = collect {
    for member in [@members, {name: "TRAILER!!!", mode: 0, ino: 0, nlink: 1, body: ""}] {
      let size = member.body.byte_len()
      let name_size = member.name.byte_len() + 1
      var header = "070701"
      for value in [member.ino, member.mode, 0, 0, member.nlink, 981173106, size, 0, 0, 0, 0, name_size, 0] { header += digits(value, 16, 8) }
      yield @[bytes.from_text(header + member.name + "\0"), bytes.zero((4 - (110 + name_size) % 4) % 4)?]
      yield @[bytes.from_text(member.body), bytes.zero((4 - size % 4) % 4)?]
    }
  }
  Ok(bytes.concat(chunks))
}

test test_cpio_extraction_stays_below_the_destination { |ctx|
  let outside = test.temp_dir(ctx, name: "cpio-outside")?
  fp"{outside}/secret".write("secret")
  outside.chmod(0o700)
  let link = Member(name: "link", mode: 0o120777, ino: 1, nlink: 1, body: outside.display())
  let directory = Member(name: "link", mode: 0o040777, ino: 2, nlink: 2, body: "")
  let attacks: List[List[Member]] = [
    [link, {name: "link/planted", mode: 0o100644, ino: 3, nlink: 1, body: "planted"}],
    [link, {name: "link/planted", mode: 0o040777, ino: 3, nlink: 2, body: ""}],
    [link, directory],
    [link, {...directory, name: "link/."}],
    [link, {name: "link/secret", mode: 0o100644, ino: 3, nlink: 2, body: "taken"}, {name: "stolen", mode: 0o100644, ino: 3, nlink: 2, body: "taken"}],
    [{name: "link/planted", mode: 0o100644, ino: 3, nlink: 2, body: ""}, link, {name: "data", mode: 0o100644, ino: 3, nlink: 2, body: "data"}],
    [{name: "link/planted", mode: 0o100644, ino: 3, nlink: 2, body: ""}, link],
    [{name: "link", mode: 0o100644, ino: 3, nlink: 2, body: ""}, {...link, body: f"{outside}/secret"}],
    [{...directory, mode: 0o040577}, link],
    [{...link, body: "missing"}, {name: "link/planted", mode: 0o100644, ino: 3, nlink: 1, body: "planted"}],
    [{...link, name: "s", body: "."}, {...link, body: f"s/../{outside.name()}"}, {name: "link/planted", mode: 0o100644, ino: 3, nlink: 1, body: "planted"}],
    [link, {...link, name: "again", body: "link"}, {...directory, name: "again/planted"}],
  ]
  for index in range(attacks.len()) {
    for replace in [false, true] {
      let extra = if replace { ["-u"] } else { [] }
      let replaced = index == 2 and replace
      let expected = if replaced or (index == 8 and ! replace) { 0 } else { 2 }
      let out = test.temp_dir(ctx, name: "cpio-attack")?
      let ran = cpio(ctx, out, ["-id", "--quiet", @extra], crafted(attacks[index])?)?
      assert ran.status == expected, f"attack {index} {replace}: {ran.stderr}"
      assert [entry.path.name() for entry in fs.children(outside)?] == ["secret"], f"attack {index} {replace}"
      assert fp"{outside}/secret".read_text()? == "secret"
      assert fs.stat(fp"{outside}/secret")?.nlink == 1
      assert fs.stat(outside)?.mode.bit_and(0o7777) == 0o700, f"attack {index} {replace}"
      if index < 5 { assert fp"{out}/link".is_symlink()? == ! replaced, f"attack {index} {replace}" }
    }
  }
}

test test_cpio_extracts_ordinary_links_modes_and_times { |ctx|
  let packed = crafted([
    {name: "d", mode: 0o040555, ino: 1, nlink: 2, body: ""},
    {name: "d/file", mode: 0o100640, ino: 2, nlink: 2, body: ""},
    {name: "d/near", mode: 0o120777, ino: 3, nlink: 1, body: "file"},
    {name: "e/up", mode: 0o120777, ino: 4, nlink: 1, body: "../d/file"},
    {name: "./hard", mode: 0o100640, ino: 2, nlink: 2, body: "data"},
  ])?
  for extra in [[], ["--no-absolute-filenames"]] {
    let out = test.temp_dir(ctx, name: "cpio-ordinary")?
    let ran = cpio(ctx, out, ["-idm", "--quiet", @extra], packed)?
    assert ran.status == 0, ran.stderr
    assert fp"{out}/d/near".read_text()? == "data"
    assert fp"{out}/e/up".read_text()? == "data"
    assert fs.stat(fp"{out}/hard")?.ino == fs.stat(fp"{out}/d/file")?.ino
    assert fs.stat(fp"{out}/d")?.mode.bit_and(0o7777) == 0o555
    assert fs.stat(fp"{out}/d")?.mtime_ns == MTIME_NS
    fp"{out}/d".chmod(0o755)
  }
}

test test_cpio_follows_directory_links_inside_the_destination { |ctx|
  let members: List[Member] = [
    {name: "lib/foo", mode: 0o100640, ino: 3, nlink: 2, body: ""},
    {name: "lib/sub", mode: 0o040550, ino: 4, nlink: 2, body: ""},
    {name: "lib/sub/hard", mode: 0o100640, ino: 3, nlink: 2, body: "data"},
  ]
  for existing in ["", "usr/lib", "s/../usr/lib", "absolute"] {
    let out = test.temp_dir(ctx, name: "cpio-merged")?
    var packed = members
    if existing == "" {
      packed = [{name: "usr/lib", mode: 0o040755, ino: 1, nlink: 2, body: ""}, {name: "lib", mode: 0o120777, ino: 2, nlink: 1, body: "usr/lib"}, @members]
    } else {
      fp"{out}/usr/lib".mkdir()
      fp"{out}/s".symlink(to: p"usr")
      fp"{out}/lib".symlink(to: if existing == "absolute" { fp"{out}/usr/lib" } else { fp"{existing}" })
    }
    let ran = cpio(ctx, out, ["-id", "--quiet"], crafted(packed)?)?
    assert ran.status == 0, f"{existing}: {ran.stderr}"
    assert fp"{out}/lib".is_symlink()?, existing
    assert fp"{out}/usr/lib/foo".read_text()? == "data", existing
    assert fs.stat(fp"{out}/usr/lib/sub")?.mode.bit_and(0o7777) == 0o550, existing
    assert fs.stat(fp"{out}/usr/lib/sub/hard")?.ino == fs.stat(fp"{out}/usr/lib/foo")?.ino, existing
    fp"{out}/usr/lib/sub".chmod(0o750)
  }
}
