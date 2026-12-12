##! Regenerates the sed differential tables next to this file.
##!
##! Run from the repository root with a container runtime available:
##!   xsh core/tests/data/sed/regenerate.xsh -- oracle            # rewrite cases.jsonl, fixtures/ and expected.txt
##!   xsh core/tests/data/sed/regenerate.xsh -- oracle PATTERN    # print the transcript of the matching cases only
##! The table is cases.xsh (inputs and arguments). GNU sed in the xsh-oracle container, run through
##! dev/reference/oracle.sh, produces the expected transcript; the native test in core/tests/test-sed.xsh reads
##! cases.jsonl, fixtures/ and expected.txt only, so it needs no container. PATTERN is a regular expression matched
##! against case names. Cases that carry a `skip` reason are recorded from the oracle but not compared.
use cases

const hex_digits = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f"]

pure hex_byte(value: Int) -> Str {
  hex_digits[value / 16] + hex_digits[value % 16]
}

# The transcript's quoting of a byte string: printable ASCII stays, `\n`, `\\` and `\'` are escaped, and every other
# byte is written as `\xHH`. Runs of plain bytes are copied as one slice.
pure escaped(data: Bytes) -> Str {
  var start = 0
  var index = 0
  let out: List[Str] = collect {
    for code in data {
      if code < 32 or code >= 127 or code == 92 or code == 39 {
        yield @[data[start..index].utf8() ?? "", escaped_byte(code)]
        start = index + 1
      }

      index += 1
    }

    yield data[start..].utf8() ?? ""
  }
  out.join("")
}

pure escaped_byte(code: Int) -> Str {
  match code {
    10 => r"\n"
    92 => r"\\"
    39 => r"\'"
    else => r"\x" + hex_byte(code)
  }
}

pure trailing_newlines_removed(data: Bytes) -> Bytes {
  var end = data.len()
  while end > 0 and data.byte_at(end - 1) == 10 { end -= 1 }
  data[..end]
}

pure quoted(word: Str) -> Str {
  f"'{word.replace("'", with: r"'\''")}'"
}

# GNU sed names its temporary in-place file sedXXXXXX with six random characters.
pure masked_temporaries(data: Bytes) -> Bytes {
  var start = 0
  var index = 0
  let parts: List[Bytes] = collect {
    while index + 9 <= data.len() {
      if data[index..index + 3] == b"sed" and random_suffix(data[index + 3..index + 9]) {
        yield @[data[start..index], b"sedXXXXXX"]
        index += 9
        start = index
      } else {
        index += 1
      }
    }

    yield data[start..]
  }
  bytes.concat(parts)
}

pure random_suffix(data: Bytes) -> Bool {
  for index in range(data.len()) {
    let code = data.byte_at(index) ?? 0
    let alphanumeric = (code >= 48 and code <= 57) or (code >= 65 and code <= 90) or (code >= 97 and code <= 122)
    return false unless alphanumeric
  }

  true
}

proc write_fixtures(root: Path) [fs, error] {
  root.mkdir()
  for fixture in cases.fixtures() {
    let file = fp"{root}/{fixture.name}"
    file.parent().mkdir()
    file.write(fixture.data)
  }
}

# The same script drives table run: only the `sed` found on PATH differs.
pure run_script(selected: List[cases.Case], prefix: Str) -> Str {
  var lines = ["fx=$1; out=$2; export LC_ALL=C", "mkdir -p \"$out\""]
  for index in range(selected.len()) {
    let case = selected[index]
    lines += [
      "rm -rf \"$out/w\"; cp -R \"$fx\" \"$out/w\"; cd \"$out/w\"",
      "ln -s a.txt link.txt; ln -s nowhere dangling; ln -s d dirlink; chmod 000 noaccess.txt; chmod 444 ro.txt; chmod 555 rodir",
    ]
    lines += case.setup
    let redirect = if case.stdin.is_empty() { "< /dev/null" } else { "< " + quoted(case.stdin) }
    let assignments: List[Str] = collect {
      for word in case.env {
        let at = word.find("=") ?? word.byte_len()
        yield f"{word[..at]}={quoted(word[at + 1..])} "
      }
    }
    let words = [quoted(argument) for argument in case.args]
    let command = f"{prefix}env {assignments.join("")} sed {words.join(" ")}"
    lines += [f"{command} {redirect} > \"\$out/{index}.o\" 2> \"\$out/{index}.e\"; echo $? > \"\$out/{index}.s\""]
    for shown in range(case.show.len()) {
      let file = quoted(case.show[shown])
      let base = f"\"\$out/{index}.f{shown}\""
      lines += [
        f"if [ -L {file} ]; then echo L > {base}.k; readlink {file} > {base}; "
          + f"elif [ -d {file} ]; then echo D > {base}.k; : > {base}; "
          + f"elif [ -f {file} ]; then echo F > {base}.k; cat {file} > {base} 2>/dev/null; stat -c %a {file} > {base}.m; "
          + f"else echo A > {base}.k; : > {base}; fi",
      ]
    }

    lines += ["chmod -R u+rwx \"$out/w\" 2>/dev/null; cd \"$out\""]
  }

  lines.join("\n") + "\n"
}

