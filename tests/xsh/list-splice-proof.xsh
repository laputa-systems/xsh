test test_mutable_list_splices_preserve_opaque_item_fields { |ctx|
  let source = p"tests/fixtures/runtime/list-splice-opaque-fields.xsh".read_text()?
  let output = test.expect(ctx, source, status: 0)?
  assert output.stdout == "2\n"
}

test test_a_collected_list_is_spliced_with_its_item_type { |ctx|
  let source = r"""
proc named(gid: Int) -> Result[Str, Error] {
  guard gid > 1 else { fail "no name" }
  Ok(f"g{gid}")
}

proc main() [error] {
  let ids = [1, 2, 3]
  let names = ["a", @collect { for gid in ids { if let Ok(name) = named(gid) { yield name } } }, "z"]
  print (names.join(" "))
  let none = [@collect { for gid in ids { if gid > 3 { yield gid } } }]
  print (none.len())
  let nested = [@collect { for gid in ids { yield {gid, more: [@collect { yield gid; yield gid + 1 }]} } }]
  print ([f"{item.more.len()}" for item in nested].join(" "))
}
"""
  let output = test.expect(ctx, source, status: 0)?
  assert output.stdout == "a g2 g3 z\n0\n2 2 2\n", output.stdout
}

test test_a_collected_list_of_another_type_is_not_spliced { |ctx|
  let source = "let names: List[Str] = [\"a\", @collect { for number in [1, 2] { yield number } }]\nprint (names.len())\n"
  test.expect(ctx, source, status: 2, stderr: ["err[check."])?
}
