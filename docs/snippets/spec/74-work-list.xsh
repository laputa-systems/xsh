proc build(name: Str) [process, error] -> Result[Str] {
  run true
  Ok(name)
}

# begin example
let work = ["lib", "net"].to_queue()
var built: List[Str] = []
for result in work |> par-map(jobs: 2) { |name| build(name) } {
  let name = result?
  built += [name]
  # `app` needs both libraries, so it starts once the second one is built.
  if built.len() == 2 {
    work.push("app")
  }
}
assert built[2] == "app"
# end example
