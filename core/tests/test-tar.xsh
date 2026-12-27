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

type Ran = {ok: Bool, out: Str, err: Str}

proc tar(ctx: TestContext, words: List[Str]) [process, fs, error] -> Result[Ran] {
  let result = run.capture --text ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- @words
  Ok({ok: result.status.exited_with(0), out: result.stdout, err: result.stderr})
}

pure sorted_lines(text: Str) -> List[Str] {
  text.lines() |> sort
}

test test_tar_packs_absolute_names_without_their_leading_slash { |ctx|
  let root = test.temp_dir(ctx, name: "tar-absolute-src")?
  fp"{root}/file".write("payload")
  let tarball = test.temp_path(ctx, name: "absolute-names.tar").display()
  let made = tar(ctx, ["-cf", tarball, root.display()])?
  assert made.ok, made.err
  assert made.err == "tar: Removing leading `/' from member names\n"
  let inside = root.display().byte_slice(1)
  assert tar(ctx, ["-tf", tarball])?.out == f"{inside}/\n{inside}/file\n"

  let above = tar(ctx, ["-cf", tarball, "-C", root.display(), f"../{root.name()}/file"])?
  assert above.err == "tar: Removing leading `../' from member names\n"
  assert tar(ctx, ["-tf", tarball])?.out == f"{root.name()}/file\n"
}

test test_tar_keeps_names_and_links_that_a_header_cannot_hold { |ctx|
  let root = test.temp_dir(ctx, name: "tar-long-names")?
  let long_name = ["x" for _ in range(150)].join("")
  let accented = ["é" for _ in range(80)].join("")
  fp"{root}/{long_name}".write("long")
  fp"{root}/{accented}".write("accented")
  fp"{root}/link".symlink(to: fp"{long_name}")
  fp"{root}/last".write("last")
  let tarball = test.temp_path(ctx, name: "long-names.tar").display()
  let names = [accented, "link", "last", long_name]
  let made = tar(ctx, ["-cf", tarball, "-C", root.display(), @names])?
  assert made.ok, made.err
  assert tar(ctx, ["-tf", tarball])?.out == [f"{name}\n" for name in names].join("")
  let out = test.temp_dir(ctx, name: "tar-long-names-out")?
  assert tar(ctx, ["-xf", tarball, "-C", out.display()])?.ok
  assert fp"{out}/link".readlink()? == fp"{long_name}"
  assert fp"{out}/{long_name}".read_text()? == "long"
  assert fp"{out}/{accented}".read_text()? == "accented"
  assert fp"{out}/last".read_text()? == "last"
}

test test_tar_packs_the_rest_when_something_cannot_be_packed { |ctx|
  let root = test.temp_dir(ctx, name: "tar-rest")?
  fp"{root}/a".write("a")
  fp"{root}/b".write("b")
  let tarball = test.temp_path(ctx, name: "rest.tar").display()
  let made = tar(ctx, ["-cf", tarball, "-C", root.display(), "a", "gone", "b"])?
  assert ! made.ok
  assert made.err == "tar: gone: Cannot stat: No such file or directory\ntar: Exiting with failure status due to previous errors\n"
  assert tar(ctx, ["-tf", tarball])?.out == "a\nb\n"

  # A second archive in the folder it packs leaves out the first.
  let inside = fp"{root}/inside.tar".display()
  assert tar(ctx, ["-cf", inside, "-C", root.display(), "."])?.ok
  let again = tar(ctx, ["-cf", inside, "-C", root.display(), "."])?
  assert again.ok and again.err == "tar: ./inside.tar: file is the archive; not dumped\n", again.err
  assert sorted_lines(tar(ctx, ["-tf", inside])?.out) == ["./", "./a", "./b"]
}

