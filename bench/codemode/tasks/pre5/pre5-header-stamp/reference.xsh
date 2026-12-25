type Report = {file: Str, status: Str}

pure after_line(text: Str, line: Str) -> Str {
  let end = line.byte_len()
  if end == text.byte_len() {
    return ""
  }
  let data = bytes.from_text(text)
  let start = end + 1
  let tail = data[start..]
  tail.utf8()?
}

pure valid_header(line: Str, marker_size: Int) -> Bool {
  let size = line.byte_len()
  if size < marker_size + 2 {
    return false
  }
  let space = line.byte_at(marker_size) ?? -1
  if space != 32 {
    return false
  }
  let start = marker_size + 1
  for i in range(size - start) {
    let b = line.byte_at(start + i) ?? -1
    let letter = (b >= 65 and b <= 90) or (b >= 97 and b <= 122)
    let digit = b >= 48 and b <= 57
    if !(letter or digit or b == 46 or b == 45) {
      return false
    }
  }
  true
}

if args.len() != 0 {
  eprint "This program takes no arguments."
  exit 2
}

let list_file = p"/work/files.txt"
let listed = list_file.read_lines()?
let names = listed |> sort()
var reports: List[Report] = []
var stopped = false

for name in names {
  continue if name == ""
  let file = p"/work" / name
  let exists = file.exists()?
  if !exists {
    reports += [Report(file: name, status: "missing")]
    stopped = true
    break
  }

  let prefix = if name.ends_with(".sh") {
    "#"
  } else if name.ends_with(".js") {
    "//"
  } else {
    "--"
  }
  let marker = prefix + " SPDX-License-Identifier:"
  let canonical = marker + " MIT\n"
  let original = file.read_text()?
  let first = original.split("\n").get(0) ?? ""
  var before = ""
  var rest = original
  if first.starts_with("#!") {
    before = first + "\n"
    rest = after_line(original, first)
  }

  let inspected = rest.split("\n").get(0) ?? ""
  let old_header = inspected.starts_with(marker)
  if old_header {
    if !valid_header(inspected, marker.byte_len()) {
      reports += [Report(file: name, status: "malformed")]
      stopped = true
      break
    }
    rest = after_line(rest, inspected)
  }

  let updated = before + canonical + rest
  if updated == original {
    reports += [Report(file: name, status: "unchanged")]
    continue
  }

  let saved = run.text stat -c "%a" $file
  file.write(updated)
  let current = run.text stat -c "%a" $file
  if saved != current {
    let mode = saved.trim()
    run chmod $mode $file
  }

  let status = if old_header { "refreshed" } else { "inserted" }
  reports += [Report(file: name, status: status)]
}

print (json.encode(reports)?)
if stopped {
  eprint "Stopped at a missing file or a malformed SPDX header."
  exit 4
}
