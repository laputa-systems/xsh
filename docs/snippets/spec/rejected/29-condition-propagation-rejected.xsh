pure known(name: Str) -> Result[Bool] {
  Ok(name != "")
}

pure exact(name: Str) -> Result[Str] {
  if known(name) == true { # error: check.type-mismatch
    return Ok(name)
  }

  Ok("anonymous")
}
