##! Measures three transcript escaping representations on fixed synthetic input.
##! Run: xsh dev/performance/transcript-escape.xsh -- --rounds 9
##! Each line is a checked raw wall-time sample, in nanoseconds. Round 0 is
##! a warm-up; rotating and reversing later rounds limits order effects.
const hex_digits = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "a", "b", "c", "d", "e", "f"]

const modes = ["run-copy", "per-byte", "hoisted"]
const normal = "case-alpha/status=ok path=/var/example/main result:17 "
const sparse_escape = b"\n''\x00\xff\\\x7f\x01\xfe\r\t"
const sparse_rendered = r"\n\'\'\x00\xff\\\x7f\x01\xfe\x0d\x09"
const dense_block = b"test 'name'=\\\n\x00\xff\x80\x7f\r\t 0123-\x01"
const dense_rendered = r"test \'name\'=\\\n\x00\xff\x80\x7f\x0d\x09 0123-\x01"

type Cohort = {name: Str, input: Bytes, expected: Str}
type Sample = {shape: Str, mode: Str, round: Int, nanoseconds: Int}

pure needs_escape(code: Int) -> Bool {
  code < 32 or code >= 127 or code == 92 or code == 39
}

pure escape_code(code: Int) -> Str {
  match code {
    10 => r"\n"
    92 => r"\\"
    39 => r"\'"
    else => r"\x" + hex_digits[code / 16] + hex_digits[code % 16]
  }
}

pure run_copy(data: Bytes) -> Str {
  var start = 0
  var index = 0
  let out: List[Str] = collect {
    for code in data {
      if code < 32 or code >= 127 or code == 92 or code == 39 {
        yield @[data[start..index].utf8() ?? "", escape_code(code)]
        start = index + 1
      }

      index += 1
    }

    yield data[start..].utf8() ?? ""
  }
  out.join("")
}

pure per_byte(data: Bytes) -> Str {
  var index = 0
  let out: List[Str] = collect {
    for code in data {
      if code < 32 or code >= 127 or code == 92 or code == 39 {
        yield escape_code(code)
      } else {
        yield data[index..index + 1].utf8() ?? ""
      }

      index += 1
    }
  }
  out.join("")
}

pure hoisted(data: Bytes, table: List[Str]) -> Str {
  let out: List[Str] = collect {
    for code in data { yield table[code] }
  }
  out.join("")
}

pure cases() -> List[Cohort] {
  let plain = [normal for _ in range(2400)].join("")
  let prefix = [normal for _ in range(8)].join("")
  let sparse_block = bytes.concat([bytes.from_text(prefix), sparse_escape])
  [
    Cohort(name: "plain", input: bytes.from_text(plain), expected: plain),
    Cohort(name: "sparse", input: bytes.concat([sparse_block for _ in range(307)]), expected: [prefix + sparse_rendered for _ in range(307)].join("")),
    Cohort(name: "dense", input: bytes.concat([dense_block for _ in range(4730)]), expected: [dense_rendered for _ in range(4730)].join("")),
  ]
}

proc sample(case: Cohort, mode: Str, round: Int, table: List[Str]) -> Result[Sample, Error] {
  let started = time.monotonic()?
  let rendered = match mode {
    "run-copy" => run_copy(case.input)
    "per-byte" => per_byte(case.input)
    else => hoisted(case.input, table)
  }
  let nanoseconds = time.monotonic()? - started
  guard rendered == case.expected else { fail f"{case.name}/{mode}: transcript differs from the oracle" }
  Sample(shape: case.name, mode:, round:, nanoseconds:)
}

cli main(rounds: UInt = 9) {
  guard rounds > 0 and rounds <= 99 else { fail "rounds must be between 1 and 99" }
  let table = [if needs_escape(code) { escape_code(code) } else { (bytes.from_ints([code]) ?? b"").utf8() ?? "" } for code in range(256)]
  let samples: List[Sample] = collect {
    for case in cases() {
      for round in range(rounds + 1) {
        for arm in range(modes.len()) {
          let shift = round % modes.len()
          let index = if round / modes.len() % 2 == 0 { arm } else { modes.len() - 1 - arm }
          let observed = sample(case, modes[(index + shift) % modes.len()], round, table)?
          yield observed when round > 0
        }
      }
    }
  }
  for observed in samples { print json.encode(observed)? }
}
