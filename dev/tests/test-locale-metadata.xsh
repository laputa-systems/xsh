use reference.locale_metadata as lm

# A stand-in for `docker run --rm IMAGE COMMAND...`: it logs each call's
# arguments to `calls` and answers with `KEY.out` beside it, and with `KEY.err`
# on stderr when that file exists. KEY names the oracle query.
const fake_docker = r"""#!/bin/sh
dir=$(dirname "$0")
printf '%s\n' "$*" >>"$dir/calls"
shift 3
case "$1 $2" in
  "locale -a") key=inventory ;;
  "sh -c") key=frames ;;
  "readelf -n") key=notes ;;
  "sort --version") key=sort ;;
  "locale --version") key=glibc ;;
  *) echo "unexpected $*" >&2; exit 125 ;;
esac
if [ -f "$dir/$key.err" ]; then cat "$dir/$key.err" >&2; fi
cat "$dir/$key.out"
"""

const months = "Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec"
const keyed = "decimal_point=\".\"\nthousands_sep=\"\"\nabmon=\"Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec\"\n"
const raw = ".\n\nJan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec\n"
const build = "a226e0f150be89099d375c6b865b1dba794648ae"
const all_names = ["C", "C.utf8", "C.UTF-8", "C.utf-8", "C.UTF8"]

pure c_locale() -> lm.Locale {
  lm.Locale(
    decimal_point: [46],
    thousands_separator: [],
    abbreviated_months: [[unit for unit in bytes.from_text(month)] for month in months.split(";")],
  )
}

# The framed answers for `count` C-like locales.
pure framed(count: Int) -> Str {
  var out = ""
  for _ in range(count) {
    out += keyed + "\0" + raw + "\0"
  }

  out
}

# A repository with an empty locale module directory and the fake docker,
# answering as an oracle with C and C.utf8 installed.
proc oracle_tree(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name:)?
  fp"{root}/src/modules/locale".mkdir()
  let tools = fp"{root}/tools"
  tools.mkdir()
  fp"{tools}/docker".write(fake_docker, mode: 0o755)
  fp"{tools}/inventory.out".write("C\nC.utf8\n")
  fp"{tools}/frames.out".write(framed(all_names.len()))
  fp"{tools}/notes.out".write(f"Displaying notes found in: .note.gnu.build-id\n  Owner  Data size  Description\n  GNU  0x00000014  NT_GNU_BUILD_ID (unique build ID bitstring)\n    Build ID: {build}\n")
  fp"{tools}/sort.out".write("sort (GNU coreutils) 9.12\nCopyright (C) 2026 Free Software Foundation, Inc.\n")
  fp"{tools}/glibc.out".write("locale (Debian GLIBC 2.43-7) 2.43\nCopyright (C) 2026 Free Software Foundation, Inc.\n")
  root
}

test test_committed_data_round_trips_byte_for_byte { |ctx|
  let root = ctx.file.parent().parent().parent()
  let text = fp"{root}/{lm.OUTPUT}".read_text()?
  let projection = json.decode(text)? |> lm.from_document(_)?
  assert projection.provenance.image == lm.DEFAULT_IMAGE
  assert projection.provenance.coreutils == lm.COREUTILS
  assert projection.provenance.query == lm.QUERY
  assert lm.render(projection) == text
}

test test_json_text_escapes_as_python_ensure_ascii {
  let cases = [
    {text: "plain C.utf8", expected: "\"plain C.utf8\""},
    {text: "a\"b\\c/d", expected: "\"a\\\"b\\\\c/d\""},
    {text: "\n\r\t\u{8}\u{c}\u{1}\u{1f}\u{7f}", expected: "\"\\n\\r\\t\\b\\f\\u0001\\u001f\\u007f\""},
    {text: "é\u{a0}\u{2028}", expected: "\"\\u00e9\\u00a0\\u2028\""},
    {text: "🦀", expected: "\"\\ud83e\\udd80\""},
    {text: "", expected: "\"\""},
  ]
  for case in cases {
    assert lm.json_text(case.text) == case.expected, case.expected
  }
}

