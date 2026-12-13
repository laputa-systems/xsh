type Total = {size: Int, name: Str}

proc files_of(top: Path) -> Result[List[Path]] {
  let info = fs.stat(top)?
  if info.kind == "file" {
    return Ok([top])
  }

  if info.kind != "dir" {
    return Ok([])
  }

  fs.walk(top, gitignore: false, hidden: true)? |> where { .kind == "file" } |> map .path
}

let root = p"/work/root"
if ! (root.is_dir() ?? false) {
  eprint "du: /work/root is not a directory"
  exit 2
}

var seen: Map[Bool] = {}
var totals: List[Total] = []
for name in fs.children(root)? |> map .name |> sort() {
  var size = 0
  for file in files_of(fp"{root}/{name}")? {
    let info = fs.stat(file)?
    let key = f"{info.dev}:{info.ino}"
    if key not in seen {
      seen[key] = true
      size += info.size
    }
  }

  totals += [Total(size:, name:)]
}

for total in totals |> sort-by(desc: true) .size {
  print f"{total.size}\t{total.name}"
}
