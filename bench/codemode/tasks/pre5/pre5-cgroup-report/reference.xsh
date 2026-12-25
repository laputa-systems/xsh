type Group = {dir: Path, label: Str}
type Row = {path: Str, current: Int, limit: Int, pids: Int}

pure parse_counter(text: Str) -> Int {
  var length = text.byte_len()
  if text.ends_with("\n") {
    length = length - 1
  }
  if length == 0 {
    return -1
  }

  var value = 0
  for i in range(length) {
    let digit = (text.byte_at(i) ?? -1) - 48
    if digit < 0 or digit > 9 {
      return -1
    }
    value = value * 10 + digit
    if value > 1000000000000 {
      return -1
    }
  }
  value
}

if args.len() != 1 {
  eprint "usage: main.xsh DIR"
  exit 2
}

let directory = args[0]
if directory.is_empty() {
  eprint "DIR must name a listable directory"
  exit 2
}
let root = fp"{directory}"
if fs.children(root) is Err(_) {
  eprint "cannot list DIR"
  exit 2
}

var pending: List[Group] = [Group(dir: root, label: ".")]
var near: List[Row] = []
var skipped: List[Str] = []

while pending.len() > 0 {
  let last = pending.len() - 1
  let group = pending[last]
  pending = pending[0..last]

  for entry in fs.children(group.dir)? {
    if entry.kind == "dir" {
      let relative = entry.path.relative_to(root).display()
      pending += [Group(dir: entry.path, label: relative)]
    }
  }

  let current = parse_counter((group.dir / "memory.current").read_text() ?? "")
  let pids = parse_counter((group.dir / "pids.current").read_text() ?? "")
  let max_text = (group.dir / "memory.max").read_text() ?? ""
  let unlimited = max_text == "max" or max_text == "max\n"
  let limit = if unlimited { 0 } else { parse_counter(max_text) }

  if current < 0 or pids < 0 or limit < 0 {
    skipped += [group.label]
  } else {
    if !unlimited and 4 * current >= 3 * limit {
      near += [Row(path: group.label, current: current, limit: limit, pids: pids)]
    }
  }
}

let sorted_near = near |> sort-by .path
let sorted_skipped = skipped |> sort()
print (json.encode({near: sorted_near, skipped: sorted_skipped})?)

if skipped.len() > 0 {
  eprint "some groups had missing or malformed counters"
  exit 4
}
