type Addition = {name: Str, uid: Int, gid: Int}

pure decimal_id(text: Str) -> Int {
  var start = 0
  for i in range(text.byte_len()) {
    if (text.byte_at(i) ?? -1) != 48 {
      break
    }
    start += 1
  }
  if start == text.byte_len() {
    0
  } else {
    text[start..].parse_int_decimal()?
  }
}

pure append_records(original: Str, records: Str) -> Str {
  if original.is_empty() or original.ends_with("\n") {
    original + records
  } else {
    original + "\n" + records
  }
}

proc file_mode(file: Path) -> Str {
  let out = run.capture --text stat -c "%a" -- $file
  if out.status.ok {
    out.stdout.trim()
  } else {
    let mode = run.text stat -f "%Lp" $file
    mode.trim()
  }
}

proc write_preserving_mode(file: Path, text: Str) {
  let before = file_mode(file)?
  file.write(text)?
  let after = file_mode(file)?
  if before != after {
    run chmod -- $before $file
  }
}

if args.len() != 0 {
  eprint "This program takes no arguments."
  exit 2
}

let wanted = p"/work/wanted.txt".read_text()?
var requested: Map[Bool] = {}
for name in wanted.split("\n") {
  if name.is_empty() {
    continue
  }
  if name.starts_with(" ") or name.ends_with(" ") {
    eprint "Requested names must not have surrounding spaces."
    exit 2
  }
  requested[name] = true
}

let passwd_file = p"/work/passwd"
let group_file = p"/work/group"
let passwd_text = passwd_file.read_text()?
let group_text = group_file.read_text()?
var users: Map[Bool] = {}
var groups: Map[Bool] = {}
var used: List[Bool] = [false, false, false, false, false]

for line in passwd_text.split("\n") {
  if line.is_empty() or line.starts_with("#") {
    continue
  }
  let fields = line.split(":")
  users[fields[0]] = true
  let uid = decimal_id(fields[2])
  if uid >= 4100 and uid <= 4104 {
    used[uid - 4100] = true
  }
}

for line in group_text.split("\n") {
  if line.is_empty() or line.starts_with("#") {
    continue
  }
  let fields = line.split(":")
  groups[fields[0]] = true
  let gid = decimal_id(fields[2])
  if gid >= 4100 and gid <= 4104 {
    used[gid - 4100] = true
  }
}

var plan: List[Addition] = []
let names = requested.keys() |> sort()
for name in names {
  if users.get(name) ?? false {
    continue
  }
  if groups.get(name) ?? false {
    eprint f"Group already exists: {name}"
    exit 4
  }

  var id = 0
  for i in range(5) {
    if !used[i] {
      used[i] = true
      id = 4100 + i
      break
    }
  }
  if id == 0 {
    eprint f"No available UID and GID for {name}."
    exit 4
  }
  plan += [Addition(name: name, uid: id, gid: id)]
}

if !plan.is_empty() {
  var passwd_records = ""
  var group_records = ""
  for entry in plan {
    passwd_records += f"{entry.name}:x:{entry.uid}:{entry.gid}::/nonexistent:/usr/sbin/nologin\n"
    group_records += f"{entry.name}:x:{entry.gid}:\n"
  }
  write_preserving_mode(passwd_file, append_records(passwd_text, passwd_records))?
  write_preserving_mode(group_file, append_records(group_text, group_records))?
}

print (json.encode(plan)?)
