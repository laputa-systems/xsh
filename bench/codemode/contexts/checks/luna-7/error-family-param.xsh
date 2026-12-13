error FetchError = Busy | Gone
pure kind(e: FetchError) -> Str { "x" }
proc f() -> Result[Int] { Err(FetchError.Busy("b")) }
match f() {
  Ok(v) => print (v)
  Err(e) => print (kind(e))
}
