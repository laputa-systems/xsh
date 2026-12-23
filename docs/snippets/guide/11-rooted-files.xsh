# begin example
proc save(dir: Path, name: Str, text: Str) {
  let root = fs.open_root(dir)?
  let inside: RelPath = fp"{name}".require()?
  root.write(inside, text)
}
# end example

tempdir box {
  save(box, "notes.txt", "hi\n")
  assert fp"{box}/notes.txt".read_text()? == "hi\n"

  # A name that climbs out, an absolute one, and one through a link all fail.
  tempdir outside {
    fp"{box}/link".symlink(to: outside)
    for name in ["../up", "/etc/up", "link/up"] {
      assert save(box, name, "no") is Err(_)
    }
    assert ! fp"{outside}/up".exists()?
  }
}
