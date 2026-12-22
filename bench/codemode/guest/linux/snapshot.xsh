##! Encode only the approved regular files as a single serial frame.

const work = p"/work"
const pair = p"/pair"

let root = fs.open_root(work)?
defer { root.close() }
let paired = pair.exists()
let files = if paired {
  let name = pair.read_text()?
  [f"{name}.xsh", f"{name}_test.xsh"]
} else { ["solution.xsh"] }
let bound = if paired { 32768 } else { 16384 }
let parts = collect {
  for name in files {
    let file = work / name
    if !file.exists() {
      print "-"
      exit 0
    }
    match root.read_regular(file.strip_prefix(work)?, max_bytes: bound) {
      Ok(entry) if entry.size > 0 => yield entry.data.base64()
      else => {
        print "!"
        exit 0
      }
    }
  }
}
print (parts.join(separator: " "))
