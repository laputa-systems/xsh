##! Stage two editable sources and select immutable imports for a Code Mode guest.

proc selected(text: Str) -> Result[List[Str], Error] {
  if rx"^[a-z][a-z0-9_]{0,63}$".matches(text) and text != "solution" {
    return Ok([f"{text}.xsh", f"{text}_test.xsh"])
  }
  let files = text.split("\n")
  guard files.len() == 2 and files[0] != files[1] else { fail "expected two distinct modules" }
  for file in files {
    guard rx"^[a-z][a-z0-9_]{0,63}/[a-z][a-z0-9_]{0,63}\.xsh$".matches(file) else {
      fail "expected package/module.xsh"
    }
  }
  Ok(files)
}

## Copy only the selected regular files into an empty private staging directory.
## The guest returns their contents in selector order, without any paths.
export proc stage_pair(payload: Path, staging: Path) -> Result[List[Str], Error] {
  return Ok([]) unless fp"{payload}/pair".exists()
  let root = fs.open_root(payload)?
  defer { root.close() }
  let selector = root.read_regular(p"pair", max_bytes: 267)?.data as Str
  let files = selected(selector)?
  for name in files {
    let relative = fp"work/{name}"
    let input = root.read_regular(relative.require()?, max_bytes: 32768)?
    guard input.size > 0 else { fail f"empty paired source at {relative}" }
    let file = staging / relative
    file.parent().mkdir()
    file.write(input.data)
  }
  fp"{staging}/pair".write(files.join(separator: "\n"))
  Ok([f"work/{name}" for name in files])
}

## Return shallow archive members relative to the private task payload.
export proc members(payload: Path, pair: List[Str]) -> Result[List[Str], Error] {
  let source = payload / "modules"
  return Ok([]) unless source.exists()
  guard !pair.is_empty() and fs.stat(source, follow_symlinks: false)?.kind == "dir" else {
    fail "expected a modules directory for a paired task"
  }
  var paths = []
  for entry in fs.children(source, stat: true)? {
    let name = entry.name
    guard paths.len() < 12 else { fail "expected at most twelve guest imports" }
    guard rx"^[a-z][a-z0-9_]{0,63}\.xsh$".matches(name) and name != "solution.xsh"
        and !name.ends_with("_test.xsh") and f"work/{name}" not in pair else {
      fail "expected a distinct XSH import basename"
    }
    guard entry.kind == "file" and entry.size > 0 and entry.size <= 32768 else {
      fail "expected a regular guest import of 1 to 32768 bytes"
    }
    paths += [f"modules/{name}"]
  }
  Ok(paths)
}
