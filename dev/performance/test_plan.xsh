##! Deterministic native test placement over the official exact-ID inventory.
##! The Rust executor still validates IDs and owns execution and cleanup.

use performance.results

## A discovered exact ID and its optional measured duration.
export type TestCase = {id: Str, estimate_ns: Int?}
## A bucket with work estimates and exact executable IDs.
export type TestShard = {index: Int, estimated_ns: Int, unknown: Int, cases: List[TestCase]}
## Ordered shards suitable for independently invoking the same runner.
export type TestPlan = {shards: List[TestShard]}

const MAX_INT = 9223372036854775807

## Turn a fresh xsht list-json snapshot and a scoped historical event stream
## into typed cases. Historical timings only estimate already-selected IDs.
## A removed or never-executed test does not become a zero-duration estimate.
export pure cases(inventory: List[Str], timings: results.Reconciled) -> Result[List[TestCase], Error] {
  let chosen = results.ids(inventory)?
  guard timings.runner == "xsht" and timings.coverage_complete else {
    return Err(results.ResultError.Invalid("needs reconciled XSHT timings"))
  }
  Ok(collect {
    for id in chosen {
      var estimate: Int? = null
      if let Ok(measured) = timings.cases.get(id) {
        estimate = measured.duration_ns when measured.outcome == "passed"
      }
      yield TestCase(id:, estimate_ns: estimate)
    }
  })
}

## Longest known jobs first; for equal loads, prefer fewer cases and then
## the lower shard index. Assign unknown cases after known cases and seed
## every shard before placing any additional IDs into an occupied shard.
## Supply only cases expected to run on the target host: this planning step
## does not determine runtime eligibility or waive the runner's exact gate.
export pure plan(eligible: List[TestCase], shard_count: Int) -> Result[TestPlan, Error] {
  let _ = results.ids([entry.id for entry in eligible])?
  guard shard_count >= 1 and shard_count <= eligible.len() else {
    return Err(results.ResultError.Invalid("shard count must be between 1 and inventory size"))
  }
  guard eligible |> all { |entry| (entry.estimate_ns ?? 0) >= 0 and ! ("\n" in entry.id) and ! ("\r" in entry.id) } else {
    return Err(results.ResultError.Invalid("invalid estimate or exact ID"))
  }

  let ordered = eligible |> sort-by { .id } |> collect
  let known = ordered |> where { .estimate_ns != null } |> sort-by { -(.estimate_ns ?? 0) } |> collect
  let unknown = ordered |> where { .estimate_ns == null } |> collect
  var shards = [TestShard(index: index, estimated_ns: 0, unknown: 0, cases: []) for index in range(shard_count)]
  for entry in [@known, @unknown] {
    var target = 0
    for index in range(shard_count) {
      let current = shards[index]
      let best = shards[target]
      let empty = current.cases.is_empty()
      let best_empty = best.cases.is_empty()
      let better = if empty != best_empty {
        empty
      } else if entry.estimate_ns == null {
        current.unknown < best.unknown or (current.unknown == best.unknown and current.estimated_ns < best.estimated_ns)
      } else {
        current.estimated_ns < best.estimated_ns or (current.estimated_ns == best.estimated_ns and current.cases.len() < best.cases.len())
      }
      target = index when better
    }
    let shard = shards[target]
    let cost = entry.estimate_ns ?? 0
    guard cost <= MAX_INT - shard.estimated_ns else {
      return Err(results.ResultError.Invalid("shard duration estimate overflow"))
    }
    shards[target] = TestShard(index: target, estimated_ns: shard.estimated_ns + cost,
      unknown: shard.unknown + (if entry.estimate_ns == null { 1 } else { 0 }), cases: [@shard.cases, entry])
  }
  Ok(TestPlan(shards:))
}

## The exact IDs the runner will admit for this shard.
export pure exact_ids(shard: TestShard) -> List[Str] {
  [entry.id for entry in shard.cases]
}
