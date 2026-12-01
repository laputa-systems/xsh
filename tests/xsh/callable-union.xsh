pure relative_entry() -> RelPath { p"entry" }

type RelativeRecord = {get: pure() -> RelPath}

test test_callable_union_accepts_scalar_producers {
  let record = RelativeRecord(relative_entry)
  let offset = 4
  let values: List[Union[RelativeRecord, Int, Str, Bool, Path]] = [record, 17, "text", true, p"entry", 19 + offset]
  assert values.len() == 6
}
