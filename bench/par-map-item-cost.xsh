## Cost of one par-map item. `stage` runs a one-item stage per iteration, as a
## server does to isolate each request; `queue` feeds a queue-fed stage one item
## at a time. The cost of an item grows with the size of the environment, so run
## it under `env -i` and under the ordinary environment to compare.
## Usage: par-map-item-cost.xsh MODE COUNT

proc add_one(n: Int) -> Result[Int] {
  Ok(n + 1)
}

proc main(...argv: List[Str]) [io, error] {
  let mode = argv[0]
  let size = argv[1].parse_int()?
  var value = 0
  if mode == "stage" {
    for index in range(size) {
      let outcomes = [index] |> par-map(jobs: 1, settle: true) { |n| add_one(n)? }
      value += (outcomes[0] ?? 0) - index
    }
  } else if mode == "queue" {
    let first: List[Int] = [0]
    let queue = first.to_queue()
    for n in queue |> par-map(jobs: 2) { |n| add_one(n)? } {
      value += 1
      if n < size { queue.push(n) }
    }
  } else {
    exit 2
  }
  print f"value={value}"
}
