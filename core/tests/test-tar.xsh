test test_tar_create_list_extract { |ctx|
  let root = test.temp_dir(ctx, name: "tar-src")?
  fp"{root}/file.txt".write("tar payload")
  fp"{root}/other.txt".write("other payload")
  let tarball = test.temp_path(ctx, name: "archive.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -cf $tarball -C $root .
  let listed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tf $tarball
  assert "file.txt" in listed
  let filtered = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tf $tarball file.txt
  assert "file.txt" in filtered
  assert ! ("other.txt" in filtered)
  let out = test.temp_dir(ctx, name: "tar-out")?
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $out
  assert "tar payload" in fp"{out}/file.txt".read_text()?
  let selected = test.temp_dir(ctx, name: "tar-selected")?
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $selected file.txt
  assert "tar payload" in fp"{selected}/file.txt".read_text()?
  assert ! fp"{selected}/other.txt".exists()?
  let err = test.temp_path(ctx, name: "tar.err")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $out 2> $err
  assert ! status.exited_with(0)
  assert "destination exists" in err.read_text()?
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- --overwrite -xf $tarball -C $out
}

test test_tar_bundled_letters_without_dash_and_stdin_archive { |ctx|
  let root = test.temp_dir(ctx, name: "tar-bundled")?
  fp"{root}/one.txt".write("one")
  let tarball = test.temp_path(ctx, name: "bundled.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- cf $tarball -C $root one.txt
  let listed_text = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- tf $tarball
  assert listed_text == "one.txt\n"
  let piped_text = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- tf - < $tarball
  assert piped_text == "one.txt\n"
}

test test_tar_extract_to_stdout_writes_regular_file_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "tar-stdout-src")?
  fp"{root}/data.txt".write("payload\n")
  let tarball = test.temp_path(ctx, name: "stdout.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -cf $tarball -C $root data.txt
  let listed_text = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xOf $tarball
  assert listed_text == "payload\n"
}

test test_tar_exclude_list_skips_named_members_and_their_subtree { |ctx|
  let root = test.temp_dir(ctx, name: "tar-exclude-src")?
  fp"{root}/a.txt".write("a")
  fp"{root}/b.txt".write("b")
  let sub = fp"{root}/sub"
  sub.mkdir()
  fp"{sub}/c.txt".write("c")
  let tarball = test.temp_path(ctx, name: "exclude.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -cf $tarball -C $root .
  let exclude = test.temp_path(ctx, name: "exclude.list")
  exclude.write("b.txt\nsub\n")
  let out = test.temp_dir(ctx, name: "tar-exclude-out")?
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $out -X $exclude
  assert fp"{out}/a.txt".exists()?
  assert ! fp"{out}/b.txt".exists()?
  assert ! fp"{out}/sub".exists()?
  let listed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tf $tarball -X $exclude
  assert "a.txt" in listed
  assert ! ("b.txt" in listed)
  assert ! ("c.txt" in listed)
}

test test_tar_empty_input_is_short_read_and_zero_blocks_are_empty { |ctx|
  let empty = test.temp_path(ctx, name: "empty.tar")
  empty.write(b"")
  let err = test.temp_path(ctx, name: "empty.err")
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $empty 2> $err
  assert status.exited_with(1)
  assert err.read_text()? == "tar: short read\n"
  let zeros = test.temp_path(ctx, name: "zeros.tar")
  zeros.write(bytes.zero(1024)?)
  let listed_text = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tf $zeros
  assert listed_text == ""
}

test test_tar_missing_member_and_mode_errors { |ctx|
  let root = test.temp_dir(ctx, name: "tar-errors-src")?
  fp"{root}/one.txt".write("one")
  let tarball = test.temp_path(ctx, name: "errors.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -cf $tarball -C $root one.txt
  let err = test.temp_path(ctx, name: "errors.err")
  let missing = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball nothere 2> $err
  assert missing.exited_with(1)
  assert err.read_text()? == "tar: nothere: Not found in archive\n"
  let two = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tx -f $tarball 2> $err
  assert two.exited_with(1)
  assert "You may not specify more than one" in err.read_text()?
  let none = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -f $tarball 2> $err
  assert none.exited_with(1)
  assert "You must specify one of" in err.read_text()?
}

test test_tar_keep_and_strip_components_on_extract { |ctx|
  let root = test.temp_dir(ctx, name: "tar-keep-src")?
  let sub = fp"{root}/top"
  sub.mkdir()
  fp"{sub}/inner.txt".write("inner")
  let tarball = test.temp_path(ctx, name: "keep.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -cf $tarball -C $root top
  let out = test.temp_dir(ctx, name: "tar-keep-out")?
  fp"{out}/inner.txt".write("kept")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xkf $tarball -C $out --strip-components=1
  assert fp"{out}/inner.txt".read_text()? == "kept"
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $out --strip-components=1 --overwrite
  assert fp"{out}/inner.txt".read_text()? == "inner"
}

test test_tar_gzip_create_list_and_autodetect_extract { |ctx|
  let root = test.temp_dir(ctx, name: "tar-gz-src")?
  fp"{root}/zipped.txt".write("zipped")
  let gz_archive = test.temp_path(ctx, name: "archive.tar.gz")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -czf $gz_archive -C $root zipped.txt
  let magic = gz_archive.read_bytes()?.slice(0, 2)
  assert magic == b"\x1f\x8b"
  let listed_text = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tzf $gz_archive
  assert listed_text == "zipped.txt\n"
  let out = test.temp_dir(ctx, name: "tar-gz-out")?
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $gz_archive -C $out
  assert fp"{out}/zipped.txt".read_text()? == "zipped"
}

test test_tar_verbose_listing_shows_mode_size_time_and_link_target { |ctx|
  let root = test.temp_dir(ctx, name: "tar-verbose-src")?
  fp"{root}/data.txt".write("12345")
  fp"{root}/link".symlink(to: p"data.txt")
  let tarball = test.temp_path(ctx, name: "verbose.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -cf $tarball -C $root data.txt link
  let listed = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tvf $tarball
  let lines = listed.split("\n")
  assert lines[0].starts_with("-rw")
  assert lines[0].ends_with(" data.txt")
  assert "        5 " in lines[0]
  let link_mode = if system.uname()?.sysname == "Linux" { "lrwxrwxrwx " } else { "lrwxr-xr-x " }
  assert lines[1].starts_with(link_mode), lines[1]
  assert lines[1].ends_with(" link -> data.txt")
}

test test_tar_long_names_split_into_ustar_prefix { |ctx|
  let root = test.temp_dir(ctx, name: "tar-long-src")?
  let directory = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
  let leaf = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee.txt"
  fp"{root}/{directory}".mkdir()
  fp"{root}/{directory}/{leaf}".write("long")
  let tarball = test.temp_path(ctx, name: "long.tar")
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -cf $tarball -C $root $directory
  let listed_text = run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -tf $tarball
  assert listed_text == f"{directory}/\n{directory}/{leaf}\n"
  let out = test.temp_dir(ctx, name: "tar-long-out")?
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $out
  assert fp"{out}/{directory}/{leaf}".read_text()? == "long"
}

type Entry = {name: Str, flag: Str, mode: Str, link: Str, body: Str}

pure digits(value: Int, base: Int, width: Int) -> Str {
  var text = ""
  var left = value
  for _ in range(width) {
    text = "0123456789ABCDEF".byte_slice(left % base, length: 1) + text
    left /= base
  }
  text
}

proc padded(text: Str, width: Int) [error] -> Result[Bytes] {
  Ok(bytes.concat([bytes.from_text(text), bytes.zero(width - text.byte_len())?]))
}

# A ustar archive of members tar itself would not write in this order.
proc crafted(target: Path, entries: List[Entry]) [fs, error] {
  let chunks = collect {
    for entry in entries {
      let size = digits(entry.body.byte_len(), 8, 11)
      let start = [padded(entry.name, 100)?, padded(entry.mode, 8)?, padded("0000000", 8)?, padded("0000000", 8)?, padded(size, 12)?, padded(digits(981173106, 8, 11), 12)?]
      let end = [padded(entry.flag, 1)?, padded(entry.link, 100)?, padded("ustar", 6)?, b"00", padded("", 247)?]
      var sum = 0
      let unsigned = bytes.concat([@start, b"        ", @end])
      for index in range(unsigned.len()) { sum += unsigned.byte_at(index) ?? 0 }
      yield @[@start, padded(digits(sum, 8, 6), 8)?, @end]
      yield padded(entry.body, 512)? when entry.body != ""
    }
  }
  target.write(bytes.concat([@chunks, bytes.zero(1024)?]))
}

test test_tar_extraction_stays_below_the_destination { |ctx|
  let base = test.temp_dir(ctx, name: "tar-confined")?
  let outside = fp"{base}/outside"
  outside.mkdir()
  fp"{outside}/secret".write("secret")
  outside.chmod(0o700)
  let link = Entry(name: "link", flag: "2", mode: "0000777", link: "../outside", body: "")
  let directory = Entry(name: "link", flag: "5", mode: "0000777", link: "", body: "")
  let attacks: List[List[Entry]] = [
    [link, {name: "link/planted", flag: "0", mode: "0000644", link: "", body: "planted"}],
    [link, {name: "link/planted", flag: "5", mode: "0000777", link: "", body: ""}],
    [link, directory],
    [link, {...directory, name: "link/."}],
    [link, {name: "stolen", flag: "1", mode: "0000644", link: "link/secret", body: ""}],
    [directory, link],
    [{...link, link: "missing"}, {name: "link/planted", flag: "0", mode: "0000644", link: "", body: "planted"}],
    [{...link, link: "link"}, {name: "link/planted", flag: "0", mode: "0000644", link: "", body: "planted"}],
    [{...link, name: "s", link: "."}, {...link, link: "s/../outside"}, {name: "link/planted", flag: "0", mode: "0000644", link: "", body: "planted"}],
    [{...link, name: "s", link: "."}, {...link, link: "s/../outside"}, {...directory, name: "s/link"}],
    [link, {...link, name: "again", link: "link"}, {...directory, name: "again/planted"}],
  ]
  for index in range(attacks.len()) {
    let tarball = test.temp_path(ctx, name: "attack.tar")
    crafted(tarball, attacks[index])
    let out = fp"{base}/out-{index}"
    out.mkdir()
    let err = test.temp_path(ctx, name: "attack.err")
    let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- --overwrite -xf $tarball -C $out 2> $err
    assert status.exited_with(1), f"attack {index}"
    assert " is a symbolic link" in err.read_text()?, f"attack {index}"
    assert [entry.path.name() for entry in fs.children(outside)?] == ["secret"], f"attack {index}"
    assert fs.stat(outside)?.mode.bit_and(0o7777) == 0o700, f"attack {index}"
    assert ! fp"{out}/stolen".exists()?
  }
}

test test_tar_extracts_ordinary_links_modes_and_times { |ctx|
  let tarball = test.temp_path(ctx, name: "ordinary.tar")
  crafted(tarball, [
    {name: "./d/", flag: "5", mode: "0000555", link: "", body: ""},
    {name: "./d/file", flag: "0", mode: "0000640", link: "", body: "data"},
    {name: "./d/near", flag: "2", mode: "0000777", link: "file", body: ""},
    {name: "/e/up", flag: "2", mode: "0000777", link: "../d/file", body: ""},
    {name: "/hard", flag: "1", mode: "0000640", link: "./d/file", body: ""},
  ])
  let out = test.temp_dir(ctx, name: "tar-ordinary")?
  run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $out
  assert fp"{out}/d/near".read_text()? == "data"
  assert fp"{out}/e/up".read_text()? == "data"
  assert fs.stat(fp"{out}/hard")?.ino == fs.stat(fp"{out}/d/file")?.ino
  assert fs.stat(fp"{out}/d")?.mode.bit_and(0o7777) == 0o555
  assert fs.stat(fp"{out}/d")?.mtime_ns == 981173106000000000
  fp"{out}/d".chmod(0o755)
}

test test_tar_follows_directory_links_inside_the_destination { |ctx|
  let link = Entry(name: "lib", flag: "2", mode: "0000777", link: "usr/lib", body: "")
  let members: List[Entry] = [
    {name: "lib/foo", flag: "0", mode: "0000640", link: "", body: "data"},
    {name: "lib/sub", flag: "5", mode: "0000750", link: "", body: ""},
    {name: "lib/sub/hard", flag: "1", mode: "0000640", link: "lib/foo", body: ""},
  ]
  for existing in ["", "usr/lib", "s/../usr/lib", "absolute"] {
    let out = test.temp_dir(ctx, name: "tar-merged")?
    let tarball = test.temp_path(ctx, name: "merged.tar")
    if existing == "" {
      crafted(tarball, [{name: "usr/lib", flag: "5", mode: "0000755", link: "", body: ""}, link, @members])
    } else {
      fp"{out}/usr/lib".mkdir()
      fp"{out}/s".symlink(to: p"usr")
      fp"{out}/lib".symlink(to: if existing == "absolute" { fp"{out}/usr/lib" } else { fp"{existing}" })
      crafted(tarball, members)
    }
    run.text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C $out
    assert fp"{out}/lib".is_symlink()?, existing
    assert fp"{out}/usr/lib/foo".read_text()? == "data", existing
    assert fs.stat(fp"{out}/usr/lib/sub")?.mode.bit_and(0o7777) == 0o750, existing
    assert fs.stat(fp"{out}/usr/lib/sub/hard")?.ino == fs.stat(fp"{out}/usr/lib/foo")?.ino, existing
  }
}

test test_tar_refuses_an_absolute_link_out_of_the_destination { |ctx|
  let base = test.temp_dir(ctx, name: "tar-absolute")?
  fp"{base}/out".mkdir()
  fp"{base}/out-side".mkdir()
  fp"{base}/out/link".symlink(to: fp"{base}/out-side")
  let tarball = test.temp_path(ctx, name: "absolute.tar")
  crafted(tarball, [{name: "link/planted", flag: "0", mode: "0000644", link: "", body: "planted"}])
  let status = run.status ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- -xf $tarball -C fp"{base}/out" 2> /dev/null
  assert status.exited_with(1)
  assert ! fp"{base}/out-side/planted".exists()?
}
