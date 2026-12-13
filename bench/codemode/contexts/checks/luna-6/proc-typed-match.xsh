proc one(x: Int) -> Int {
  x + 1
}
match one(1) {
  Ok(v) => print f"{v}"
  Err(e) => print f"{e.message}"
}
