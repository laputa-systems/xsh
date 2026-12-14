##! The consolidation fixtures: byte-stable inputs and independently computed
##! expected outputs of the consolidation workloads.
##!
##! `generate` writes the fixture tree of one package row count and
##! `snapshot` records every entry below a root. This is the XSH port of
##! `bench/consolidation/fixtures.py`: both write the same bytes, modes and
##! links. `dev/performance/consolidation-fixtures.xsh` is the command-line
##! entry. `validate_fixtures` checks a tree against the manifest that
##! `generate` wrote and the digest that `bench/consolidation/versions.lock.json`
##! pins; the comparative runner and `dev/performance/bench.xsh` both use it.
##!
##! The module imports nothing, so the comparative runner can load it from the
##! directory it mounts into its container.

## Package rows of the common fixture shapes.
export const PACKAGE_ROW_SHAPES = [2048, 4096, 8192]

## Package rows of the demanding fixture shapes.
export const DEMANDING_PACKAGE_ROW_SHAPES = [16384, 32768, 65536]

## One entry of a snapshot: `["link", mode, target]`, `["dir", mode]` or
## `["file", mode, sha256]`, with the permission bits as `mode`.
export type Entry = List[Any]

## The entries below a root by their path relative to it, in path order.
export type Snapshot = Map[Entry]

const capability_pattern = rx"^#define[ \t]+(CAP_[A-Z0-9_]+)[ \t]+([0-9]+)[ \t]*$"

# The errnos of an entry that is not there: ENOENT, EBADF, ENOTDIR and ELOOP,
# the ones for which Python's `Path.is_dir` answers false instead of failing.
const ABSENT_ERRNOS = [2, 9, 20, 40]

# The number of permission modes: Python's `stat.S_IMODE` keeps the bits below.
const MODE_MODULUS = 4096

# The rows whose package name the oracles of the fixtures single out.
const STALE_ROW = 19

const REPLACED_INDEX = 500

# The capability header of one repetition: lines that do and do not match the
# pipeline pattern, then eight long comment lines.
const HEADER_LINES = [
  "#define CAP_CHOWN 0\n",
  "#define\tCAP_NET_ADMIN\t0007 \t\n",
  "#define CAP_LAST_CAP (CAP_CHOWN)\n",
  "#define cap_bad 9\n",
  " #define CAP_INDENTED 10\n",
  "#define CAP_TRAILING 11 // ignored\n",
]

# `block` repeated `count` times, by doubling.
pure repeated(block: Bytes, count: Int) -> Bytes {
  var result = b""
  var piece = block
  var left = count
  while left > 0 {
    result = bytes.concat([result, piece]) when left % 2 == 1
    left = left / 2
    piece = bytes.concat([piece, piece]) when left > 0
  }

  result
}

pure header_block() -> Str {
  let comment = "/* " + ["x" for position in range(120)].join("") + " */\n"
  HEADER_LINES.join("") + [comment for position in range(8)].join("")
}

# The pipeline oracle of one header block: the lower-case name and the number
# of each `#define CAP_...` line that matches exactly.
pure pipeline_block(block: Str) -> Str {
  var rows = ""
  for line in block.split("\n") {
    let parts = capability_pattern.captures(line)
    rows += "{\"" + parts[1].lower() + "\"," + parts[2] + "},\n" when parts.len() == 3
  }

  rows
}

pure package_name(index: Int) -> Str {
  f"pkg-{index:05}"
}

pure row_text(name: Str, version: Int) -> Str {
  f"{{\"name\":\"{name}\",\"version\":{version}}}"
}

pure rows_text(rows: List[Str]) -> Str {
  "[" + rows.join(",") + "]\n"
}

# Whether anything, a link included, is at `entry`.
proc entry_present(entry: Path) [fs, error] -> Result[Bool, Error] {
  match fs.stat(entry, follow_symlinks: false) {
    Ok(_) => Ok(true)
    Err(failure) => {
      return Ok(false) when (failure.errno ?? 0) in ABSENT_ERRNOS
      Err(failure)
    }
  }
}

## The kind, permission bits and content or target of every entry below
## `root`, by relative path. A link is not followed.
export proc snapshot(root: Path) [fs, error] -> Result[Snapshot, Error] {
  var result: Snapshot = {}
  for entry in fs.walk(root, gitignore: false, hidden: true)? {
    let relative = entry.path.relative_to(root).display()
    continue when relative == "." or relative == ""
    let mode = entry.mode % MODE_MODULUS
    let row: Entry = match entry.kind {
      "symlink" => ["link", mode, entry.path.readlink()?.display()],
      "dir" => ["dir", mode],
      "file" => ["file", mode, hash.sha256(entry.path)?.hex()],
      else => { fail f"unsupported fixture kind: {entry.path}" },
    }
    result[relative] = row
  }

  Ok(result)
}

