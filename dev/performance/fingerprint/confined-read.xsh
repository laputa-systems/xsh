##! Laputa `pm/local.xsh` and `pm/root.xsh` shape: read each file whole through `FsRoot`, then hash the bytes.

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
      print f"{rel}\tfile\t{octal(meta.mode)}\t\t{root.read_bytes(rel)?.sha256().hex()}"
    }
  }
  Ok()
}

cli main(tree: Path) {
  visit(fs.open_root(tree)?, ".")?
}
