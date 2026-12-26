type PathHolder = {path: Path, label: Str}

pure holder_name_bytes(holder: PathHolder) -> Bytes {
  holder.path.name_bytes()
}

pure holder_basename_bytes(holder: PathHolder) -> Bytes {
  holder.path.basename_bytes()
}

pure generic_name_bytes(location) -> Bytes {
  location.name_bytes()
}

pure generic_ext_bytes(location) -> Bytes {
  location.ext_bytes()
}

proc generic_proc_name_bytes(location) -> Result[Bytes] {
  Ok(location.name_bytes())
}

test test_path_byte_spellings_preserve_non_utf8_bytes {
  let raw = Path.parse_bytes(bytes: b"dir/name\xff.tar\xfe")?
  assert raw.bytes() == b"dir/name\xff.tar\xfe"
  assert raw.name() == "name\u{fffd}.tar\u{fffd}"
  assert raw.name_bytes() == b"name\xff.tar\xfe"
  assert raw.basename() == "name\u{fffd}.tar\u{fffd}"
  assert raw.basename_bytes() == b"name\xff.tar\xfe"
  assert raw.ext() == "tar\u{fffd}"
  assert raw.ext_bytes() == b"tar\xfe"
  assert raw.ext_or("none") == "tar\u{fffd}"
  assert raw.ext_bytes_or(b"none") == b"tar\xfe"
  assert raw.with_ext_bytes(b"gz").bytes() == b"dir/name\xff.gz"
  assert raw.with_ext_bytes(b"log\xff").bytes() == b"dir/name\xff.log\xff"
  assert raw.with_ext_bytes(b"").bytes() == b"dir/name\xff"
  let plain = Path.parse_bytes(bytes: b"dir/plain\xff")?
  assert plain.ext() == ""
  assert plain.ext_bytes() == b""
  assert plain.ext_or("none") == "none"
  assert plain.ext_bytes_or(b"none\xff") == b"none\xff"
  assert plain.name_bytes() == b"plain\xff"
  assert plain.basename_bytes() == b"plain\xff"
  assert plain.with_ext_bytes(b"tar\xfe").bytes() == b"dir/plain\xff.tar\xfe"
}

test test_path_text_and_byte_spellings_agree_on_utf8_paths {
  for path in [
    p"foo",
    p"foo.",
    p".hidden",
    p"a.tar.gz",
    p"/",
    p"//",
    p"dir/",
    p"dir//file",
    p"",
  ] {
    assert path.name() == path.name_bytes().decode_lossy(), path.bytes().hex()
    assert path.basename() == path.basename_bytes().decode_lossy(), path.bytes().hex()
    assert path.ext() == path.ext_bytes().decode_lossy(), path.bytes().hex()
    assert path.ext_or("missing") == path.ext_bytes_or(b"missing").decode_lossy(), path.bytes().hex()
    assert path.with_ext("x") == path.with_ext_bytes(b"x"), path.bytes().hex()
    assert path.with_ext("") == path.with_ext_bytes(b""), path.bytes().hex()
  }
  assert p"file.".ext_bytes() == b""
  assert p"file.".ext_bytes_or(b"missing") == b""
  assert p".hidden".ext_bytes_or(b"missing") == b"missing"
  assert p"/".basename_bytes() == b"/"
  assert p"//".basename_bytes() == b"/"
  assert p"".name_bytes() == b""
  assert p"".basename_bytes() == b""
}

test test_path_with_ext_bytes_rejects_separator_and_nul { |ctx|
  test.expect(
    ctx,
    r"""
let raw = Path.parse_bytes(b"dir/file\xff")?
let _ = raw.with_ext_bytes(b"/../..")
""",
    status: 3,
    stderr: ["path-extension"],
  )?
  test.expect(
    ctx,
    r"""
let raw = Path.parse_bytes(b"dir/file\xff")?
let _ = raw.with_ext_bytes(b"a\x00b")
""",
    status: 3,
    stderr: ["path-extension"],
  )?
}

test test_path_byte_spellings_work_in_generic_and_record_bodies { |ctx|
  let raw = b"dir/name\xff.tar\xfe" as Path
  assert generic_name_bytes(raw) == b"name\xff.tar\xfe"
  assert generic_ext_bytes(raw) == b"tar\xfe"
  assert generic_proc_name_bytes(raw)? == b"name\xff.tar\xfe"
  let holder = PathHolder(path: raw, label: "raw")
  assert holder_name_bytes(holder) == b"name\xff.tar\xfe"
  assert holder_basename_bytes(holder) == b"name\xff.tar\xfe"
  test.expect(
    ctx,
    r"""
type Holder = {path: Path}
pure holder_ext(record: Holder) -> Bytes { record.path.ext_bytes() }
let raw = Path.parse_bytes(b"dir/name\xff.tar\xfe")?
let ext = holder_ext(Holder(path: raw)).hex()
print $ext
""",
    status: 0,
    stdout: ["746172fe"],
  )?
}

test test_fs_entry_name_bytes_preserves_filename_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "fs-entry-name-bytes")?
  let file = fp"{root}/report.txt"
  file.write("contents")
  let entry = file.metadata()?
  assert entry.name == "report.txt"
  assert entry.name_bytes == b"report.txt"
  assert entry.ext == "txt"
  assert entry.path == file
  assert entry.path.bytes() == file.bytes()
  assert entry.path.name_bytes() == b"report.txt"
  let entries = fs.children(root)?.collect()
  assert entries.len() == 1
  assert entries[0].name_bytes == b"report.txt"
  assert entries[0].path.bytes() == file.bytes()
}

test test_fs_children_name_bytes_preserves_non_utf8_filename { |ctx|
  let root = test.temp_dir(ctx, name: "fs-children-name-bytes")?
  let raw_name = b"entry\xff.txt" as Path
  let target = fp"{root}/{raw_name}"
  match target.write("contents") {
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
  let entries = fs.children(root)?.collect()
  assert entries.len() == 1
  let entry = entries[0]
  assert entry.name_bytes == b"entry\xff.txt"
  assert entry.name == "entry\u{fffd}.txt"
  assert entry.ext == "txt"
  assert entry.path.bytes() == target.bytes()
  assert entry.path.name_bytes() == b"entry\xff.txt"
  let metadata = target.metadata()?
  assert metadata.name_bytes == b"entry\xff.txt"
  assert metadata.path.bytes() == target.bytes()
}
