##! Compares two directory trees entry by entry: kind, permission bits, file
##! size and content, and symbolic link targets. Links are not followed.
##!
##!     xsh dev/performance/corpus/compare_tree.xsh -- LEFT RIGHT
##!
##! Each difference is one line on standard error, in path order. Exits 0 when
##! the trees are equal, 1 when they differ or the command line is wrong.

## The metadata of one tree entry. `kind` is `file`, `directory`, `symlink`
## or `other`; `mode` holds the permission bits, `size` a file's size,
## `target` a link's target and `format` the file type bits of an `other`
## entry. Fields that do not apply to the kind are zero or empty, so two
## entries are equal when their metadata is.
export type TreeEntry = {kind: Str, mode: Int, size: Int, target: Str, format: Int}

## Every entry below `root` (after resolving `root` itself) by its
## slash-separated relative path. A tree that cannot be listed, or a
## directory in it, contributes nothing, as Python's `os.walk` did.
export proc entries(root: Path) [fs, error] -> Result[Map[Str, TreeEntry], Error] {
  let base = root.resolve() ?? root
  var found: Map[Str, TreeEntry] = {}
  var pending = [""]
  while ! pending.is_empty() {
    let prefix = pending[-1]
    pending = pending[..-1]
    let directory = if prefix == "" { base } else { fp"{base}/{prefix}" }
    guard let listing = fs.children(directory, stat: false) else { continue }
    for child in listing {
      let relative = if prefix == "" { child.name } else { f"{prefix}/{child.name}" }
      let entry = fp"{base}/{relative}"
      let info = fs.stat(entry, follow_symlinks: false)?
      let mode = info.mode.bit_and(4095)
      found[relative] = if info.kind == "symlink" {
        TreeEntry(kind: "symlink", mode: 0, size: 0, target: entry.readlink()?.display(), format: 0)
      } else if info.kind == "dir" {
        TreeEntry(kind: "directory", mode:, size: 0, target: "", format: 0)
      } else if info.kind == "file" {
        TreeEntry(kind: "file", mode:, size: info.size, target: "", format: 0)
      } else {
        TreeEntry(kind: "other", mode:, size: 0, target: "", format: info.mode.bit_and(61440))
      }
      pending += [relative] when info.kind == "dir"
    }
  }

  Ok(found)
}

## The order Python gives relative paths: component by component, so `a/b`
## sorts before `a-b`.
export pure path_order(relative: Str) -> Str {
  relative.replace("/", with: "\0")
}

## The differences between the trees at `left` and `right`, one message per
## differing path in path order.
export proc differences(left: Path, right: Path) [fs, error] -> Result[List[Str], Error] {
  let left_root = left.resolve() ?? left
  let right_root = right.resolve() ?? right
  let left_entries = entries(left_root)?
  let right_entries = entries(right_root)?
  let names = (left_entries.keys() + right_entries.keys()).to_set().to_list() |> sort-by path_order(.)
  let found: List[Str] = collect {
    for relative in names {
      if relative not in left_entries {
        yield f"extra path in right tree: {relative}"
      } else if relative not in right_entries {
        yield f"missing path in right tree: {relative}"
      } else if left_entries[relative] != right_entries[relative] {
        yield f"path metadata differs: {relative}"
      } else if left_entries[relative].kind == "file" {
        let left_bytes = fp"{left_root}/{relative}".read_bytes()?
        let right_bytes = fp"{right_root}/{relative}".read_bytes()?
        yield f"file contents differ: {relative}" when left_bytes != right_bytes
      }
    }
  }

  Ok(found)
}

proc main(...argv: List[Str]) [fs, error, io] {
  guard argv.len() == 2 else {
    eprint "usage: compare_tree.xsh LEFT RIGHT"
    exit 1
  }

  let found = differences(fp"{argv[0]}", fp"{argv[1]}")?
  for line in found {
    eprint $line
  }

  exit 1 when ! found.is_empty()
}
