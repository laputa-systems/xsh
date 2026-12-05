##! Symbolic links for committed fixture trees. A checkout on a filesystem
##! without symbolic links (exFAT) cannot hold one, so a fixture tree `T` lists
##! its links in `T.links.tsv` beside it, outside the tree, and each user of
##! `T` creates them in its copy.

const TAB = 9
const SLASH = 47

pure fields(raw: Bytes, separator: Int) -> List[Bytes] {
  var start = 0
  let pieces = collect {
    for index in range(raw.len()) {
      continue unless raw.byte_at(index) == separator
      yield raw[start..index]
      start = index + 1
    }
  }
  [@pieces, raw.slice(start)]
}

## Creates under `dest`, a copy of the fixture tree `source`, the links that
## `source.links.tsv` lists. Each line holds a path relative to the tree, a
## tab and the link target, both as raw bytes. A tree without a list has no
## links.
export proc create_fixture_links(source: Path, dest: Path) [fs, error] -> Result[Unit, Error] {
  let list = bytes.concat([source.bytes(), b".links.tsv"]) as Path
  return unless list.exists()
  for line in list.read_bytes()?.lines() {
    let row = fields(line, TAB)
    assert row.len() == 2 and ! row[1].is_empty(), f"{list}: a line is not PATH<TAB>TARGET: {line.dump()}"
    let components = fields(row[0], SLASH)
    for component in components {
      assert ! component.is_empty() and component != b"." and component != b"..", f"{list}: link path leaves the tree: {line.dump()}"
    }
    let link = bytes.concat([dest.bytes(), b"/", row[0]]) as Path
    link.symlink(to: row[1] as Path)
  }
}