test test_tar_following_links_does_not_go_round_in_circles { |ctx|
  let root = test.temp_dir(ctx, name: "tar-circle")?
  fp"{root}/top/deep".mkdir()
  fp"{root}/other".mkdir()
  fp"{root}/top/deep/file".write("deep")
  fp"{root}/other/file".write("other")
  fp"{root}/top/deep/up".symlink(to: p"..")
  fp"{root}/top/deep/here".symlink(to: p".")
  fp"{root}/top/away".symlink(to: p"../other")
  fp"{root}/top/again".symlink(to: p"../other")
  let tarball = test.temp_path(ctx, name: "circle.tar").display()
  let made = tar(ctx, ["-chf", tarball, "-C", root.display(), "top"])?
  assert ! made.ok
  assert sorted_lines(made.err) == [
    "tar: Exiting with failure status due to previous errors",
    "tar: top/deep/here: directory contains itself; not dumped",
    "tar: top/deep/up: directory contains itself; not dumped",
  ], made.err
  # A directory that two links lead to is no circle: both get their copy.
  assert sorted_lines(tar(ctx, ["-tf", tarball])?.out) == ["top/", "top/again/", "top/again/file", "top/away/", "top/away/file", "top/deep/", "top/deep/file"]
}

test test_tar_leaves_out_what_a_pattern_matches { |ctx|
  let root = test.temp_dir(ctx, name: "tar-patterns")?
  fp"{root}/d/sub".mkdir()
  fp"{root}/d/sub/g".write("g")
  fp"{root}/d/f.log".write("f")
  fp"{root}/d/g.txt".write("g")
  let tarball = test.temp_path(ctx, name: "patterns.tar").display()
  for case in [
    {options: ["--exclude=*.log"], left: ["d/", "d/g.txt", "d/sub/", "d/sub/g"]},
    {options: ["--exclude", "sub"], left: ["d/", "d/f.log", "d/g.txt"]},
    {options: ["--exclude=./d/sub", "--exclude=g.txt"], left: ["d/", "d/f.log"]},
    {options: ["--exclude=d/*"], left: ["d/"]},
    {options: ["--exclude=ub"], left: ["d/", "d/f.log", "d/g.txt", "d/sub/", "d/sub/g"]},
  ] {
    assert tar(ctx, ["-cf", tarball, "-C", root.display(), @case.options, "d"])?.ok
    assert sorted_lines(tar(ctx, ["-tf", tarball])?.out) == case.left, case.options.join(" ")
    assert tar(ctx, ["-cf", tarball, "-C", root.display(), "d"])?.ok
    assert sorted_lines(tar(ctx, ["-tf", tarball, @case.options])?.out) == case.left, case.options.join(" ")
  }
}

test test_tar_long_options_and_a_directory_for_each_name { |ctx|
  let root = test.temp_dir(ctx, name: "tar-long-options")?
  fp"{root}/one".mkdir()
  fp"{root}/two".mkdir()
  fp"{root}/one/a".write("a")
  fp"{root}/two/b".write("b")
  let tarball = fp"{test.temp_dir(ctx, name: "tar-long-options-out")?}/long-options.tgz".display()
  let made = tar(ctx, ["--create", "--auto-compress", f"--file={tarball}", "--directory", f"{root}/one", "a", "-C", "../two", "b"])?
  assert made.ok, made.err
  assert fp"{tarball}".read_bytes()?[..2] == b"\x1f\x8b"
  assert tar(ctx, ["--list", "--gzip", "--file", tarball])?.out == "a\nb\n"
  assert tar(ctx, ["--extract", "--to-stdout", f"--file={tarball}", "b"])?.out == "b"
}

