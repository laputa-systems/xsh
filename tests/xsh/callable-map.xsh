pure eleven() -> Int { 11 }

test test_empty_map_stores_typed_callable {
  let named = map.empty().set("run", eleven)
  let selected = named.get("run")?
  assert selected() == 11
}