test test_render_keeps_insertion_order_and_python_layout {
  let provenance = lm.Provenance(image: "i", glibc: "g", libc_build_id: "b", coreutils: "c", query: "q")
  let empty = lm.Projection(provenance:, names: [], locales: {}, aliases: [])
  assert lm.render(empty) == "{\n  \"provenance\": {\n    \"image\": \"i\",\n    \"glibc\": \"g\",\n    \"libc_build_id\": \"b\",\n    \"coreutils\": \"c\",\n    \"query\": \"q\"\n  },\n  \"locales\": {},\n  \"aliases\": {}\n}\n"
  let record = lm.Locale(decimal_point: [44], thousands_separator: [], abbreviated_months: [[74], []])
  let one = lm.Projection(provenance:, names: ["z", "a"], locales: {a: record, z: record}, aliases: [lm.Alias(alias: "a.X", target: "a")])
  let rendered = lm.render(one)
  assert (rendered.find("\"z\": {") ?? -1) < (rendered.find("\"a\": {") ?? -1), "names order the locales"
  let locale_block = "    \"a\": {\n      \"decimal_point\": [\n        44\n      ],\n      \"thousands_separator\": [],\n      \"abbreviated_months\": [\n        [\n          74\n        ],\n        []\n      ]\n    }\n  },\n  \"aliases\": {\n    \"a.X\": \"a\"\n  }\n}\n"
  assert rendered.ends_with(locale_block), rendered
}

test test_reprs_match_python {
  assert lm.bytes_repr(b"decimal_pt=\".\"") == "b'decimal_pt=\".\"'"
  assert lm.bytes_repr(b"it's") == "b\"it's\""
  assert lm.bytes_repr(b"'\"") == "b'\\'\"'"
  assert lm.bytes_repr(b"\\\t\n\r\0\x7f\xff") == "b'\\\\\\t\\n\\r\\x00\\x7f\\xff'"
  assert lm.str_repr("it's") == "\"it's\""
  assert lm.str_repr("printf \"\\0\"") == "'printf \"\\\\0\"'"
  assert lm.str_repr("'\"\n") == "'\\'\"\\n'"
  assert lm.tuple_repr(["locale"]) == "('locale',)"
  assert lm.tuple_repr(["locale", "-a"]) == "('locale', '-a')"
  assert lm.list_repr(["docker", "run"]) == "['docker', 'run']"
}

test test_split_lines_match_python {
  let pieces = lm.split_lines_bytes(b"a\r\nb\rc\n\nd")
  assert pieces.len() == 5
  assert pieces[0] == b"a" and pieces[1] == b"b" and pieces[2] == b"c" and pieces[3] == b"" and pieces[4] == b"d"
  assert lm.split_lines_bytes(b"x\n").len() == 1
  assert lm.split_lines_bytes(b"").is_empty()
  assert lm.split_lines_text("a\r\nb\u{b}c\u{c}d\u{1c}e\u{2028}f\n") == ["a", "b", "c", "d", "e", "f"]
  assert lm.split_lines_text("a\n\nb") == ["a", "", "b"]
}

test test_inventory_must_be_ascii_unique_and_sorted {
  assert lm.inventory(b"C\nC.utf8\nPOSIX\n")? == ["C", "C.utf8", "POSIX"]
  assert lm.inventory(b"")? == []
  for output in [b"b\na\n", b"a\na\n"] {
    match lm.inventory(output) {
      Ok(_) => assert false, "accepted an unsorted inventory"
      Err(error) => assert error.message == "locale inventory must be unique and sorted"
    }
  }

  match lm.inventory(b"C\nC\xc3\xa9\n") {
    Ok(_) => assert false, "accepted a non-ASCII name"
    Err(error) => assert error.message == "'ascii' codec can't decode byte 0xc3 in position 3: ordinal not in range(128)"
  }
}

test test_aliases_follow_the_suffix_rules {
  assert lm.aliases_for("de_DE.utf8") == ["de_DE.UTF-8", "de_DE.utf-8", "de_DE.UTF8"]
  assert lm.aliases_for("en_US.iso88591") == ["en_US.ISO-8859-1", "en_US.iso-8859-1", "en_US.ISO8859-1", "en_US.iso8859-1", "en_US.ISO88591"]
  assert lm.aliases_for("zh_CN.gb18030") == ["zh_CN.GB18030"]
  assert lm.aliases_for("POSIX") == []
  assert lm.aliases_for("en_US.UTF-8") == []
  let table = lm.alias_table(["C.UTF8", "C.utf8", "zh_CN.gb18030"])
  assert [entry.alias for entry in table] == ["C.UTF-8", "C.utf-8", "zh_CN.GB18030"], "installed names are not aliases"
  assert [entry.target for entry in table] == ["C.utf8", "C.utf8", "zh_CN.gb18030"]
}