test test_tar_packs_and_reads_every_filter_that_a_name_asks_for { |ctx|
  let root = test.temp_dir(ctx, name: "tar-filters")?
  fp"{root}/a".write("a".repeat(5000)?)
  let out = test.temp_dir(ctx, name: "tar-filters-out")?
  for item in [
    {name: "x.tar.gz", magic: b"\x1f\x8b"},
    {name: "x.tbz2", magic: b"BZh"},
    {name: "x.tar.xz", magic: b"\xfd7zXZ"},
    {name: "x.tar.zst", magic: b"\x28\xb5\x2f\xfd"},
    {name: "x.tzst", magic: b"\x28\xb5\x2f\xfd"},
    {name: "x.tar.lzma", magic: b"\x5d\x00\x00"},
  ] {
    let tarball = f"{out}/{item.name}"
    let made = tar(ctx, ["-caf", tarball, "-C", f"{root}", "a"])?
    assert made.ok, made.err
    let packed = fp"{tarball}".read_bytes()?
    assert packed.starts_with(item.magic) and packed.len() < 1000, item.name
    let read = tar(ctx, ["-xOf", tarball])?
    assert read.ok and read.out.byte_len() == 5000, f"{item.name}: {read.err}"
  }
  let named = tar(ctx, ["--zstd", "-cf", f"{out}/plain", "-C", f"{root}", "a"])?
  assert named.ok and fp"{out}/plain".read_bytes()?.starts_with(b"\x28\xb5\x2f\xfd"), named.err
  assert tar(ctx, ["--zstd", "-tf", f"{out}/plain"])?.out == "a\n"

  # A name of a format that tar can't write is refused, not written as something else.
  let refused = tar(ctx, ["-caf", f"{out}/x.tar.lz", "-C", f"{root}", "a"])?
  assert ! refused.ok and ! fp"{out}/x.tar.lz".exists()?
  assert "no filter for this name" in refused.err, refused.err
}

test test_tar_says_what_it_cannot_read { |ctx|
  let root = test.temp_dir(ctx, name: "tar-foreign")?
  for item in [
    {name: "lzip", bytes: b"LZIP\x01xxxxxxxxxxxxxxxx"},
    {name: "compress", bytes: b"\x1f\x9d\x90xxxxxxxxxxxxxxxx"},
    {name: "lzop", bytes: b"\x89LZO\x00\x0d\x0a\x1a\x0axxxxxxxx"},
  ] {
    let tarball = fp"{root}/{item.name}"
    tarball.write(item.bytes)
    let refused = tar(ctx, ["-xf", f"{tarball}", "-C", f"{root}"])?
    assert ! refused.ok and refused.err == f"tar: the archive is packed with {item.name}, which tar can't read\n", refused.err
  }
  assert [entry.path.name() for entry in fs.children(root)? |> sort-by .path] == ["compress", "lzip", "lzop"]
}

# Packing used to rename a new file over the archive's name, which left a
# regular file where /dev/null had been.
test test_tar_packs_through_a_pipe_or_a_link { |ctx|
  let root = test.temp_dir(ctx, name: "tar-through")?
  fp"{root}/a".write("a")
  let target = fp"{root}/target"
  target.write("old")
  let link = fp"{root}/link"
  link.symlink(to: target)
  let pipe = fp"{root}/pipe"
  fs.mkfifo(pipe, 0o600)
  for filter in ["-z", "-j", "-J", "--zstd", "--lzma"] {
    let linked = tar(ctx, [filter, "-cf", f"{link}", "-C", f"{root}", "a"])?
    assert linked.ok, linked.err
    assert fs.stat(link, follow_symlinks: false)?.kind == "symlink", filter
    assert tar(ctx, ["-tf", f"{target}"])?.out == "a\n", filter
    let reader = spawn process.command_argv("cat", ["cat", f"{pipe}"], stdout: fp"{root}/got")?
    let piped = tar(ctx, [filter, "-cf", f"{pipe}", "-C", f"{root}", "a"])?
    assert piped.ok, piped.err
    assert process.wait_any([reader])?.status.ok, filter
    assert fs.stat(pipe, follow_symlinks: false)?.kind == "fifo", filter
    assert fp"{root}/got".read_bytes()? == target.read_bytes()?, filter
  }
}