# Directories 0755 and regular files 0644, as the fixtures promise; a link is
# left as it is.
proc normalize_modes(root: Path) [fs, error] {
  root.chmod(0o755)
  for entry in fs.walk(root, gitignore: false, stat: false, hidden: true)? {
    continue when entry.path == root
    if entry.kind == "dir" {
      entry.path.chmod(0o755)
    } else if entry.kind == "file" {
      entry.path.chmod(0o644)
    }
  }

  Ok()
}

proc write_tree(tree: Path, package_rows: Int) [fs, error] {
  tree.mkdir()
  for directory in range(package_rows / 64) {
    let name = if directory % 2 == 1 { f".hidden-{directory:03}" } else { f"group-{directory:03}" }
    let folder = fp"{tree}/{name}"
    folder.mkdir()
    for file in range(32) {
      fp"{folder}/file {file:03} [x]*.txt".write("fixture\n")
    }

    if directory % 4 == 0 {
      fp"{folder}/.nested".mkdir()
      fp"{folder}/.nested/leaf".write("leaf\n")
    }
  }

  fp"{tree}/.gitignore".write("*.txt\n")
  fp"{tree}/link-directory".symlink(to: p"group-000")
  fp"{tree}/link-file".symlink(to: p"group-000/file 000 [x]*.txt")
  fp"{tree}/link-dangling".symlink(to: p"missing")
  fp"{tree}/link-parent".symlink(to: p".")
}

# The package index: rows from the last package to the first, with a stale
# duplicate of the replaced package at position `STALE_ROW`.
pure index_rows(package_rows: Int) -> List[Str] {
  let descending = [
    row_text(package_name(package_rows - 1 - step), package_rows - 1 - step)
    for step in range(package_rows)
  ]
  [@descending[..STALE_ROW], row_text(package_name(REPLACED_INDEX), -1), @descending[STALE_ROW..]]
}

# The package index after the replacement and the addition, sorted by name:
# both rows of the replaced package become the replacement.
pure updated_rows(package_rows: Int) -> List[Str] {
  let replacement = package_name(REPLACED_INDEX) |> row_text(_, 9000)
  let rows: List[Str] = collect {
    for index in range(package_rows) {
      if index == REPLACED_INDEX {
        yield replacement
        yield replacement
      } else {
        yield row_text(package_name(index), index)
      }
    }
  }
  [@rows, row_text("pkg-added", 1)]
}

## Writes the fixture tree of `package_rows` rows to the new directory
## `root`: inputs, expected outputs, and a manifest of every entry.
export proc generate(root: Path, package_rows = 2048) [fs, error] -> Result[Unit, Error] {
  let shapes = PACKAGE_ROW_SHAPES + DEMANDING_PACKAGE_ROW_SHAPES
  guard package_rows in shapes else {
    let listed = [f"{count}" for count in shapes].join(", ")
    fail f"package rows must be one of the frozen shapes: ({listed})"
  }
  fail f"[Errno 17] File exists: '{root}'" when entry_present(root)
  root.mkdir()
  let block = header_block()
  fp"{root}/capability.h".write(repeated(bytes.from_text(block), package_rows * 4))
  write_tree(fp"{root}/tree", package_rows)
  fp"{root}/index.json".write(rows_text(index_rows(package_rows)))
  fp"{root}/replacement.json".write(row_text(package_name(REPLACED_INDEX), 9000) + "\n")
  fp"{root}/addition.json".write(row_text("pkg-added", 1) + "\n")
  let expected = fp"{root}/expected"
  expected.mkdir()
  fp"{expected}/startup".write("ready\n")
  fp"{expected}/spawn".write([f"probe {index}\n" for index in range(128)].join(""))
  fp"{expected}/pipeline".write(repeated(bytes.from_text(pipeline_block(block)), package_rows * 4))
  let entries = snapshot(fp"{root}/tree")?
  var listing = ""
  for {key, value} in entries {
    listing += f"{key}\t{value[0].require(Str)?}\n"
  }

  fp"{expected}/directory".write(listing)
  fp"{expected}/json".write(rows_text(updated_rows(package_rows)))
  normalize_modes(root)
  fp"{root}/manifest.json".write(json.encode(snapshot(root)?, pretty: true)? + "\n")
}

## The SHA-256 of the manifest of the fixture tree `root`, after checking the
## manifest against the `fixtures_sha256` that the lock file `lock` pins and
## every entry of the tree against the manifest.
export proc validate_fixtures(root: Path, lock: Path) [fs, error] -> Result[Str, Error] {
  let pinned = (json.decode(lock.read_text()?)?.require(Map[Any])?.get("fixtures_sha256") ?? null).require(Str)?
  let manifest_file = fp"{root}/manifest.json"
  let digest = hash.sha256(manifest_file)?.hex()
  guard digest == pinned else { fail "fixture manifest differs from the pinned workload" }
  let manifest = json.decode(manifest_file.read_text()?)?
  var actual: Snapshot = {}
  for {key, value} in snapshot(root)? {
    actual[key] = value unless key == "manifest.json"
  }

  guard json.encode(actual)? == json.encode(manifest)? else {
    fail "fixture bytes, modes, entries, or symlink targets differ from manifest"
  }

  Ok(digest)
}
