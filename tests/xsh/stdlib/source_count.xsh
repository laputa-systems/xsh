use stdlib.source_count as counts

test test_plain_counts_lines_without_a_phantom_final_record {
  assert counts.plain(b"") == counts.Lines(total: 0, code: 0, comment: 0, blank: 0, shebang: 0)
  assert counts.plain(b"\n") == counts.Lines(total: 1, code: 0, comment: 0, blank: 1, shebang: 0)
  assert counts.plain(b"\xef\xbb\xbf") == counts.Lines(total: 0, code: 0, comment: 0, blank: 0, shebang: 0)
  assert counts.plain(b"\xef\xbb\xbf\r\n{}\n \t\x0b\x0c\r\n[]") == counts.Lines(total: 4, code: 2, comment: 0, blank: 2, shebang: 0)
}

test test_plain_counts_markers_as_data {
  let text = b"#!tool\n// text\n/* text */\n\xff\n\xc2\xa0\n\r"
  assert counts.plain(text) == counts.Lines(total: 6, code: 5, comment: 0, blank: 1, shebang: 0)
}

test test_xsh_counts_comment_shebang_and_multiline_strings {
  let text = b"#!/usr/bin/env -S xsh --\n# comment\nprint \"# literal\" # trailing\nlet a = r\"\"\"\n# content\n\n\"\"\"\n  # later\n"
  assert counts.xsh(text) == counts.Lines(total: 8, code: 4, comment: 2, blank: 1, shebang: 1)
  assert counts.xsh(b"#!/bin/sh\n#! /bin/xsh\n") == counts.Lines(total: 2, code: 0, comment: 2, blank: 0, shebang: 0)
  assert counts.xsh(b"\xef\xbb\xbf#! /bin/xsh --\n# end") == counts.Lines(total: 2, code: 0, comment: 1, blank: 0, shebang: 1)
}

type OracleFile = {language: Str, lines: counts.Lines}

proc loc_file(oracle: Str, path: Path) -> Result[OracleFile, Error] {
  let result = run.capture --text --timeout=10s $oracle --no-config --include-generated --output json-compact --verbose $path
  assert result.status.exited_with(0), result.stderr
  let value = json.decode(result.stdout)?.require(Map[Any])?
  let languages = value.get("languages")?.require(List[Any])?
  assert languages.len() == 1
  let language = languages[0].require(Map[Any])?
  let name = language.get("name")?.require(Str)?
  let total = value.get("totals")?.require(Map[Any])?
  let lines = total.get("lines")?.require(counts.Lines)?
  Ok(OracleFile(name, lines))
}

test test_xsh_differential_fixture { |ctx|
  let oracle = env.get("LOC_ORACLE") ?? { |_| test.skip("set LOC_ORACLE to the pinned loc executable"); return }
  let root = test.temp_dir(ctx, name: "source-count")?
  let file = fp"{root}/sample.xsh"
  let cases = [
    b"#!/usr/bin/env -S xsh --\n# comment\nprint \"#\" # code\n\n",
    b"#!/bin/xsh\n#one\r\n  # two\ncode # trailing\r\n  \t\r\n",
    b"\xef\xbb\xbf#! /bin/xsh --\n\xff text\n# end",
    b"#! /usr/bin/env -S xsh --\nprint r\"\"\"\n# inside\n\nlast\n\"\"\"\n# outside\n",
    b"print f\"\"\"before {\n# in hole\n{nested}\n}\n# in string\n\"\"\"\n# after\n",
    b"print \"\\\"# still string\"\n# after\nprint r\"\"\"quote \\\"\"\"\n# after raw\n",
    b"print \"continued\\\n# string text\n# comment\n",
    b"\n#!/bin/xsh\n",
    b"#!/usr/bin/env xshell\n#comment\n",
    b"#!/bin/xsh2\n",
    b"#!/bin/xsh_foo\n",
    b"#!/bin/xshell\n",
    b"  #! /usr/bin/env -S xsh --\r\n# after\r\n",
    b"print f\"\"\"{x + f\"{y}\"}\n# inside\n\"\"\"\n# after\n",
    b"f\"\"\"{\n# comment in hole\n{a: {b: 1}}\n}\n# in string\n\"\"\"\n",
    b"rx\"\"\"# literal\n# inside\n\"\"\"\n# outside\n",
    b"r\"unclosed\n# comment\n\"\"\"unterminated\n# code\n\n",
    b"not code \\\"quoted\n# comment\n",
    b"print f\"\"\"{{ escaped }}\n# inside\n\"\"\"\"\n# after\n",
    b"f\"{# end\n}r\"\"\"\n# inside raw\n\"\"\"\n# after\n",
  ]
  for data in cases {
    file.write(data)
    let reference = loc_file(oracle, file)?
    assert reference.language == "XSH"
    assert counts.xsh(data) == reference.lines, data.decode_lossy()
  }
}

test test_xsh_differential_stuff_sources {
  let oracle = env.get("LOC_ORACLE") ?? { |_| test.skip("set LOC_ORACLE to the pinned loc executable"); return }
  let root = env.get("STUFF_ROOT") ?? { |_| test.skip("set STUFF_ROOT to the Stuff checkout"); return }
  for relative in ["xsh/ci/path_filter.xsh", "xsh/fleet/claims.xsh", "xsh/repomod/binary_notes.xsh", "xsh/work-pilot/local_gate.xsh", "xsh/fleet/checkout.xsh", "xsh/fleet/claims_test.xsh", "xsh/repomod/binary_standard_test.xsh"] {
    let file = fp"{root}/{relative}"
    let reference = loc_file(oracle, file)?
    assert reference.language == "XSH", relative
    assert counts.xsh(file.read_bytes()?) == reference.lines, relative
  }
}
