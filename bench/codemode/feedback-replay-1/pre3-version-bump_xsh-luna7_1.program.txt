const version_pattern = rx"^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*)?$"
const date_pattern = rx"^[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])$"

pure increment_decimal(value: Str) -> Str {
  var result = ""
  var carry = true
  let length = value.count_chars()

  for j in range(length) {
    let i = length - 1 - j
    let digit = value[i..i + 1]
    if carry {
      if digit == "9" {
        result = "0" + result
      } else {
        let next = match digit {
          "0" => "1"
          "1" => "2"
          "2" => "3"
          "3" => "4"
          "4" => "5"
          "5" => "6"
          "6" => "7"
          "7" => "8"
          "8" => "9"
          else => digit
        }
        result = next + result
        carry = false
      }
    } else {
      result = digit + result
    }
  }

  if carry {
    result = "1" + result
  }
  result
}

if args.len() != 2 {
  eprint "expected LEVEL and DATE"
  exit 2
}

let level = args[0]
let date = args[1]

if level != "major" and level != "minor" and level != "patch" {
  eprint "LEVEL must be major, minor, or patch"
  exit 2
}

if !date_pattern.matches(date) {
  eprint "DATE must be YYYY-MM-DD"
  exit 2
}

let version_file = p"/work/VERSION"
let changelog_file = p"/work/CHANGELOG.md"

let version_read = version_file.read_text()
let version_text = match version_read {
  Ok(text) => text.trim()
  Err(error) => {
    eprint f"cannot read /work/VERSION: {error.message}"
    exit 2
  }
}

if !version_pattern.matches(version_text) {
  eprint "invalid version in /work/VERSION"
  exit 2
}

let version_parts = version_text.split("-", maxsplit: 1)
let number_parts = version_parts[0].split(".")
let major = number_parts[0]
let minor = number_parts[1]
let patch = number_parts[2]
let has_suffix = version_parts.len() == 2

let new_version = if level == "major" {
  f"{increment_decimal(major)}.0.0"
} else if level == "minor" {
  f"{major}.{increment_decimal(minor)}.0"
} else if has_suffix {
  f"{major}.{minor}.{patch}"
} else {
  f"{major}.{minor}.{increment_decimal(patch)}"
}

let changelog_exists_result = changelog_file.exists()
let changelog_exists = match changelog_exists_result {
  Ok(exists) => exists
  Err(error) => {
    eprint f"cannot access /work/CHANGELOG.md: {error.message}"
    exit 2
  }
}

let changelog_text = if changelog_exists {
  let changelog_read = changelog_file.read_text()
  match changelog_read {
    Ok(text) => text
    Err(error) => {
      eprint f"cannot read /work/CHANGELOG.md: {error.message}"
      exit 2
    }
  }
} else {
  ""
}

let heading = f"## {new_version} - {date}"
var before = ""
var after = ""
var line = ""
var found_heading = false

for i in range(changelog_text.count_chars()) {
  let character = changelog_text[i..i + 1]
  if found_heading {
    after += character
  } else if character == "\n" {
    if line.starts_with("## ") {
      found_heading = true
      after = line + "\n"
    } else {
      before += line + "\n"
    }
    line = ""
  } else {
    line += character
  }
}

if found_heading {
  changelog_text = before + heading + "\n\n" + after
} else {
  before += line
  if before == "" {
    changelog_text = heading + "\n\n"
  } else {
    changelog_text = before + "\n" + heading + "\n\n"
  }
}

version_file.write(new_version + "\n")?
changelog_file.write(changelog_text)?
print f"{version_text} -> {new_version}"
