##! Generate byte-stable inputs and independently computed observable outputs.
##!
##! The XSH port of `fixtures.py`: `generate` writes the same tree, byte for
##! byte, and `snapshot`, `digest` and `matches_expected` are the checks that
##! `run.xsh` and the performance lanes share. As a script it takes the
##! destination directory: `xsh fixtures.xsh -- DESTINATION`.

use arguments

## The frozen package-row shapes of the comparison; the first is the pinned one.
export const PACKAGE_ROW_SHAPES = [2048, 4096, 8192]

## The larger shapes of the XSH performance cohort.
export const DEMANDING_PACKAGE_ROW_SHAPES = [16384, 32768, 65536]

const DESCRIPTION = "Generate byte-stable inputs and independently computed observable outputs."
const PATTERN = "^#define[ \\t]+(CAP_[A-Z0-9_]+)[ \\t]+([0-9]+)[ \\t]*$"

## The SHA-256 of the file at `path`, as lowercase hex.
export proc digest(file: Path) [fs, error] -> Result[Str, Error] {
  Ok(hash.digest_file(file, "sha256")?.hex())
}

## Whether one observation is the expected one: status zero, no timeout,
## exactly `expected` on stdout, nothing on stderr and no filesystem effects.
export pure matches_expected(
  status: Int?,
  stdout: Bytes,
  stderr: Bytes,
  timed_out: Bool,
  effects: Bool,
  expected: Bytes,
) -> Bool {
  status == 0 and ! timed_out and stdout == expected and stderr.is_empty() and ! effects
}

## One snapshot entry: `["dir", MODE]`, `["file", MODE, SHA256]` or
## `["link", MODE, TARGET]`, as `fixtures.py` records it.
export type Entry = List[Any]

## Every entry below `root`, keyed by its relative path, without following
## links. Fails on anything that is not a file, directory or symbolic link.
export proc snapshot(root: Path) [fs, error] -> Result[Map[Entry], Error] {
  var result: Map[Entry] = {}
  # `fs.walk` yields absolute paths, so a relative root is made absolute first.
  let base = if root.starts_with(p"/") { root } else { fp"{fs.cwd()?}/{root}" }
  for entry in fs.walk(base, gitignore: false, stat: false, hidden: true)? {
    let relative = entry.path.relative_to(base).display()
    continue when relative == "." or relative == ""
    let info = fs.stat(entry.path, follow_symlinks: false)?
    let mode = info.mode % 4096
    let item: Entry = match info.kind {
      "symlink" => ["link", mode, entry.path.readlink()?.display()],
      "dir" => ["dir", mode],
      "file" => ["file", mode, digest(entry.path)?],
      else => { fail f"unsupported fixture kind: {entry.path}" },
    }
    result[relative] = item
  }

  Ok(result)
}

# The compact JSON text of `value` followed by a newline.
pure compact_line(value: Any) -> Result[Str] {
  Ok(json.encode(value)? + "\n")
}

type Row = {name: Str, version: Int}

## Write the fixture tree for `package_rows` rows into the new directory `root`.
export proc generate(root: Path, package_rows = 2048) [fs, error] -> Result[Unit, Error] {
  let shapes = PACKAGE_ROW_SHAPES + DEMANDING_PACKAGE_ROW_SHAPES
  guard package_rows in shapes else {
    fail f"package rows must be one of the frozen shapes: ({(shapes |> map f"{.}").join(", ")})"
  }
  guard fs.stat(root, follow_symlinks: false) is Err(_) else { fail f"[Errno 17] File exists: '{root}'" }
  root.mkdir()
  let comment = "/* " + ["x" for _ in range(120)].join("") + " */\n"
  let block = "#define CAP_CHOWN 0\n#define\tCAP_NET_ADMIN\t0007 \t\n"
    + "#define CAP_LAST_CAP (CAP_CHOWN)\n#define cap_bad 9\n"
    + " #define CAP_INDENTED 10\n#define CAP_TRAILING 11 // ignored\n"
    + [comment for _ in range(8)].join("")
  let repeats = package_rows * 4
  fp"{root}/capability.h".write([block for _ in range(repeats)].join(""))
  let tree = fp"{root}/tree"
  tree.mkdir()
  for directory in range(package_rows / 64) {
    let number = f"{directory:03}"
    let folder = if directory % 2 == 1 { fp"{tree}/.hidden-{number}" } else { fp"{tree}/group-{number}" }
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
  var rows = [Row(f"pkg-{index:05}", index) for index in range(package_rows)]
  rows = [rows[package_rows - 1 - index] for index in range(package_rows)]
  rows = rows[0..19] + [Row("pkg-00500", -1)] + rows[19..]
  let replacement = Row("pkg-00500", 9000)
  let addition = Row("pkg-added", 1)
  fp"{root}/index.json".write(compact_line(rows)?)
  fp"{root}/replacement.json".write(compact_line(replacement)?)
  fp"{root}/addition.json".write(compact_line(addition)?)
  let expected = fp"{root}/expected"
  expected.mkdir()
  fp"{expected}/startup".write("ready\n")
  fp"{expected}/spawn".write([f"probe {index}\n" for index in range(128)].join(""))
  # The header repeats one block, so the matches of the whole are the block's
  # matches repeated; the pattern still selects them from the block's lines.
  let define = regex.compile(PATTERN)?
  let rows_of_block = collect {
    for line in block.split("\n") {
      if let [_, name, value] = define.captures(line) {
        yield "{\"" + name.lower() + "\"," + value + "},\n"
      }
    }
  }
  let block_rows = rows_of_block.join("")
  fp"{expected}/pipeline".write([block_rows for _ in range(repeats)].join(""))
  let entries = snapshot(tree)?
  let listing = collect {
    for {key, value} in entries {
      yield f"{key}\t{value[0].require(Str)?}\n"
    }
  }
  fp"{expected}/directory".write(listing.join(""))
  let updated = [if row.name == replacement.name { replacement } else { row } for row in rows] + [addition]
  fp"{expected}/json".write(compact_line(updated |> sort-by .name)?)
  for entry in fs.walk(root, gitignore: false, stat: false, hidden: true)? {
    let info = fs.stat(entry.path, follow_symlinks: false)?
    if info.kind == "dir" {
      entry.path.chmod(0o755)
    } else if info.kind != "symlink" {
      entry.path.chmod(0o644)
    }
  }

  root.chmod(0o755)
  let manifest = snapshot(root)?
  fp"{root}/manifest.json".write(json.encode(manifest, pretty: true)? + "\n")
  Ok()
}

proc main(...argv: List[Str]) [fs, error, io] {
  let usage = "usage: fixtures.xsh [-h] destination\n"
  let help = usage + "\n" + DESCRIPTION + "\n\npositional arguments:\n  destination\n\noptions:\n  -h, --help   show this help message and exit\n"
  let parsed = arguments.parse(argv, [], ["destination"], "fixtures.xsh", usage, help)
  guard let options = parsed.options else { exit parsed.status }
  match generate(fp"{options.positional[0]}") {
    Ok(_) => exit 0
    Err(failure) => {
      eprint f"fixtures.xsh: error: {failure.message}"
      exit 1
    }
  }
}
