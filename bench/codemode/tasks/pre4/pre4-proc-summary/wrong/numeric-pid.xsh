const digits = rx"^[0-9]+$"
const rss_form = rx"^[0-9]+ kB$"

type ProcRow = {pid: Str, name: Str, user: Str, size_kb: Int}
type UserTotal = {count: Int, size_kb: Int}
type UserRow = {user: Str, count: Int, size_kb: Int}
type Largest = {pid: Str, name: Str, size_kb: Int}

pure parse_proc(pid: Str, text: Str) -> ProcRow? {
  var name: Str? = null
  var user: Str? = null
  var rss: Str? = null
  var bad = false
  for line in text.split("\n") {
    if line == "" {
      continue
    }

    let parts = line.split(":", 1)
    if parts.len() != 2 {
      continue
    }

    let key = parts[0]
    let value = parts[1].trim()
    if key == "Name" {
      if name != null {
        bad = true
      } else {
        name = value
      }
    } else if key == "User" {
      if user != null {
        bad = true
      } else {
        user = value
      }
    } else if key == "VmRSS" {
      if rss != null {
        bad = true
      } else {
        rss = value
      }
    }
  }

  let name_text = name ?? ""
  let user_text = user ?? ""
  let rss_text = rss ?? ""
  if bad or name_text == "" or user_text == "" {
    return null
  }

  if ! rss_form.matches(rss_text) {
    return null
  }

  let size = rss_text.split(" ")[0].parse_int() ?? -1
  if size < 0 {
    return null
  }

  ProcRow(pid: pid, name: name_text, user: user_text, size_kb: size)
}

pure pid_num(pid: Str) -> Int {
  pid.parse_int() ?? 0
}

if args.len() != 1 {
  eprint "usage: proc-summary DIR"
  exit 2
}

let dir = fp"{args[0]}"
if ! (dir.is_dir() ?? false) {
  eprint f"{dir} is not a readable directory"
  exit 2
}

let children = match fs.children(dir) {
  Ok(found_entries) => found_entries |> sort-by .name |> collect()
  Err(_) => {
    eprint f"{dir} is not a readable directory"
    exit 2
  }
}

var skipped: List[Str] = []
var procs: List[ProcRow] = []
for entry in children {
  if ! digits.matches(entry.name) {
    continue
  }

  if entry.kind != "file" {
    skipped += [entry.name]
    continue
  }

  var text: Str? = null
  match entry.path.read_text() {
    Ok(found) => text = found
    Err(_) => {}
  }

  if text == null {
    skipped += [entry.name]
  } else if let item = parse_proc(entry.name, text ?? "") {
    procs += [item]
  } else {
    skipped += [entry.name]
  }
}

var totals: Map[UserTotal] = {}
for item in procs {
  let old = totals.get(item.user) ?? UserTotal(count: 0, size_kb: 0)
  totals = totals.set(item.user, UserTotal(count: old.count + 1, size_kb: old.size_kb + item.size_kb))
}

var users: List[UserRow] = []
for user in totals.keys() |> sort() {
  let total = totals.get(user) ?? UserTotal(count: 0, size_kb: 0)
  users += [UserRow(user: user, count: total.count, size_kb: total.size_kb)]
}

var largest: List[Largest] = []
var taken: List[Str] = []
for turn in range(3) {
  var best_pid = ""
  var best_name = ""
  var best_size = -1
  for item in procs {
    if item.pid in taken {
      continue
    }

    var better = item.size_kb > best_size
    if item.size_kb == best_size and pid_num(item.pid) < pid_num(best_pid) {
      better = true
    }

    if better {
      best_pid = item.pid
      best_name = item.name
      best_size = item.size_kb
    }
  }

  if best_pid != "" {
    taken += [best_pid]
    largest += [Largest(pid: best_pid, name: best_name, size_kb: best_size)]
  }
}

print (json.encode({skipped: skipped |> sort(), users: users, largest: largest})?)
