const number = rx"^(0|[1-9][0-9]*)$"
const suffix_shape = rx"^[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*$"
const date_shape = rx"^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$"

type Version = {major: Int, minor: Int, patch: Int, has_suffix: Bool}

pure parse_version(text: Str) -> Version? {
  let halves = text.split("-", 1)
  let numbers = halves[0].split(".")
  if numbers.len() != 3 {
    return null
  }

  for part in numbers {
    if ! number.matches(part) {
      return null
    }
  }

  let has_suffix = halves.len() == 2
  if has_suffix and ! suffix_shape.matches(halves[1]) {
    return null
  }

  Version(
    major: numbers[0].parse_int() ?? 0,
    minor: numbers[1].parse_int() ?? 0,
    patch: numbers[2].parse_int() ?? 0,
    has_suffix:,
  )
}

proc fail(message: Str) {
  eprint f"bump: {message}"
  exit 2
}

if args.len() != 2 {
  fail("usage: bump LEVEL DATE")
}

let level = args[0]
let date = args[1]
if level not in ["major", "minor", "patch"] {
  fail(f"unknown level {level}")
}

if ! date_shape.matches(date) {
  fail(f"bad date {date}")
}

let raw = match p"/work/VERSION".read_text() {
  Ok(text) => text
  Err(_) => {
    fail("cannot read VERSION")
    ""
  }
}

let old = raw.trim()
let parsed = parse_version(old)
if parsed == null {
  eprint f"bump: not a version: {old}"
  exit 2
}

let next = if level == "major" {
  f"{parsed.major + 1}.0.0"
} else if level == "minor" {
  if parsed.has_suffix and parsed.patch == 0 { f"{parsed.major}.{parsed.minor}.0" } else { f"{parsed.major}.{parsed.minor + 1}.0" }
} else if parsed.has_suffix {
  f"{parsed.major}.{parsed.minor}.{parsed.patch}"
} else {
  f"{parsed.major}.{parsed.minor}.{parsed.patch + 1}"
}

let heading = f"## {next} - {date}\n\n"
let changelog = p"/work/CHANGELOG.md"
let current = if changelog.exists()? { changelog.read_text()? } else { "" }

var offset = 0
var at: Int? = null
for line in current.split("\n") {
  if line.starts_with("## ") {
    at = offset
    break
  }

  offset += line.byte_len() + 1
}

let updated = if current == "" {
  heading
} else if at != null {
  current.byte_slice(0, at) + heading + current.byte_slice(at, current.byte_len() - at)
} else {
  current + "\n" + heading
}

p"/work/VERSION".write(next + "\n")
changelog.write(updated)
print f"{old} -> {next}"