test test_query_reads_keyed_and_unkeyed_answers {
  assert lm.query("C", bytes.from_text(keyed), bytes.from_text(raw))? == c_locale()
  let narrow = lm.query("ru_RU.utf8", b"decimal_point=\",\"\nthousands_sep=\"\xe2\x80\xaf\"\nabmon=\"1;2;3;4;5;6;7;8;9;10;11;12\"\n", b",\n\xe2\x80\xaf\n1;2;3;4;5;6;7;8;9;10;11;12\n")?
  assert narrow.thousands_separator == [226, 128, 175]
  assert narrow.abbreviated_months[11] == [49, 50]
  let cases = [
    {keyed: keyed.replace("decimal_point=", with: "decimal_pt="), raw: raw, message: "unexpected quoted locale field: b'decimal_pt=\".\"'"},
    {keyed: keyed.replace("decimal_point=\".\"", with: "decimal_point=\"."), raw: raw, message: "unexpected quoted locale field: b'decimal_point=\".'"},
    {keyed: keyed.replace("thousands_sep=\"\"", with: "thousands_sep=\"\\\""), raw: raw, message: "unsupported locale quoting: b'thousands_sep=\"\\\\\"'"},
    {keyed: keyed.replace("thousands_sep=\"\"", with: "thousands_sep=\"\"\""), raw: raw, message: "unsupported locale quoting: b'thousands_sep=\"\"\"'"},
    {keyed: keyed.replace("abmon=\"Jan", with: "abmon=\"Jam"), raw: raw, message: "keyed/unkeyed metadata disagree for C"},
    {keyed: keyed.replace(";Dec", with: ""), raw: raw.replace(";Dec", with: ""), message: "incomplete locale metadata for C"},
    {keyed: keyed.replace(";Feb", with: ";"), raw: raw.replace(";Feb", with: ";"), message: "incomplete locale metadata for C"},
    {keyed: keyed.replace("\".\"", with: "\"\""), raw: raw.replace(".\n", with: "\n"), message: "incomplete locale metadata for C"},
    {keyed: keyed.replace("thousands_sep=\"\"\n", with: ""), raw: raw, message: "unexpected quoted locale field: b'abmon=\"Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec\"'"},
    {keyed: keyed.replace("abmon=\"Jan;Feb;Mar;Apr;May;Jun;Jul;Aug;Sep;Oct;Nov;Dec\"\n", with: ""), raw: raw, message: "zip() argument 2 is shorter than argument 1"},
    {keyed: keyed + "extra=\"x\"\n", raw: raw, message: "zip() argument 2 is longer than argument 1"},
  ]
  for case in cases {
    match lm.query("C", bytes.from_text(case.keyed), bytes.from_text(case.raw)) {
      Ok(_) => assert false, f"accepted: {case.message}"
      Err(error) => assert error.message == case.message, error.message
    }
  }
}

test test_frames_and_version_lines {
  assert lm.frames(b"", 0)?.len() == 1
  assert lm.frames(b"k\0r\0", 1)?.len() == 3
  for output in [b"k\0r", b"k\0r\0", b"k\0r\0k\0"] {
    match lm.frames(output, 2) {
      Ok(_) => assert false, "accepted a bad frame"
      Err(error) => assert error.message == "invalid framed locale projection"
    }
  }

  assert lm.build_id(bytes.from_text(f"    Build ID: {build}\n"))? == build
  match lm.build_id(b"Displaying notes\n") {
    Ok(_) => assert false, "accepted notes without a build ID"
    Err(error) => assert error.message == "libc build ID missing"
  }

  assert lm.coreutils(b"sort (GNU coreutils) 9.12\r\nmore\n")? == lm.COREUTILS
  match lm.coreutils(b"sort (GNU coreutils) 9.4\n") {
    Ok(_) => assert false, "accepted another coreutils"
    Err(error) => assert error.message == "unexpected GNU oracle: sort (GNU coreutils) 9.4"
  }

  match lm.first_line(b"") {
    Ok(_) => assert false, "accepted an empty version"
    Err(error) => assert error.message == "list index out of range"
  }
}