test test_tar_names_go_to_stderr_when_stdout_holds_the_archive { |ctx|
  let root = test.temp_dir(ctx, name: "tar-verbose-stdout")?
  fp"{root}/a".write("a")
  let tarball = test.temp_path(ctx, name: "piped.tar")
  let names = test.temp_path(ctx, name: "piped.err")
  run ${ctx.xsh_bin} fp"{ctx.core_dir}/tar.xsh" -- cvf - -C $root a > $tarball 2> $names
  assert names.read_text()? == "a\n"
  assert tar(ctx, ["-tf", tarball.display()])?.out == "a\n"
}

test test_tar_keeps_named_pipes { |ctx|
  let root = test.temp_dir(ctx, name: "tar-special")?
  fp"{root}/a".write("a")
  if system.uname()?.sysname != "Linux" { test.skip("mkfifo fixture is Linux-specific") }
  fs.mkfifo(fp"{root}/pipe", 0o600)
  let tarball = test.temp_path(ctx, name: "special.tar").display()
  let made = tar(ctx, ["-cf", tarball, "-C", root.display(), "."])?
  assert made.ok, made.err
  let listed = tar(ctx, ["-tvf", tarball])?.out
  assert rx"(?m)^prw------- .* [.]/pipe$".matches(listed), listed
}

test test_tar_reads_a_compressed_archive_from_a_named_pipe { |ctx|
  let root = test.temp_dir(ctx, name: "tar-named-pipe")?
  fp"{root}/a".write("a")
  let tarball = test.temp_path(ctx, name: "piped.tgz").display()
  assert tar(ctx, ["-czf", tarball, "-C", root.display(), "a"])?.ok
  let script = p"""cat "$1" | "$2" "$3" -- -xOf /dev/stdin"""
  let output = fp"{root}/output"
  let status = process.run(process.command_argv(p"/bin/sh", [p"/bin/sh", p"-c", script, p"pipe", tarball, ctx.xsh_bin, fp"{ctx.core_dir}/tar.xsh"], stdout: output))?
  assert status.ok and output.read_text()? == "a"
}

proc names_in(ctx: TestContext, archive_name: Str) -> List[Str] {
  tar(ctx, ["-tf", archive_name])?.out.lines().collect()
}

test test_tar_adds_to_an_archive_and_updates_it { |ctx|
  let root = test.temp_dir(ctx, name: "tar-append")?
  let tarball = fp"{root}/o.tar".display()
  fp"{root}/one".write("one")
  fp"{root}/dir".mkdir()
  fp"{root}/dir/two".write("two")
  assert tar(ctx, ["-rf", tarball, "-C", root.display(), "one"])?.ok
  assert tar(ctx, ["-rf", tarball, "-C", root.display(), "dir"])?.ok
  assert names_in(ctx, tarball) == ["one", "dir/", "dir/two"]
  assert tar(ctx, ["-uf", tarball, "-C", root.display(), "one", "dir"])?.ok
  assert names_in(ctx, tarball) == ["one", "dir/", "dir/two"]
  fp"{root}/dir/two".write("newer")
  fs.set_times(fp"{root}/dir/two", mtime_ns: time.now() * 1000000 + 5000000000)
  assert tar(ctx, ["--update", "-f", tarball, "-C", root.display(), "one", "dir/two"])?.ok
  assert names_in(ctx, tarball) == ["one", "dir/", "dir/two", "dir/two"]
  assert tar(ctx, ["-xOf", tarball, "dir/two"])?.out == "twonewer"
  let packed = fp"{root}/o.tgz".display()
  assert tar(ctx, ["-czf", packed, "-C", root.display(), "one"])?.ok
  let refused = tar(ctx, ["-rf", packed, "-C", root.display(), "dir"])?
  assert ! refused.ok and "Cannot update compressed archives" in refused.err, refused.err
}
