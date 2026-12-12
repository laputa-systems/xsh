##! Independent oracle for the XSH-241 fingerprint rows, built from external tools.
##!
##! The measured programs in `dev/performance/fingerprint` walk with `fs.stat`,
##! `fs.children` and `FsRoot`, and hash with `hash.sha256`, `Bytes.sha256` and
##! `hash.digest_stream`. This oracle uses none of them: `find` lists the tree,
##! one `stat -c` reads every entry's permission bits, size and type without
##! following links, `readlink` reads link targets, and `sha256sum` hashes. A
##! fingerprint is one `sha256sum` over `cat` of the header pieces and file
##! bodies in stream order. XSH only parses, orders and formats.
##!
##! The encoding is the one `fingerprint_oracle.py` implements: pre-order,
##! children sorted by raw name bytes, `D <label> <mode>\n`,
##! `F <label> <mode> <size>\n<bytes>` and `L <label> <mode> <target>\n`, mode
##! `& 0o7777` in bare octal, and the header only for a sparse claim. Like the
##! Python oracle it takes ASCII names; a name may not contain a newline.

## A tree the oracle cannot encode, or tool output it cannot read.
export error OracleError = Unverifiable(path: Str) | Malformed(detail: Str)

## One walked entry: its label (`.` or `./a/b`), host path, kind (`dir`, `file` or `link`), octal mode, size and link target.
export type Entry = {label: Str, path: Path, kind: Str, mode: Str, size: Int, target: Str}

## A canonical fingerprint and the logical bytes it hashed.
export type TreeDigest = {digest: Str, logical: Int}

pure order_key(label: Str) -> Str {
  label.replace("/", with: "\u{1}")
}

pure entry_kind(text: Str) -> Str? {
  match text {
    "directory" => "dir"
    "regular file" | "regular empty file" => "file"
    "symbolic link" => "link"
    else => null
  }
}

pure chomp(text: Str) -> Str {
  if text.ends_with("\n") { text.byte_slice(0, length: text.byte_len() - 1) } else { text }
}

pure header(entry: Entry) -> Str {
  match entry.kind {
    "dir" => f"D {entry.label} {entry.mode}\n"
    "link" => f"L {entry.label} {entry.mode} {entry.target}\n"
    else => f"F {entry.label} {entry.mode} {entry.size}\n"
  }
}

## Every entry below `root`, `root` included, in canonical pre-order.
export proc walk(root: Path) -> Result[List[Entry], Error] {
  let base = f"{root}"
  let listing = run.text find $root
  let paths = [line as Path for line in listing.lines()]
  let described = run.text stat -c "%a %s %F" -- @paths
  let rows = described.lines()
  return Err(OracleError.Malformed(f"stat described {rows.len()} of {paths.len()} entries")) when rows.len() != paths.len()
  let entries: List[Entry] = collect {
    for index in range(paths.len()) {
      let item = paths[index]
      let text = f"{item}"
      let label = if text == base {
        "."
      } else if text.starts_with(base + "/") {
        "." + text.byte_slice(base.byte_len())
      } else {
        return Err(OracleError.Malformed(f"find listed {text} outside {base}"))
      }
      let fields = rows[index].split(" ", maxsplit: 2)
      return Err(OracleError.Malformed(f"unreadable stat line: {rows[index]}")) when fields.len() != 3
      guard let kind = entry_kind(fields[2]) else {
        return Err(OracleError.Unverifiable(text))
      }
      var target = ""
      if kind == "link" {
        let read = run.text readlink -- $item
        target = chomp(read)
      }

      yield Entry(label:, path: item, kind:, mode: fields[0], size: fields[1] as Int, target:)
    }
  }
  entries |> sort-by { order_key(.label) }
}

## The SHA-256 of each file, in order, by one `sha256sum` call.
export proc digests(paths: List[Path]) -> Result[List[Str], Error] {
  return [] when paths.is_empty()
  let listing = run.text sha256sum -- @paths
  let lines = listing.lines()
  return Err(OracleError.Malformed(f"sha256sum listed {lines.len()} of {paths.len()} files")) when lines.len() != paths.len()
  [line.byte_slice(if line.starts_with("\\") { 1 } else { 0 }, length: 64) for line in lines]
}

## The canonical ownership fingerprint of `root` and the logical bytes it covers.
export proc tree_fingerprint(root: Path, sparse = false) -> Result[TreeDigest, Error] {
  let entries = walk(root)?
  tempdir pieces {
    var logical = 0
    let parts: List[Path] = collect {
      for index in range(entries.len()) {
        let entry = entries[index]
        let line = header(entry)
        let piece = fp"{pieces}/{index}"
        piece.write(line)
        yield piece
        logical += line.byte_len()
        if entry.kind == "file" and !sparse {
          yield entry.path
          logical += entry.size
        }
      }
    }
    let summed = run.text cat -- @parts | run sha256sum
    TreeDigest(digest: summed.byte_slice(0, length: 64), logical:)
  }?
}

## The ordered per-entry manifest of `root`: `rel\tkind\tmode\ttarget\tdigest` lines.
export proc manifest(root: Path) -> Result[Str, Error] {
  let entries = walk(root)? |> where .label != "." |> collect
  let files = [entry.path for entry in entries if entry.kind == "file"]
  let sums = digests(files)?
  var next = 0
  var out = ""
  for entry in entries {
    let rel = entry.label.byte_slice(2)
    if entry.kind == "link" {
      out += f"{rel}\tlink\t{entry.mode}\t{entry.target}\t\n"
    } else if entry.kind == "dir" {
      out += f"{rel}\tdir\t{entry.mode}\t\t\n"
    } else {
      out += f"{rel}\tfile\t{entry.mode}\t\t{sums[next]}\n"
      next += 1
    }
  }
  out
}

## One digest line per path, in order.
export proc file_digests(paths: List[Path]) -> Result[Str, Error] {
  [f"{digest}\n" for digest in digests(paths)?].join("")
}
