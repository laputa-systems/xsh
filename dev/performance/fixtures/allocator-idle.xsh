error StatusError = MissingVmRSS

proc rss() -> Result[Str] {
  for line in p"/proc/self/status".read_text()?.split("\n") {
    return Ok(line) when line.starts_with("VmRSS:")
  }
  Err(StatusError.MissingVmRSS())
}

proc main() [io, error, time] {
  var total = 0
  for _ in range(4) {
    let values = range(32000) |> par-map(jobs: 4) { |_| ["x" for _ in range(1024)].join("") } |> collect()
    total += values.len()
  }
  print rss()?
  time.sleep(2s)
  print rss()?
  print $total
}
