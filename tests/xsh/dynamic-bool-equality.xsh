test test_dynamic_map_values_compare_with_boolean_literals_without_truth_coercion { |ctx|
  test.expect(
    ctx,
    r"""let record: Map[Any] = {passed: false, ready: true, other: 1}
var failed: List[Str] = []
let verdict: Any = record.get("passed") ?? null
if verdict == false { failed += ["a"] } else if verdict == null { failed += ["b"] }
assert failed == ["a"]
assert false == verdict
assert verdict != true
let missing: Any = record.get("missing") ?? null
assert missing != false
assert false != missing
let other: Any = record.get("other") ?? null
assert other != true
assert false != other
let ready: Any = record.get("ready") ?? null
assert ready == true
assert true == ready
let typed: Bool = false
assert typed == false
print "checked equality"
""",
    status: 0,
    stdout: ["checked equality"],
  )?
}
