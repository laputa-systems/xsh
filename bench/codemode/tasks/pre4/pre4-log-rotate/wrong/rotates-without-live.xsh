const digits = rx"^[0-9]+$"
const rotated_shape = rx"^app[.]log[.]([1-9][0-9]*)$"

proc usage(message: Str) {
  eprint f"log-rotate: {message}"
  exit 2
}

if args.len() != 3 {
  usage("usage: log-rotate DIR MAX_BYTES KEEP")
}

let dir = fp"{args[0]}"
if ! (dir.is_dir() ?? false) {
  usage(f"{dir} is not a directory")
}

if ! digits.matches(args[1]) or ! digits.matches(args[2]) {
  usage("MAX_BYTES and KEEP must be decimal integers")
}

let max_bytes = args[1].parse_int() ?? 0
let keep = args[2].parse_int() ?? 0
if max_bytes <= 0 or keep <= 0 {
  usage("MAX_BYTES and KEEP must be positive")
}

type Live = {size: Int}
type Rotated = {number: Int, path: Path}

var live: Live? = null
var rotated: List[Rotated] = []
for entry in fs.children(dir)? |> collect() {
  if entry.name == "app.log" {
    if entry.kind != "file" {
      usage("app.log is not a regular file")
    }
    live = Live(size: entry.size)
  } else if entry.kind == "file" {
    let parts = rotated_shape.captures(entry.name)
    if ! parts.is_empty() {
      let number = parts[1].parse_int() ?? 0
      rotated += [Rotated(number: number, path: entry.path)]
    }
  }
}

let size = live?.size ?? max_bytes + 1
if size <= max_bytes {
  exit 0
}

for item in rotated |> sort-by(desc: true) .number {
  if item.number + 1 > keep {
    item.path.remove()?
  } else {
    item.path.rename(to: fp"{dir}/app.log.{item.number + 1}")?
  }
}

let live_path = fp"{dir}/app.log"
live_path.rename(to: fp"{dir}/app.log.1")?
