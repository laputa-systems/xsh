##! usr fingerprint on the bounded interface: one `hash.digest_stream` over headers and confined body chunks.

error OwnershipError = Invalid

proc octal(mode: Int) -> Str {
  let digits = "01234567".split("")
  var n = mode.bit_and(4095)
  var text = digits[n % 8]
  while n >= 8 {
    n = n / 8
    text = digits[n % 8] + text
  }
  text
}

stream fingerprint_input(root: FsRoot, rel: RelPath, label: Str, sparse: Bool) [fs, error] -> Stream[Bytes] {
  let stat = root.stat(rel, follow_symlinks: false)?
  let mode = octal(stat.mode)
  if stat.kind == "symlink" {
    yield bytes.from_text(f"L {label} {mode} {root.readlink(rel)?}\n")
  } else if stat.kind == "dir" {
    yield bytes.from_text(f"D {label} {mode}\n")
    for child in root.children(rel)?.children {
      yield @fingerprint_input(root, child, f"{label}/{child.name()}", sparse)
    }
  } else if stat.kind == "file" {
    yield bytes.from_text(f"F {label} {mode} {stat.size}\n")
    if !sparse {
      yield @root.read_chunks(rel)?
    }
  } else {
    yield Err(OwnershipError.Invalid(f"unverifiable special file: {label}"))?
  }
}

cli main(item: Path, kind: Str) {
  let dir = fs.stat(item, follow_symlinks: false)?.kind == "dir"
  let root = fs.open_root(if dir { item } else { item.parent() })?
  let rel: RelPath = if dir { "." } else { Path(item.name()).require(RelPath)? }
  let digest = hash.digest_stream(fingerprint_input(root, rel, ".", kind == "S"), "sha256")?.hex()
  print $digest
}
