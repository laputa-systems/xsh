##! Laputa shape on the bounded interface: hash each file through `FsRoot.read_chunks` and `hash.digest_stream`.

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

proc visit(root: FsRoot, dir: RelPath) -> Result[Unit, Error] {
  for rel in root.children(dir)?.children {
    if let Ok(target) = root.readlink(rel) {
      let mode = octal(root.stat(rel, follow_symlinks: false)?.mode)
      print f"{rel}\tlink\t{mode}\t{target}\t"
      continue
    }
    let meta = root.metadata(rel)?
    if meta.kind == "dir" {
      print f"{rel}\tdir\t{octal(meta.mode)}\t\t"
      visit(root, rel)?
    } else {
      let digest = hash.digest_stream(root.read_chunks(rel)?, "sha256")?.hex()
      print f"{rel}\tfile\t{octal(meta.mode)}\t\t{digest}"
    }
  }
  Ok()
}

cli main(tree: Path) {
  visit(fs.open_root(tree)?, ".")?
}
