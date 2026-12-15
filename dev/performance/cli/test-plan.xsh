##! Plan native tests and print one shard in xsht --exact-ids-file format.
##! Inventory is fresh xsht test --list-json; timings are a previous full
##! schema-1 event ledger and independently recorded process exit code.
##! Supply a target-eligible inventory for strict exact runs. Ineligible tests
##! are not automatically filtered; any exact-run skip remains incomplete.

use performance.results
use performance.test_plan

cli main(inventory: Path, events: Path, exit_code: Int, count: Int, index: Int) [fs, io, process, net, error] {
  let ids = results.ids_of(results.case_file(inventory)?)?
  let event_text = results.event_file(events)?
  let initial = results.records(event_text)?[0]
  let historical = results.ids_of(results.field(initial, "selected").require(List[Any])?)?
  let timings = results.xsht_timing_run(event_text, historical, exit_code)?
  let planned = test_plan.plan(test_plan.cases(ids, timings)?, count)?
  assert index >= 0 and index < count, "shard index is out of range"
  io.write_stdout(json.encode(test_plan.exact_ids(planned.shards[index]))? + "\n")
}
