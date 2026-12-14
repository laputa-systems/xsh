##! Source trees as the frozen corpus tools compare and digest them.
##!
##! The port of `compare_tree.py` (`entries` and its comparison) and of
##! `typing/view_digest.py`. A tree is read without following symbolic links.
##! `entries` keys each path relative to the resolved root; `path_order` sorts
##! such paths as Python sorted `Path` objects, component by component, so a
##! `.` in a name sorts after the `/` that ends a shorter name. A root that is
##! missing or not a directory has no entries, as `os.walk` yields nothing for
##! it.

## What a tree entry is, from its `lstat` mode.
export enum TreeKind { File, Directory, Symlink, Other }

## One entry's metadata: the permission bits (`mode`), the size of a file, the
## target of a symlink and the file-type bits of an entry of another kind. A
## field that the kind does not use is 0 or empty. `identical` compares the
## fields that `compare_tree.py` compared for the kind: a symlink's permission
## bits are recorded for `view_digest` and are not compared.
export type TreeEntry = {kind: TreeKind, mode: Int, size: Int, target: Str, format: Int}

## How one path differs between a left tree and a right tree.
export enum DifferenceKind { Extra, Missing, Metadata, Contents }

## One difference, at the path relative to both roots.
export type Difference = {kind: DifferenceKind, path: Str}

## The digest of one source view, as `view_digest.py` printed it.
export type ViewDigest = {name: Str, count: Int, digest: Str}

# The permission bits of a mode, as `stat.S_IMODE`.
pure permission_bits(mode: Int) -> Int {
  mode % 4096
}

# The file-type bits of a mode, as `stat.S_IFMT`.
pure format_bits(mode: Int) -> Int {
  mode - mode % 4096
}

## Sorts relative paths by their components, as sorting `Path` objects does.
export pure path_order(names: List[Str]) -> List[Str] {
  let keys = [name.replace("/", with: "\0") for name in names] |> sort()
  [key.replace("\0", with: "/") for key in keys]
}

# Reads the root's directory, or nothing when it is not one.
proc resolved_directory(root: Path) [fs] -> Result[Path?, Error] {
  let resolved = root.resolve() ?? root
  if resolved.is_dir() ?? false { resolved } else { null }
}

## Lists every entry below `root` by its path relative to the resolved root.
## Symbolic links are entries and are not followed.
export proc entries(root: Path) [fs, error] -> Result[Map[TreeEntry], Error] {
  var found: Map[TreeEntry] = {}
  guard let base = resolved_directory(root)? else { return found }
  for item in fs.walk(base, gitignore: false, hidden: true)? {
    continue when item.path == base
    let relative = item.path.relative_to(base).display()
    let permissions = permission_bits(item.mode)
    if item.kind == "symlink" {
      found[relative] = TreeEntry(kind: .Symlink, mode: permissions, size: 0, target: item.path.readlink()?.display(), format: 0)
    } else if item.kind == "dir" {
      found[relative] = TreeEntry(kind: .Directory, mode: permissions, size: 0, target: "", format: 0)
    } else if item.kind == "file" {
      found[relative] = TreeEntry(kind: .File, mode: permissions, size: item.size, target: "", format: 0)
    } else {
      found[relative] = TreeEntry(kind: .Other, mode: permissions, size: 0, target: "", format: format_bits(item.mode))
    }
  }
  found
}

## Whether two entries are equal in every field that their kind compares.
export pure identical(left: TreeEntry, right: TreeEntry) -> Bool {
  if left.kind != right.kind {
    false
  } else if left.kind == .Symlink {
    left.target == right.target
  } else if left.kind == .File {
    left.mode == right.mode and left.size == right.size
  } else if left.kind == .Other {
    left.format == right.format and left.mode == right.mode
  } else {
    left.mode == right.mode
  }
}

## Whether two entries agree on their kind and on the field that identifies
## them: a symlink's target, a directory's or file's permissions, or the other
## kind's file-type bits. Sizes are compared separately.
export pure same_identity(left: TreeEntry, right: TreeEntry) -> Bool {
  if left.kind != right.kind {
    false
  } else if left.kind == .Symlink {
    left.target == right.target
  } else if left.kind == .Other {
    left.format == right.format
  } else {
    left.mode == right.mode
  }
}

## Compares two trees and lists their differences in path order: an extra
## path in the right tree, a path missing from it, differing metadata, and
## regular files with equal metadata whose contents differ.
export proc differences(left: Path, right: Path) [fs, error] -> Result[List[Difference], Error] {
  let left_root = left.resolve() ?? left
  let right_root = right.resolve() ?? right
  let left_entries = entries(left_root)?
  let right_entries = entries(right_root)?
  var names = [key for {key, value: _} in left_entries]
  for {key, value: _} in right_entries {
    names += [key] when key not in left_entries
  }
  let found: List[Difference] = collect {
    for relative in path_order(names) {
      if relative not in left_entries {
        yield Difference(.Extra, relative)
      } else if relative not in right_entries {
        yield Difference(.Missing, relative)
      } else if !identical(left_entries[relative], right_entries[relative]) {
        yield Difference(.Metadata, relative)
      } else if left_entries[relative].kind == .File
        and fp"{left_root}/{relative}".read_bytes()? != fp"{right_root}/{relative}".read_bytes()? {
        yield Difference(.Contents, relative)
      }
    }
  }
  found
}

## The line that `compare_tree.py` wrote to standard error for a difference.
export pure describe(difference: Difference) -> Str {
  match difference.kind {
    Extra => f"extra path in right tree: {difference.path}"
    Missing => f"missing path in right tree: {difference.path}"
    Metadata => f"path metadata differs: {difference.path}"
    Contents => f"file contents differ: {difference.path}"
  }
}

## Digests a source view: its entry count and the SHA-256 of every entry's
## path, permission bits (in decimal) and content, visiting each directory's
## children in name order before its subdirectories, which `os.walk` visited
## in name order. A special file is an error.
export proc view_digest(root: Path) [fs, error] -> Result[ViewDigest, Error] {
  let listed = entries(root)?
  let base = root.resolve() ?? root
  var children: Map[List[Str]] = {}
  for {key, value: _} in listed {
    let parent = parent_of(key)
    children[parent] = [@children.get(parent) ?? [], key]
  }
  var pieces = []
  var count = 0
  var pending = [""]
  while ! pending.is_empty() {
    let directory = pending[-1]
    pending = pending[..pending.len() - 1]
    let listed_names: List[Str] = children.get(directory) ?? []
    let names = listed_names |> sort-by(leaf_of)
    var subdirectories = []
    for relative in names {
      let entry = listed.get(relative)?
      var content = b""
      if entry.kind == .File {
        content = fp"{base}/{relative}".read_bytes()?.sha256().base64().base64_decode()?
      } else if entry.kind == .Symlink {
        content = bytes.from_text(entry.target)
      } else if entry.kind == .Directory {
        subdirectories += [relative]
      } else {
        fail f"{base}/{relative}"
      }
      pieces += [bytes.from_text(relative), b"\0", bytes.from_text(f"{entry.mode}"), b"\0", content]
      count += 1
    }
    pending += subdirectories |> sort-by(desc: true, block: leaf_of)
  }
  ViewDigest(name: root.name(), count:, digest: bytes.concat(pieces).sha256().hex())
}

# The directory part of a relative path, empty at the root.
pure parent_of(relative: Str) -> Str {
  let parts = relative.split("/")
  parts[..parts.len() - 1].join("/")
}

# The last component of a relative path.
pure leaf_of(relative: Str) -> Str {
  let parts = relative.split("/")
  parts[-1]
}