test test_generate_writes_then_checks_the_projection { |ctx|
  let root = oracle_tree(ctx, "locale-generate")?
  let docker = f"{root}/tools/docker"
  let line = lm.generate(root, lm.DEFAULT_IMAGE, false, docker:)?
  assert line == "Verified 2 locale records and 3 exact aliases"
  let calls = fp"{root}/tools/calls".read_lines()?
  let image = lm.DEFAULT_IMAGE
  assert calls.len() == 5
  assert calls[0] == f"run --rm {image} locale -a"
  assert calls[1] == f"run --rm {image} sh -c {lm.SCRIPT} sh C C.utf8 C.UTF-8 C.utf-8 C.UTF8"
  assert calls[2] == f"run --rm {image} readelf -n /lib/x86_64-linux-gnu/libc.so.6"
  assert calls[3] == f"run --rm {image} sort --version"
  assert calls[4] == f"run --rm {image} locale --version"
  let output = fp"{root}/{lm.OUTPUT}"
  let written = output.read_text()?
  let projection = json.decode(written)? |> lm.from_document(_)?
  assert projection.names == ["C", "C.utf8"]
  assert projection.locales.get("C.utf8")? == c_locale()
  assert [entry.alias for entry in projection.aliases] == ["C.UTF-8", "C.UTF8", "C.utf-8"], "aliases are sorted"
  assert projection.provenance.libc_build_id == build
  assert projection.provenance.glibc == "locale (Debian GLIBC 2.43-7) 2.43"
  assert lm.render(projection) == written

  assert lm.generate(root, lm.DEFAULT_IMAGE, true, docker:)? == line
  output.write(written.replace("\n", with: "\r\n"))
  assert lm.generate(root, lm.DEFAULT_IMAGE, true, docker:)? == line, "check reads with universal newlines"
  output.write(written.replace("46", with: "44"))
  match lm.generate(root, lm.DEFAULT_IMAGE, true, docker:) {
    Ok(_) => assert false, "check accepted a stale file"
    Err(error) => assert error.message == "committed locale metadata differs from oracle projection"
  }

  assert output.read_text()? == written.replace("46", with: "44"), "check does not write"
}

test test_oracle_failures_stop_the_projection { |ctx|
  let root = oracle_tree(ctx, "locale-oracle-failures")?
  let docker = f"{root}/tools/docker"
  fp"{root}/tools/inventory.err".write("locale: warning\n")
  match lm.generate(root, lm.DEFAULT_IMAGE, false, docker:) {
    Ok(_) => assert false, "accepted an oracle diagnostic"
    Err(error) => assert error.message == "oracle diagnostic for ('locale', '-a'): b'locale: warning\\n'"
  }

  fp"{root}/tools/inventory.err".remove()
  let changed = keyed.replace("abmon=\"Jan", with: "abmon=\"X") + "\0" + raw.replace("Jan", with: "X") + "\0"
  fp"{root}/tools/frames.out".write(framed(2) + changed + framed(2))
  match lm.generate(root, lm.DEFAULT_IMAGE, false, docker:) {
    Ok(_) => assert false, "accepted a differing alias"
    Err(error) => assert error.message == "alias C.UTF-8 differs from C.utf8"
  }

  fp"{root}/tools/frames.out".write(framed(all_names.len()))
  fp"{root}/tools/sort.out".write("sort (GNU coreutils) 9.4\n")
  match lm.generate(root, "other", false, docker:) {
    Ok(_) => assert false, "accepted another coreutils"
    Err(error) => assert error.message == "unexpected GNU oracle: sort (GNU coreutils) 9.4"
  }

  assert ! fp"{root}/{lm.OUTPUT}".exists()?, "a failed projection writes nothing"
  fp"{root}/tools/docker".write("#!/bin/sh\nexit 3\n", mode: 0o755)
  match lm.generate(root, "it's", false, docker:) {
    Ok(_) => assert false, "accepted a failed run"
    Err(error) => assert error.message == f"Command '['{docker}', 'run', '--rm', \"it's\", 'locale', '-a']' returned non-zero exit status 3."
  }
}
