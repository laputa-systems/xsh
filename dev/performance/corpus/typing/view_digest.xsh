##! Digests prepared source views. For each ROOT it prints the root's name,
##! the number of entries below it and a SHA-256 digest over every entry, tab
##! separated:
##!
##!     xsh dev/performance/corpus/typing/view_digest.xsh -- ROOT...
##!
##! The walk does not follow symbolic links and visits each directory's names
##! in sorted order before its subdirectories, as Python's `os.walk` with
##! sorted names did. Each entry adds its root-relative path, a NUL, its
##! permission bits in decimal, a NUL, and then the raw SHA-256 digest of a
##! file, the target of a symbolic link, or nothing for a directory. Any other
##! kind of entry fails the digest. A root that cannot be listed digests as
##! empty. Exits 1 when a root holds an unsupported entry.

## A root that holds an entry that is not a file, directory or symbolic link.
export error ViewDigestError = Unsupported

## The digest line of one source view: the root's name, its entry count and
## the hexadecimal SHA-256 digest.
export type ViewDigest = {name: Str, count: Int, digest: Str}

## The last component of `root` as Python's `PurePath.name` spells it: empty
## for `/` and `.`, and `..` for a path that ends in `..`.
export pure root_name(root: Path) -> Str {
  let name = root.name()
  return ".." when name == "" and root.basename() == ".."
  name
}

## Digests the view at `root`.
export proc view_digest(root: Path) [fs, error] -> Result[ViewDigest, Error] {
  var pieces = []
  var count = 0
  # Relative directory prefixes still to list, the next one last.
  var pending = [""]
  while ! pending.is_empty() {
    let prefix = pending[-1]
    pending = pending[..-1]
    let directory = if prefix == "" { root } else { fp"{root}/{prefix}" }
    # Python's walk skips a directory it cannot list.
    guard let listing = fs.children(directory, stat: false) else { continue }
    let children = [child.name for child in listing]
    var subdirectories = []
    for name in children |> sort() {
      let relative = if prefix == "" { name } else { f"{prefix}/{name}" }
      let entry = fp"{root}/{relative}"
      let info = fs.stat(entry, follow_symlinks: false)?
      if info.kind not in ["file", "symlink", "dir"] {
        return Err(ViewDigestError.Unsupported(f"unsupported source view entry: {entry}"))
      }
      let content = if info.kind == "file" {
        hash.sha256(entry)?.base64().base64_decode()?
      } else if info.kind == "symlink" {
        bytes.from_text(entry.readlink()?.display())
      } else {
        b""
      }
      subdirectories += [relative] when info.kind == "dir"
      pieces += [bytes.from_text(f"{relative}\0{info.mode.bit_and(4095)}\0"), content]
      count += 1
    }

    pending += subdirectories |> sort-by(desc: true) { . }
  }

  Ok(ViewDigest(name: root_name(root), count:, digest: bytes.concat(pieces).sha256().hex()))
}

proc main(...argv: List[Str]) [fs, error, io] {
  for argument in argv {
    match view_digest(fp"{argument}") {
      Ok(found) => print f"{found.name}\t{found.count}\t{found.digest}"
      Err(failure) => {
        eprint f"view_digest.xsh: {failure.message}"
        exit 1
      }
    }
  }
}