proc transcript(selected: List[cases.Case], out: Path) [fs, error] -> Result[Str] {
  var chunks = []
  for index in range(selected.len()) {
    let case = selected[index]
    let status = fp"{out}/{index}.s".read_text()?.trim().parse_int() ?? -1
    let stdout = fp"{out}/{index}.o".read_bytes()?
    let stderr = masked_temporaries(fp"{out}/{index}.e".read_bytes()?)
    var lines = [f"case {case.name}", f"status {status}", f"stdout '{escaped(stdout)}'", f"stderr '{escaped(stderr)}'"]
    for shown in range(case.show.len()) {
      let file = case.show[shown]
      let base = f"{out}/{index}.f{shown}"
      let kind = fp"{base}.k".read_text()?.trim()
      lines += [
        match kind {
          "A" => f"file {file} absent",
          "D" => f"file {file} directory",
          "L" => f"file {file} symlink '{escaped(trailing_newlines_removed(fp"{base}".read_bytes()?))}'",
          else => f"file {file} mode {fp"{base}.m".read_text()?.trim()} '{escaped(fp"{base}".read_bytes()?)}'",
        },
      ]
    }

    chunks += [lines.join("\n") + "\n"]
  }

  Ok(chunks.join(""))
}

proc run_oracle(work: Path, selected: List[cases.Case]) [fs, process, error] -> Result[Str] {
  let mount = fp"{work}/mnt"
  write_fixtures(fp"{mount}/fx")
  fp"{mount}/run.sh".write(run_script(selected, "timeout 10 "))
  run chmod -R a+rwX $mount
  let oracle = fp"{fs.cwd()?}/dev/reference/oracle.sh"
  run $oracle --mount $mount --rw -- sh /fixture/run.sh /fixture/fx /fixture/out
  transcript(selected, fp"{mount}/out")
}

# One JSON value as Python's json.dumps(ensure_ascii=True) writes it: non-ASCII text becomes \uXXXX escapes.
proc ascii_json(text: Str) [error] -> Result[Str] {
  let encoded = json.encode(text)?
  let out: List[Str] = collect {
    for character in encoded {
      let data = bytes.from_text(character)
      if data.len() == 1 {
        yield character
      } else {
        let point = code_point(data)
        if point >= 65536 {
          let offset = point - 65536
          yield @[utf16_escape(55296 + offset / 1024), utf16_escape(56320 + offset % 1024)]
        } else {
          yield utf16_escape(point)
        }
      }
    }
  }
  Ok(out.join(""))
}

# The scalar value of one UTF-8 encoded character.
pure code_point(data: Bytes) -> Int {
  let lead = data.byte_at(0) ?? 0
  var point = match data.len() {
    2 => lead - 192,
    3 => lead - 224,
    else => lead - 240,
  }
  for index in range(1, data.len()) { point = point * 64 + (data.byte_at(index) ?? 128) - 128 }
  point
}

pure utf16_escape(unit: Int) -> Str {
  r"\u" + hex_byte(unit / 256) + hex_byte(unit % 256)
}

proc json_list(words: List[Str]) [error] -> Result[Str] {
  var items = [ascii_json(word)? for word in words]
  Ok("[" + items.join(", ") + "]")
}

# A cases.jsonl row, keys in the order the native test documents them.
proc json_row(case: cases.Case) [error] -> Result[Str] {
  let environment = case.env |> sort-by { |word| word.split("=")[0] }
  let fields = [
    f"\"name\": {ascii_json(case.name)?}",
    f"\"args\": {json_list(case.args)?}",
    f"\"stdin\": {ascii_json(case.stdin)?}",
    f"\"show\": {json_list(case.show)?}",
    f"\"env\": {json_list(environment)?}",
    f"\"setup\": {json_list(case.setup)?}",
    f"\"skip\": {ascii_json(case.skip)?}",
  ]
  Ok("{" + fields.join(", ") + "}")
}

## Run the oracle over the table and rewrite cases.jsonl, fixtures/ and expected.txt, or print the transcript of the
## cases whose name matches PATTERN.
cli main oracle(...pattern: List[Str]) {
  assert pattern.len() <= 1, "at most one PATTERN"
  let table = cases.all()
  let selected = if pattern.is_empty() {
    table
  } else {
    let matcher = regex.compile(pattern[0])?
    table |> where { |case| matcher.matches(case.name) }
  }
  let here = fp"{fs.cwd()?}/core/tests/data/sed"
  tempdir work {
    let text = run_oracle(work, selected)?
    if pattern.is_empty() {
      fp"{here}/expected.txt".write(text)
      var rows = [json_row(case)? + "\n" for case in table]
      fp"{here}/cases.jsonl".write(rows.join(""))
      fp"{here}/fixtures".remove()
      write_fixtures(fp"{here}/fixtures")
    } else {
      print $text
    }
  }
}
