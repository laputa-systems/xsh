##! Select the immutable module inputs for one paired Code Mode guest.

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
