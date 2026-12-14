error FetchError = Busy | Gone
pure kind(e: Error) -> Str {
  match e {
    FetchError.Busy {..} => "busy"
    else => "other"
  }
}
proc f() -> Result[Int] { Err(FetchError.Busy("b")) }
match f() {
  Ok(v) => print (v)
  Err(e) => print (kind(e))
}
let v = retry [10ms] on (
  FetchError.Busy {..} |
  FetchError.Gone {..}
) { 5 }
print (v ?? 0)
