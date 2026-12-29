type Replacement = {path: Str, source: Str, size: Int}
type ReportRow = {path: Str, source: Str, status: Str}

if args.len() != 0 {
  eprint "This program takes no arguments."
  exit 2
}

let root = p"/work/tree"
var occupied: Map[Bool] = {}
var files: List[Str] = []

for entry in fs.walk(root, gitignore: false, hidden: true)? {
  let relative = entry.path.relative_to(root).bytes().utf8()?
  occupied[relative] = true
  if entry.kind == "file" {
    files += [relative]
  }
}

var buckets: Map[List[Str]] = {}
var plan: List[Replacement] = []

for relative in files |> sort() {
  let file = root / relative
  let metadata = run.text stat -c "%h %a" -- $file
  let fields = metadata.fields()
  continue when fields[0] != "1"

  let content = file.read_bytes()?
  let digest = content.sha256().hex()
  let key = f"{fields[1]}:{digest}"
  let keepers: List[Str] = buckets.get(key) ?? []
  var source = ""

  if !keepers.is_empty() {
    let exact = content.hex()?
    for keeper in keepers {
      let original = (root / keeper).read_bytes()?
      if original.hex()? == exact {
        source = keeper
        break
      }
    }
  }

  if source == "" {
    buckets[key] = keepers + [relative]
  } else {
    plan += [Replacement(path: relative, source: source, size: content.len())]
  }
}

var serial = 0
var saved = 0
var failed = false
var results: List[ReportRow] = []

for job in plan {
  let source = root / job.source
  let destination = root / job.path
  let parent = destination.parent() ?? root
  var temporary = parent / f".dedup-{serial}"
  while occupied.get(temporary.relative_to(root).bytes().utf8()?) ?? false {
    serial += 1
    temporary = parent / f".dedup-{serial}"
  }
  serial += 1

  var status = "failed"
  let created = run.capture --text ln -T -- $source $temporary
  if created.status.ok {
    # Both paths are in the same directory, so mv can replace by rename.
    let renamed = run.capture --text mv -fT -- $temporary $destination
    if renamed.status.ok {
      status = "linked"
      saved += job.size
    } else {
      temporary.remove()?
    }
  }

  if status == "failed" {
    failed = true
  }
  results += [ReportRow(path: job.path, source: job.source, status: status)]
}

print (json.encode({bytes_saved: saved, results: results})?)
if failed {
  eprint "One or more duplicate files could not be replaced."
  exit 4
}
