test top_level_blocks_retain_annotated_local_types { |ctx|
  let output = test.expect(
    ctx,
    r"""pure identity(value) { value }
if true {
  let text: Str = "nested"
  let result: Result[Str] = Ok(identity(text))
  print ${result?}
}
for raw in ["first", "last"] {
  let selected: Str = raw
  print $selected
}
""",
    status: 0,
  )?
  assert output.stdout == """nested
first
last
"""
}

test nullable_local_has_one_fixed_optional_type { |ctx|
  let output = test.expect(
    ctx,
    """proc choose() -> Path? {
  var selected = null
  for destination in [p"first", p"second"] {
    selected = destination
  }
  selected
}
let chosen = choose()
print \${chosen?.display() ?? ""}
""",
    status: 0,
  )?
  assert output.stdout == """second
"""
}

test empty_list_collects_loop_contributions_before_earlier_reads { |ctx|
  let output = test.expect(
    ctx,
    r"""proc gather() -> List[Path] {
  var entries = []
  let before = entries
  for destination in [p"first", p"second"] {
    entries += [destination]
  }
  entries
}
print ${gather()[1].display()}
""",
    status: 0,
  )?
  assert output.stdout == """second
"""
}

test private_result_inference_consumes_solved_local_collection { |ctx|
  let output = test.expect(
    ctx,
    r"""pure gather() {
  var entries = []
  for destination in [p"first", p"second"] {
    entries += [destination]
  }
  entries
}
print ${gather()[0].display()}
""",
    status: 0,
  )?
  assert output.stdout == """first
"""
}

test nullable_local_rejects_incompatible_branch_contributions { |ctx|
  let output = test.run_script(
    ctx,
    r"""proc choose(flag: Bool) -> Path? {
  var selected = null
  if flag {
    selected = p"chosen"
  } else {
    selected = 12
  }
  selected
}
""",
  )?
  assert ! output.success
  assert "check.type-mismatch" in output.stderr, output.stderr
  assert "type inference started here" in output.stderr, output.stderr
  assert "type established here" in output.stderr, output.stderr
}

test nullable_local_uses_existing_path_base_for_relpath_contributions { |ctx|
  let output = test.expect(
    ctx,
    r"""pure path_first(flag: Bool, plain: Path, relative: RelPath) {
  var selected = null
  if flag {
    selected = plain
  } else {
    selected = relative
  }
  selected
}
pure relpath_first(flag: Bool, plain: Path, relative: RelPath) {
  var selected = null
  if flag {
    selected = relative
  } else {
    selected = plain
  }
  selected
}
pure only_relative(relative: RelPath) {
  var selected = null
  selected = relative
  selected
}
print ${path_first(true, p"plain", "relative")?.display() ?? ""}
print ${path_first(false, p"plain", "relative")?.display() ?? ""}
print ${relpath_first(true, p"plain", "relative")?.display() ?? ""}
print ${relpath_first(false, p"plain", "relative")?.display() ?? ""}
print ${only_relative("relative")?.display() ?? ""}
""",
    status: 0,
  )?
  assert output.stdout == """plain
relative
relative
plain
relative
"""

  for body in [
    "selected = plain\n  selected = text",
    "selected = text\n  selected = plain",
  ] {
    let rejected = test.run_script(
      ctx,
      """pure incompatible(plain: Path, text: Str) {
  var selected = null
  """ + body + """
  selected
}
""",
    )?
    assert ! rejected.success
    assert "check.type-mismatch" in rejected.stderr, rejected.stderr
  }

  for source in [
    r"""pure incompatible(first: List[Str], second: List[Path]) {
  var selected = null
  selected = first
  selected = second
  selected
}
""",
    r"""pure incompatible(first: Map[Str, Str], second: Map[Str, Path]) {
  var selected = null
  selected = first
  selected = second
  selected
}
""",
  ] {
    let rejected = test.run_script(ctx, source)?
    assert ! rejected.success
    assert "check.type-mismatch" in rejected.stderr, rejected.stderr
  }
}

test if_expression_uses_existing_optional_branch_in_either_order { |ctx|
  let output = test.expect(
    ctx,
    r"""pure narrowed_first(value: Str?, fallback: Str?) -> Str? {
  let selected = if value != null { value } else { fallback }
  selected
}
pure optional_first(value: Str?, fallback: Str?) -> Str? {
  let selected = if value == null { fallback } else { value }
  selected
}
pure narrowed_first_else_if(flag: Bool, value: Str?, fallback: Str?) -> Str? {
  let selected = if value != null { value } else if flag { fallback } else { fallback }
  selected
}
print ${narrowed_first("present", "fallback") ?? ""}
print ${narrowed_first(null, "fallback") ?? ""}
print ${optional_first(null, "fallback") ?? ""}
print ${optional_first("present", "fallback") ?? ""}
print ${narrowed_first_else_if(true, "present", "fallback") ?? ""}
print ${narrowed_first_else_if(true, null, "fallback") ?? ""}
print ${narrowed_first_else_if(false, null, "fallback") ?? ""}
""",
    status: 0,
  )?
  assert output.stdout == """present
fallback
fallback
present
present
fallback
fallback
"""

  for case in [
    {body: "if flag { null } else { 1 }", stdout: "0 1\n"},
    {body: "if flag { 1 } else { null }", stdout: "1 0\n"},
  ] {
    let joined = test.expect(
      ctx,
      r"""pure joined(flag: Bool) -> Int? {
  let selected = """ + case.body + r"""
  selected
}
print ${joined(true) ?? 0} ${joined(false) ?? 0}
""",
      status: 0,
    )?
    assert joined.stdout == case.stdout, joined.stdout
  }

  let strict = test.run_script(
    ctx,
    r"""pure strict(value: Str?, fallback: Str?) -> Str {
  let selected: Str = if value != null { value } else { fallback }
  selected
}
""",
  )?
  assert ! strict.success
  assert "check.type-mismatch" in strict.stderr, strict.stderr
}

test if_expression_forwards_optional_candidates_through_value_tails { |ctx|
  let root = test.temp_dir(ctx, name: "optional-branch-context")?
  fp"{root}/choices.xsh".write_atomic("##! Choices.\n## Enum of choices.\nexport enum Choice { Ready, Stopped }\n")
  let output = test.expect(
    ctx,
    r"""use choices as c

pure value_block(outer: Bool, fallback: Str?, inner: Bool) -> Str? {
  let selected = if outer { fallback } else {
    { if inner { null } else { fallback } }
  }
  selected
}
pure nested_if(value: Str?, fallback: Str?, inner: Bool) -> Str? {
  let selected = if value != null { value } else {
    if inner { fallback } else { fallback }
  }
  selected
}
pure nested_statement_if(outer: Bool, fallback: Str?, inner: Bool) -> Str? {
  let selected = if outer { fallback } else {
    { if inner { null } else { "fallback" } }
  }
  selected
}
pure enum_candidate(flag: Bool) -> c.Choice {
  let selected = if flag { c.Ready } else { .Stopped }
  selected
}
pure nested_enum_candidate(outer: Bool, inner: Bool, fallback: c.Choice?) -> c.Choice? {
  let selected = if outer { fallback } else {
    if inner { null } else { .Stopped }
  }
  selected
}
pure empty_list_context(outer: Bool, inner: Bool, fallback: List[Int]?) -> List[Int]? {
  let selected = if outer { fallback } else {
    if inner { [] } else { fallback }
  }
  selected
}
print ${value_block(true, "present", false) ?? ""}
print (value_block(false, null, true) == null)
print (value_block(false, "fallback", false) == "fallback")
print ${nested_if("present", "fallback", true) ?? ""}
print ${nested_if(null, "fallback", false) ?? ""}
print ${nested_statement_if(true, "present", false) ?? ""}
print (nested_statement_if(false, null, true) == null)
print (nested_statement_if(false, null, false) == "fallback")
print (enum_candidate(true) == c.Ready)
print (enum_candidate(false) == c.Stopped)
print (nested_enum_candidate(true, false, c.Ready) == c.Ready)
print (nested_enum_candidate(false, true, null) == null)
print (nested_enum_candidate(false, false, null) == c.Stopped)
print ${empty_list_context(false, true, null)?.len() ?? -1}
print ${empty_list_context(true, false, null)?.len() ?? -1}
""",
    status: 0,
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == """present
true
true
present
fallback
present
true
true
true
true
true
true
true
0
-1
"""

  for body in [
    "if flag { \"text\" } else { 1 }",
    "if flag { 1 } else { \"text\" }",
  ] {
    let rejected = test.run_script(
      ctx,
      """pure incompatible(flag: Bool) {
  let selected = """ + body + """
  selected
}
""",
    )?
    assert ! rejected.success
    assert "check.infer-return" in rejected.stderr, rejected.stderr
  }

  for source in [
    r"""use choices as c
enum LocalChoice { Ready, Stopped }
pure malformed_variant(flag: Bool) -> LocalChoice {
  let selected = if flag { LocalChoice.Ready } else { .Missing }
  selected
}
""",
    r"""use choices as c
pure strict_return(value: Str?, fallback: Str?) -> Str {
  if value != null { value } else { fallback }
}
""",
    r"""pure strict_non_tail(value: Str?, fallback: Str?) -> Str? {
  let selected = if value != null {
    let required: Str = fallback
    value
  } else {
    fallback
  }
  selected
}
""",
  ] {
    let rejected = test.run_script(ctx, source, [], {XSH_MODULE_PATH: root})?
    assert ! rejected.success
    let expected_code = if "malformed_variant" in source {
      "check.inferred-variant"
    } else {
      "check.type-mismatch"
    }
    assert expected_code in rejected.stderr, rejected.stderr
  }
}

test unconstrained_material_local_requires_annotation { |ctx|
  let output = test.run_script(
    ctx,
    r"""proc inspect() {
  var entries = []
  let copy = entries
}
""",
  )?
  assert ! output.success
  assert "check.local-inference" in output.stderr, output.stderr
}

test immutable_null_and_discarded_inert_literals_keep_their_types { |ctx|
  let output = test.expect(
    ctx,
    r"""proc unchanged() -> Unit {
  let _ = []
  let _ = null
  let value = null
  let checked: Null = value
  print "done"
}
unchanged()
""",
    status: 0,
  )?
  assert output.stdout == """done
"""
}

test explicit_empty_map_infers_key_and_value_from_indexed_writes { |ctx|
  let output = test.expect(
    ctx,
    r"""proc gather() -> Map[Path, Int] {
  var entries = map.empty()
  entries[p"first"] = 12
  entries
}
let entries = gather()
print ${entries.get(p"first")?}
""",
    status: 0,
  )?
  assert output.stdout == """12
"""
}

test mutable_empty_set_infers_one_element_type_from_branches_and_loops { |ctx|
  let output = test.expect(
    ctx,
    r"""pure gather(words: List[Str], include_branch: Bool) -> Set[Str] {
  var seen = set.empty()
  let alias = seen
  if include_branch and alias.is_empty() { seen = seen.add("branch") }
  for word in words { seen = seen.add(word) }
  seen
}
let empty = gather([], false)
let populated = gather(["one", "two", "one"], true)
assert empty.is_empty()
print ${empty.len()} ${populated.to_list().join(",")}

pure gather_count(words: List[Str], include_branch: Bool) -> Int {
  var seen = set.empty()
  let alias = seen
  let before = alias.len()
  if include_branch and alias.is_empty() { seen = seen.add("branch") }
  for word in words { seen = seen.add(word) }
  before + seen.len()
}
let empty_count = gather_count([], false)
let populated_count = gather_count(["one", "two", "one"], true)
print ${empty_count} ${populated_count}
""",
    status: 0,
  )?
  assert output.stdout == """0 branch,one,two
0 3
"""
}

test mutable_empty_set_rejects_incompatible_and_unsupported_elements { |ctx|
  let incompatible = test.run_script(
    ctx,
    r"""proc inspect(flag: Bool) -> Unit {
  var seen = set.empty()
  if flag { seen = seen.add("text") } else { seen = seen.add(1) }
}
""",
  )?
  assert ! incompatible.success
  assert "check.type-mismatch" in incompatible.stderr, incompatible.stderr

  let incompatible_alias = test.run_script(
    ctx,
    r"""proc inspect() -> Unit {
  var seen = set.empty()
  let alias = seen
  seen = seen.add("text")
  let integers: Set[Int] = alias
}
""",
  )?
  assert ! incompatible_alias.success
  assert "check.type-mismatch" in incompatible_alias.stderr, incompatible_alias.stderr

  let unsupported = test.run_script(
    ctx,
    r"""proc inspect() -> Unit {
  var seen = set.empty()
  seen = seen.add(1.5)
}
""",
  )?
  assert ! unsupported.success
  assert "check.set-element-type" in unsupported.stderr, unsupported.stderr
}

test empty_set_without_mutable_local_seed_still_needs_context { |ctx|
  for source in [
    "proc immutable() -> Unit { let seen = set.empty() }\n",
    "var seen = set.empty()\n",
    "proc unresolved() -> Unit { var seen = set.empty(); let copy = seen }\n",
  ] {
    let output = test.run_script(ctx, source)?
    assert ! output.success
    assert "check.local-inference" in output.stderr, output.stderr
  }

  let shadowed = test.run_script(
    ctx,
    "proc shadowed() -> Unit { let set = 1; var seen = set.empty() }\n",
  )?
  assert ! shadowed.success
  assert "check.standard-module-shadow" in shadowed.stderr, shadowed.stderr
}

test authored_immutable_collection_contract_is_shared_by_aliases { |ctx|
  let output = test.run_script(
    ctx,
    r"""proc paths(values: List[Path]) -> Unit {}
proc integers(values: List[Int]) -> Unit {}
proc inspect() -> Unit {
  let entries: List[Path] = []
  let alias = entries
  paths(entries)
  integers(alias)
}
""",
  )?
  assert ! output.success
  assert "check.type-mismatch" in output.stderr, output.stderr
}

test zero_iteration_loop_still_contributes_static_element_type { |ctx|
  let output = test.expect(
    ctx,
    r"""proc gather() -> List[Path] {
  var entries = []
  for unused in [] {
    entries += [p"never"]
  }
  entries
}
print ${gather().len()}
""",
    status: 0,
  )?
  assert output.stdout == """0
"""
}

test unannotated_empty_record_does_not_become_map_from_later_use { |ctx|
  let output = test.run_script(
    ctx,
    r"""proc inspect() -> Unit {
  var entries = {}
  entries["key"] = 12
}
""",
  )?
  assert ! output.success
  assert "check.assign-target" in output.stderr, output.stderr
}

test independent_parameter_contract_can_solve_an_empty_local { |ctx|
  let output = test.expect(
    ctx,
    r"""proc count(values: List[Path]) -> Int { values.len() }
proc inspect() -> Int {
  let entries = []
  count(entries)
}
print ${inspect()}
""",
    status: 0,
  )?
  assert output.stdout == """0
"""
}

test stream_local_constraints_are_solved_before_yield_preparation { |ctx|
  let output = test.expect(
    ctx,
    r"""stream destinations() [] -> Stream[Path] {
  var entries = []
  for destination in [p"one", p"two"] { entries += [destination] }
  for destination in entries { yield destination }
}
for destination in destinations() { print ${destination} }
""",
    status: 0,
  )?
  assert output.stdout == """one
two
"""
}

test earlier_nullable_operations_use_the_fixed_solved_type { |ctx|
  let output = test.expect(
    ctx,
    r"""proc choose() -> Path? {
  var selected = null
  let before = selected?.display() ?? "empty"
  selected = p"chosen"
  selected
}
print ${choose()?.display() ?? ""}
""",
    status: 0,
  )?
  assert output.stdout == """chosen
"""
}

test discarded_empty_map_needs_no_artificial_key_or_value_contract { |ctx|
  let output = test.expect(
    ctx,
    r"""pure discard() -> Unit {
  let _ = map.empty()
  map.empty()
}
discard()
print done
""",
    status: 0,
  )?
  assert output.stdout == """done
"""
}

test material_empty_map_requires_a_concrete_contract { |ctx|
  let output = test.run_script(
    ctx,
    r"""proc inspect() -> Unit {
  let entries = map.empty()
  print entries.len()
}
""",
  )?
  assert ! output.success
  assert "check.local-inference" in output.stderr, output.stderr
}

test imported_callable_keeps_its_concrete_local_contract { |ctx|
  let root = test.temp_dir(ctx, name: "local-inference-module")?
  fp"{root}/collect.xsh".write_atomic(r"""##! Concrete local collection contracts.
## Collect two destinations with a fixed element type.
export pure destinations() -> List[Path] {
  var entries = []
  for destination in [p"one", p"two"] { entries += [destination] }
  entries
}
""")
  let output = test.expect(
    ctx,
    r"""use collect as c
print ${c.destinations()[1].display()}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert output.stdout == """two
"""
}

test empty_list_method_assignments_preserve_the_same_monomorphic_identity { |ctx|
  let output = test.expect(
    ctx,
    r"""proc gather() -> List[Path] {
  var entries = []
  let initial = entries.len()
  for destination in [p"one", p"two"] { entries = entries.push(destination) }
  entries
}
print ${gather()[1].display()}
""",
    status: 0,
  )?
  assert output.stdout == """two
"""
}

test empty_list_result_tails_match_explicit_returns { |ctx|
  let output = test.expect(
    ctx,
    r"""proc explicit(words: List[Str]) [error] -> Result[List[Str]] {
  var values = []
  for word in words {
    if word not in values { values = values.push(word) }
  }
  return values
}
proc implicit(words: List[Str]) [error] -> Result[List[Str]] {
  var values = []
  for word in words {
    if word not in values { values = values.push(word) }
  }
  values
}
for words in [[], ["one", "two", "one"]] {
  let expected = explicit(words)?
  let actual = implicit(words)?
  assert actual == expected
  print ${actual.len()}
}
""",
    status: 0,
  )?
  assert output.stdout == """0
2
"""
}

test declared_return_context_solves_empty_local_identifier_tails { |ctx|
  let output = test.expect(
    ctx,
    r"""proc list_tail() -> List[Str] {
  let values = []
  values
}
proc result_tail() [error] -> Result[List[Str]] {
  let values = []
  values
}
proc explicit_result_tail() [error] -> Result[List[Str]] {
  let values = []
  return values
}
proc grouped_result_tail() [error] -> Result[List[Str]] {
  let values = []
  (values)
}
proc wrapped_result_tail() [error] -> Result[List[Str]] {
  let values = []
  let wrapped = Ok(values)
  wrapped
}
proc nested_result_tail() [error] -> Result[Result[List[Str]]] {
  let values = []
  let wrapped = Ok(Ok(values))
  wrapped
}
proc map_tail() [error] -> Result[Map[Int]] {
  let values = map.empty()
  values
}
let nested = nested_result_tail()?
let unwrapped = nested?
print ${list_tail().len()} ${result_tail()?.len()} ${explicit_result_tail()?.len()} ${grouped_result_tail()?.len()} ${wrapped_result_tail()?.len()} ${unwrapped.len()} ${map_tail()?.len()}
""",
    status: 0,
  )?
  assert output.stdout == """0 0 0 0 0 0 0
"""
}

test local_identifier_tails_reject_incompatible_return_shapes { |ctx|
  for tail in ["values", "(values)", "return values"] {
    let output = test.run_script(
      ctx,
      r"""proc incompatible() [error] -> Result[List[Str]] {
  var values = []
  values = values.push(1)
""" + tail + """\n}
""",
    )?
    assert ! output.success
    assert "check.type-mismatch" in output.stderr, output.stderr
  }

  let nested = test.run_script(
    ctx,
    r"""proc incompatible() [error] -> Result[Result[List[Str]]] {
  var values = []
  values = values.push("one")
  let wrapped = Ok(values)
  wrapped
}
""",
  )?
  assert ! nested.success
  assert "check.type-mismatch" in nested.stderr, nested.stderr
}

test explicit_empty_map_fold_constraints_publish_concrete_earlier_gets { |ctx|
  let output = test.expect(
    ctx,
    r"""let counts = ["one", "two", "one"] |> fold(map.empty()) { |acc, item|
  acc.set(item, (acc.get(item) ?? 0) + 1)
}
print ${counts.get("one") ?? 0}
""",
    status: 0,
  )?
  assert output.stdout == """2
"""
}

test independently_declared_dynamic_map_domain_solves_nested_local_holes { |ctx|
  let output = test.expect(
    ctx,
    r"""type Stats = {blobs: Map[Any]}
pure empty_stats() -> Stats {
  let stats = {blobs: map.empty()}
  return stats
}
print ${empty_stats().blobs.len()}
""",
    status: 0,
  )?
  assert output.stdout == """0
"""
}

test unannotated_empty_local_is_one_monomorphic_hole_across_aliases { |ctx|
  let accepted = test.expect(
    ctx,
    r"""proc gather() -> List[Path] {
  var entries = []
  let alias = entries
  for destination in [p"one"] { entries += [destination] }
  let paths: List[Path] = alias
  entries
}
print ${gather()[0].display()}
""",
    status: 0,
  )?
  assert accepted.stdout == """one
"""
  let rejected = test.run_script(
    ctx,
    r"""proc paths(values: List[Path]) -> Unit {}
proc integers(values: List[Int]) -> Unit {}
proc inspect() -> Unit {
  let entries = []
  let alias = entries
  paths(entries)
  integers(alias)
}
""",
  )?
  assert ! rejected.success
  assert "check.type-mismatch" in rejected.stderr, rejected.stderr
}

test solved_locals_keep_exact_types_without_widening_or_dropping_null { |ctx|
  for body in [
    """var values = []
  values += [1]
  values += [1.5]
""",
    """var entries = []
  entries += [p"one"]
  let wrong: List[Str] = entries
""",
    """var selected = null
  selected = p"chosen"
  let wrong: Path = selected
""",
  ] {
    let output = test.run_script(
      ctx,
      """proc inspect() -> Unit {
  """ + body + """}
""",
    )?
    assert ! output.success
    assert "check.type-mismatch" in output.stderr, output.stderr
  }
}

test nullable_local_fallback_after_non_null_proof_keeps_the_proven_value { |ctx|
  let output = test.expect(
    ctx,
    r"""pure ascending(samples: List[Int]) -> Bool {
  var previous = null
  for sample in samples {
    if previous != null and sample <= (previous ?? sample) {
      return false
    }
    previous = sample
  }
  true
}
pure last_before_gap(samples: List[Int]) -> Int {
  var previous = null
  for sample in samples {
    if previous != null {
      return previous ?? -1
    }
    previous = sample
  }
  -1
}
print ${ascending([1, 2, 3])}
print ${ascending([1, 3, 3])}
print ${last_before_gap([7, 8])}
print ${last_before_gap([7])}
""",
    status: 0,
  )?
  assert output.stdout == """true
false
7
-1
"""
}

test recursive_statement_call_propagates_the_inferred_unit_result { |ctx|
  let output = test.expect(
    ctx,
    r"""proc descend(depth: Int) [error] {
  return when depth == 0
  descend(depth - 1)
  return Err(error.failure("stopped")) when depth == 2
  print "unwound $depth"
}
for depth in [1, 3] {
  if let Err(failure) = descend(depth) { print "failed $depth" } else { print "completed $depth" }
}
""",
    status: 0,
  )?
  assert output.stdout == """unwound 1
completed 1
unwound 1
failed 3
"""

  let rejected = test.run_script(
    ctx,
    r"""proc descend(depth: Int) {
  return when depth == 0
  descend(depth - 1)
  return Ok(depth) when depth == 3
}
""",
  )?
  assert ! rejected.success
  assert "check.type-mismatch" in rejected.stderr, rejected.stderr
}

test compound_assignment_resolves_deferred_operand_to_the_target_numeric_type { |ctx|
  let output = test.expect(
    ctx,
    r"""pure radix_digits(rounds: List[Int]) -> List[Int] {
  var digits = []
  var carry = 0
  for round in rounds {
    carry = round
    for i in range(digits.len()) {
      carry += digits[i] * 256
      digits[i] = carry % 58
      carry /= 58
    }
    while carry > 0 { digits += [carry % 58]; carry /= 58 }
  }
  digits
}
let digits = radix_digits([1, 2, 3])
print ${digits[0]} ${digits[1]} ${digits[2]}
""",
    status: 0,
  )?
  assert output.stdout == """47 36 19
"""
}

test nested_script_empty_list_len_needs_an_initializer_annotation { |ctx|
  for source in [
    r"""if true { var levels = []; print f"{levels.len()}" }
""",
    r"""for item in [1, 2] { var levels = []; print f"{levels.len()}" }
""",
    r"""let n = if true { let levels = []; levels.len() } else { 1 }
print $n
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "local type needs an annotation" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert !("compact.indexed-build" in output.stderr), output.stderr
  }
}

test nested_script_empty_lists_keep_inert_typed_and_shadowed_uses { |ctx|
  let output = test.expect(
    ctx,
    r"""if true {
  let _ = []
  let levels = []
  let inert = levels
  if true {
    let levels = [1]
    print f"{levels.len()}"
  }
  let typed: List[Int] = []
  let dynamic: List[Any] = []
  print f"{typed.len()}"
  print f"{dynamic.len()}"
}
pure gather() -> Int {
  var levels = []
  levels += [42]
  levels.len()
}
var levels = []
print f"{levels.len()}"
levels += [1]
print f"{levels.len()}"
print ${gather()}
""",
    status: 0,
  )?
  assert output.stdout == """1
0
0
0
1
1
"""
}

test nested_script_empty_list_preserves_other_method_diagnostics { |ctx|
  for item in [
    {source: r"""if true { var levels = []; print f"{levels.len(1)}" }
""", code: "check.arity"},
    {source: r"""if true { var levels = []; levels.len(); print "unused" }
""", code: "check.ignored-result"},
  ] {
    let output = test.expect(ctx, item.source, status: 2)?
    assert item.code in output.stderr, output.stderr
    assert !("check.local-inference" in output.stderr), output.stderr
  }
}

test nested_script_empty_list_queries_need_an_initializer_annotation { |ctx|
  for source in [
    r"""if true { var values = []; if values.is_empty() { print yes } }
""",
    r"""for i in [1] { let values = []; print f"{values.is_empty()}" }
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "local type needs an annotation" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert !("compact.indexed-build" in output.stderr), output.stderr
  }
}

test nested_script_empty_list_queries_preserve_typed_and_shadowed_uses { |ctx|
  let output = test.expect(
    ctx,
    r"""if true {
  let unused = []
  let inert = unused
  let values = []
  if true {
    let values = ["a", "b"]
    print f"shadow:{values.is_empty()}:{values.join(",")}"
  }
  let typed: List[Str] = []
  let dynamic: List[Any] = []
  print f"typed:{typed.is_empty()}:{typed.join(separator: ",")}"
  print f"dynamic:{dynamic.is_empty()}"
}
pure collect_text() -> Str {
  var values = []
  values += ["a", "b"]
  f"{values.is_empty()}:{values.join(",")}"
}
var root = []
print f"root:{root.is_empty()}"
root += ["a"]
print f"root:{root.is_empty()}"
print (collect_text())
""",
    status: 0,
  )?
  assert output.stdout == """shadow:false:a,b
typed:true:
dynamic:true
root:true
root:false
false:a,b
"""
}

test nested_script_empty_list_queries_preserve_other_diagnostics { |ctx|
  for item in [
    {source: r"""if true { var values = []; print f"{values.is_empty(1)}" }
""", code: "check.arity"},
    {source: r"""if true { var values = []; values.is_empty(); print unused }
""", code: "check.bool-statement"},
    {source: r"""if true { var values = []; print f"{values.join(",", ":")}" }
""", code: "check.arity"},
    {source: r"""if true { var values = []; print f"{values.join(13)}" }
""", code: "check.type-mismatch"},
    {source: r"""if true { var values = []; print f"{values.join(delimiter: ",")}" }
""", code: "check.named-arg"},
    {source: r"""if true { var values = []; values.join(","); print unused }
""", code: "check.ignored-result"},
  ] {
    let output = test.expect(ctx, item.source, status: 2)?
    assert item.code in output.stderr, output.stderr
    assert !("check.local-inference" in output.stderr), output.stderr
  }
}

test nested_script_empty_list_alias_queries_preserve_initializer_origin { |ctx|
  for source in [
    r"""if true { let values = []; let alias = values; print f"{alias.len()}" }
""",
    r"""if true { var values = []; let first = values; var second = first; print f"{second.is_empty()}" }
""",
    r"""let n = if true { let values = []; let alias = values; alias.len() } else { 1 }
print $n
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "local type needs an annotation" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert !("compact.indexed-build" in output.stderr), output.stderr
  }
}

test nested_script_empty_list_aliases_preserve_typed_inert_and_shadowed_uses { |ctx|
  let output = test.expect(ctx, r"""if true {
  let values = []
  let inert = values
  let typed: List[Int] = []
  let typed_alias = typed
  print f"typed:{typed_alias.len()}"
  if true {
    let values = ["one", "two"]
    let alias = values
    print f"shadow:{alias.join(",")}"
  }
}
var global = []
global += [7]
if true {
  let alias = global
  print f"global:{alias.len()}"
}
""", status: 0)?
  assert output.stdout == """typed:0
shadow:one,two
global:1
"""
}

test nested_script_empty_list_updates_need_a_receiver_annotation { |ctx|
  for source in [
    r"""if true { let values = if true { [] } else { [] }; let out = values.push(7); print ${out.len()} }
""",
    r"""for row in [[]] { let out = row.push(7); print ${out.len()} }
""",
    r"""for row in [[], []] { let alias = row; let out = alias.extend([7]); print ${out.len()} }
""",
    r"""if true { let out = (if true { [] } else { [] }).push(7); print ${out.len()} }
""",
    r"""if true { let out = { [] }.push(7); print ${out.len()} }
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "no unique concrete type is established for this initializer" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert !("compact.indexed-build" in output.stderr), output.stderr
  }
}

test nested_script_empty_list_update_preserves_typed_and_literal_uses { |ctx|
  let output = test.expect(ctx, r"""if true {
  let unused = []
  let _ = unused
  let values: List[Int] = []
  print ${values.push(7).len()}
  print ${values.extend([7]).len()}
  print ${[].push(7).len()}
  let literal: List[Int] = [].push(7)
  print ${literal.len()}
  if true {
    let values = [1]
    print ${values.push(7).len()}
  }
  let row = {inert: [], typed: [1]}
  print ${row.typed.extend([7]).len()}
  let mixed = if true { [] } else { [1] }
  print ${mixed.push(7).len()}
  if true {
    var values: List[Int] = []
    values += [1]
    print ${values.push(7).len()}
  }
  print ${{inert: [], typed: [1]}.typed.push(7).len()}
}
let root: List[Int] = []
if true { let alias = root; print ${alias.push(7).len()} }
proc local() {
  let values = []
  print ${values.push(7).len()}
  print ${values.extend([7]).len()}
}
local()
""", status: 0)?
  assert output.stdout == """1
1
1
1
2
2
1
2
2
1
1
1
""", output.stdout
  assert output.stderr == ""
  let malformed = [
    {
      source: r"""if true { let values = []; let out = values.push(); print ${out.len()} }
""",
      codes: ["check.arity"],
    },
    {
      source: r"""if true { let values = []; let out = values.extend(7); print ${out.len()} }
""",
      codes: ["check.type-mismatch", "check.local-inference"],
    },
    {
      source: r"""if true { let values = []; let out = values.push(value: 7); print ${out.len()} }
""",
      codes: ["check.named-arg"],
    },
    {
      source: r"""if true { let values = []; let out = values.extend(value: [7]); print ${out.len()} }
""",
      codes: ["check.named-arg"],
    },
  ]
  for index in range(malformed.len()) {
    let item = malformed[index]
    let file = test.temp_file(ctx, name: f"invalid-{index}.xsh", contents: bytes.from_text(item.source))?
    let bad = run.capture --text "xsht" check --format json $file
    assert bad.status.exited_with(2), bad.stderr
    let found: List[EmptyListUpdateDiagnostic] = [json.decode(line)?.require(EmptyListUpdateDiagnostic)? for line in bad.stdout.lines()]
    assert [diagnostic.code for diagnostic in found] == item.codes, bad.stdout
    # The malformed extend call already reports an unresolved result type.
    # Preserve its exact pre-existing codes, never add the receiver-origin one.
    assert !("this list method requires a concrete receiver type" in bad.stdout), bad.stdout
  }
}

type EmptyListUpdateLabel = {
  style: Str,
  text: Str,
  start_line: Int,
  start_column: Int,
  end_line: Int,
  end_column: Int,
}
type EmptyListUpdateDiagnostic = {code: Str, severity: Str, labels: List[EmptyListUpdateLabel]}

test nested_script_empty_list_queries_keep_the_original_span { |ctx|
  let file = test.temp_file(ctx, name: "reassigned.xsh", contents: bytes.from_text(r"""if true {
  var values = []
  let alias = values
  let _ = alias.len()
  let _ = alias.is_empty()
}
"""))?
  let checked = run.capture --text "xsht" check --format json $file
  assert checked.status.exited_with(2), checked.stderr
  let lines = checked.stdout.lines()
  # Two queries through the same alias name one material origin.
  assert lines.len() == 1, checked.stdout
  let found = json.decode(lines[0])?.require(EmptyListUpdateDiagnostic)?
  assert found.code == "check.local-inference" and found.severity == "error", lines[0]
  assert found.labels.len() == 2, lines[0]
  let primary = found.labels[0]
  assert primary.style == "primary" and primary.text == "no unique concrete type is established for this initializer", lines[0]
  assert [primary.start_line, primary.start_column, primary.end_line, primary.end_column] == [2, 16, 2, 18], lines[0]
  let secondary = found.labels[1]
  assert secondary.style == "secondary" and secondary.text == "this list method requires a concrete receiver type", lines[0]
  assert [secondary.start_line, secondary.start_column, secondary.end_line, secondary.end_column] == [4, 11, 4, 22], lines[0]
}

test nested_script_other_material_list_methods_keep_existing_errors { |ctx|
  for source in [
    r"""if true { let values = []; let _ = values.get(0) }
""",
    r"""if true { let values = []; let out = values.collect(); print ${out.len()} }
""",
    r"""if true { let values = []; let queue = values.to_queue(); for item in queue { print "unreachable" } }
""",
    r"""if true { let values = []; let set = values.to_set(); print ${set.len()} }
""",
  ] {
    let bad = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in bad.stderr, bad.stderr
    assert !("compact.indexed-build" in bad.stderr), bad.stderr
  }
}

test script_list_methods_that_fix_the_element_type_are_accepted { |ctx|
  for forced in [false, true] {
    for case in [
      {source: r"""if true { const i = 1; let row = [[], []]; print f"{row[i].join(",")}" }
""", stdout: "\n"},
      {source: r"""for item in [1] { let i = 1; let rows = [[], []]; print f"{rows[i].join(",")}" }
""", stdout: "\n"},
      {source: r"""if true { let rows = [[]]; let i = 0; let _ = rows[i].push(7) }
""", stdout: ""},
      {source: r"""if true { let rows = [[], []]; print f"{rows[-1].join(",")}" }
""", stdout: "\n"},
      {source: r"""if true { let rows = [[]]; let _ = rows[-1].push(7) }
""", stdout: ""},
      {source: r"""if true { let r = {v: []}; print f"{r.v.join(",")}" }
""", stdout: "\n"},
      {source: r"""if true { let values = []; if true { let alias = values; print f"{alias.join(",")}" } }
""", stdout: "\n"},
      {source: r"""let text = if true { let values = []; values.join() } else { "else" }
print $text
""", stdout: "\n"},
      {source: r"""if true { let values = []; print f"joined:{values.join(",")}" }
""", stdout: "joined:\n"},
      {source: r"""if true { let values = []; print f"joined:{values.join(separator: ",")}" }
""", stdout: "joined:\n"},
      {source: r"""if true { let values = []; let out = values.push(7); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { let values = []; let out = values.extend([7]); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { let values = []; let out: List[Int] = values.push(item: 7); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { let values = []; let out: List[Int] = values.extend(other: [7]); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { let values = []; let _ = values.push(7) }
""", stdout: ""},
      {source: r"""let row = {values: []}
print ${row.values.join(",")}
""", stdout: "\n"},
      {source: r"""if true { let out = [].extend([7]); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { let values = []; let alias = values; let out = alias.extend([7]); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { let row = {values: []}; let out = row.values.push(7); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { let row = [[]]; let out = row[0].extend([7]); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""if true { const i = 0; let rows = [[]]; let out = rows[i].extend([7]); print ${out.len()} }
""", stdout: "1\n"},
      {source: r"""var seen = []
seen += ["a"]
print ${seen.join(",")}
""", stdout: "a\n"},
      {source: r"""var seen = []
seen = ["a"]
print ${seen.join()}
""", stdout: "a\n"},
      {source: r"""let seen = []
print ${seen.join(separator: ",")}
""", stdout: "\n"},
      {source: r"""var seen = []
seen += ["a"]
let alias = seen
print ${alias.join(",")}
""", stdout: "a\n"},
      {source: r"""var seen = []
seen += ["a"]
if true { print ${seen.join(",")} }
""", stdout: "a\n"},
      {source: r"""var seen = []
seen += ["a"]
if true { let alias = seen; print ${alias.join(",")} }
""", stdout: "a\n"},
    ] {
      let output = local_inference_run_route(ctx, case.source, 0, forced)?
      assert output.stdout == case.stdout and output.stderr == "", case.source
    }
  }
}

test root_script_empty_list_join_preserves_other_uses { |ctx|
  let output = test.expect(ctx, r"""var seen = []
let _ = seen
print f"{seen.len()} {seen.is_empty()}"
seen += ["a"]
let alias = seen
if true {
  let nested = alias
  print f"{nested.len()} {nested.is_empty()}"
  let seen = ["shadow"]
  print ${seen.join(",")}
}
var typed: List[Str] = []
typed += ["a"]
print ${typed.join(",")}
var initialized = ["x"]
initialized += ["a"]
print ${initialized.join(",")}
proc local() {
  var seen = []
  seen += ["a"]
  print ${seen.join(",")}
}
local()
""", status: 0)?
  assert output.stdout == """0 true
1 false
shadow
a
x,a
a
"""
  let bad = test.expect(ctx, r"""var seen = []
seen += ["a"]
print ${seen.join(13)}
""", status: 2)?
  assert "check.type-mismatch" in bad.stderr, bad.stderr
  assert !("check.local-inference" in bad.stderr), bad.stderr
}

test empty_list_literal_queries_name_the_missing_type { |ctx|
  for source in [
    r"""if true { print f"{[].len()}" }
""",
    r"""print f"{[].is_empty()}"
""",
    r"""pure render() -> Str { [].join(",") }
print (render())
""",
    r"""if true { let _ = [].len(); print "unreachable" }
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert "give the empty list the intended element type" in output.stderr, output.stderr
    assert !("compact.indexed-build" in output.stderr), output.stderr
  }
}

test nested_empty_list_queries_follow_exact_branches_and_projections { |ctx|
  for source in [
    r"""if true { let v = if true { [] } else { [] }; print f"{v.len()}" }
""",
    r"""if true { let v = []; let r = {v: v}; print f"{r.v.is_empty()}" }
""",
    r"""if true { let v = []; let r = [v]; print f"{r[0].len()}" }
""",
    r"""if true { let r = [[]]; print f"{r[0].len()}" }
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert !("compact.indexed-build" in output.stderr), output.stderr
  }
}

test empty_list_queries_follow_literal_constant_indexes { |ctx|
  for source in [
    r"""if true { let row = [[]]; const i = 0; print f"{row[i].len()}" }
""",
    r"""const i = 8
if true { const i = 0; let row = [[], []]; print f"{row[i].is_empty()}" }
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert ! ("compact.indexed-build" in output.stderr), output.stderr
  }

  let good = test.expect(ctx, r"""if true {
  const i = 0
  let typed: List[List[Int]] = [[]]
  let inferred = [[], [1]]
  print f"{typed[i].len()}:{inferred[i].len()}"
}
""", status: 0)?
  assert good.stdout == "0:0\n", good.stdout

  let arg = test.expect(ctx, r"""if true { const i = 0; let row = [[]]; print f"{row[i].join(13)}" }
""", status: 2)?
  assert "check.type-mismatch" in arg.stderr and ! ("check.local-inference" in arg.stderr), arg.stderr

  let bounds = test.expect(ctx, r"""if true { const i = 1; let row: List[List[Int]] = [[]]; print f"{row[i].len()}" }
""", status: 3)?
  assert "list index" in bounds.stderr and ! ("check.local-inference" in bounds.stderr), bounds.stderr
}

proc local_inference_run_route(ctx: TestContext, source: Str, status: Int, forced: Bool) {
  let script = test.temp_file(ctx, name: "local-inference-route.xsh", contents: bytes.from_text(source))?
  let xsh = ctx.xsh_bin
  let output = if forced {
    run.capture --text XSH_PREPARED_CACHE=off XSH_INTERNAL_TEST_FORCE_FRAMES=1 $xsh $script
  } else {
    run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  }
  assert output.status.exited_with(status), output.stderr
  output
}

proc check_immutable_literal_index_route(ctx: TestContext, forced: Bool) [fs, process, error] {
  for source in [
    r"""if true { let rows = [[], []]; let i = 0; print f"{rows[i].len()}" }
""",
    r"""let i = 8
if true { let i = 0; let rows = [[], []]; print f"{rows[i].is_empty()}" }
""",
    r"""let n = if true { let i = 0; let rows = [[]]; rows[i].len() } else { 1 }
print $n
""",
  ] {
    let output = local_inference_run_route(ctx, source, 2, forced)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert !("compact.indexed-build" in output.stderr), output.stderr
  }

  let good = local_inference_run_route(ctx, r"""if true {
  let i = 0
  let typed: List[List[Int]] = [[]]
  let inferred = [[], [1]]
  let inert = [[], []]
  let _ = inert
  print f"{typed[i].len()}:{inferred[i].len()}"
  var changing = 0
  changing = 1
  print f"{inferred[changing].len()}"
}
""", 0, forced)?
  assert good.stdout == "0:0\n1\n", good.stdout
  assert good.stderr == "", good.stderr

  let arg = local_inference_run_route(ctx, r"""if true { let i = 0; let rows = [[]]; print f"{rows[i].join(13)}" }
""", 2, forced)?
  assert "check.type-mismatch" in arg.stderr and ! ("check.local-inference" in arg.stderr), arg.stderr

  let bounds = local_inference_run_route(ctx, r"""if true { let i = 1; let rows: List[List[Int]] = [[]]; print f"{rows[i].len()}" }
""", 3, forced)?
  assert "list index" in bounds.stderr and ! ("check.local-inference" in bounds.stderr), bounds.stderr
}
test empty_list_queries_follow_immutable_literal_indexes { |ctx|
  for forced in [false, true] {
    check_immutable_literal_index_route(ctx, forced)
  }
}



test empty_list_queries_follow_direct_negative_indexes { |ctx|
  for forced in [false, true] {
    for source in [
      r"""if true { let rows = [[]]; print f"{rows[-1].len()}" }
""",
      r"""if true { let rows = [[], []]; print f"{rows[-2].is_empty()}" }
""",
          r"""print f"{[[]][-1].len()}"
""",
    ] {
      let output = local_inference_run_route(ctx, source, 2, forced)?
      assert "check.local-inference" in output.stderr, output.stderr
      assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
      assert ! ("compact.indexed-build" in output.stderr), output.stderr
    }

    let good = local_inference_run_route(ctx, r"""if true {
  let typed: List[List[Int]] = [[]]
  let inferred = [[], [1]]
  let inert = [[]]
  let _ = inert[-1]
  print f"{typed[-1].len()}:{inferred[-1].len()}:{inferred[0].len()}"
}
""", 0, forced)?
    assert good.stdout == "0:1:0\n" and good.stderr == "", good.stdout

    for source in [
      r"""if true { let rows: List[List[Int]] = [[]]; print f"{rows[-2].len()}" }
""",
      r"""if true { const i = -1; let rows: List[List[Int]] = [[]]; print f"{rows[i].len()}" }
""",
      r"""if true { let i = -1; let rows: List[List[Int]] = [[]]; print f"{rows[i].len()}" }
""",
    ] {
      let bounds = local_inference_run_route(ctx, source, 3, forced)?
      assert "list index" in bounds.stderr and ! ("check.local-inference" in bounds.stderr), bounds.stderr
    }

    let literal_bounds = local_inference_run_route(ctx, r"""print f"{[[]][-2].len()}"
""", 2, forced)?
    assert "check.index-out-of-range" in literal_bounds.stderr and ! ("check.local-inference" in literal_bounds.stderr), literal_bounds.stderr

    let arg = local_inference_run_route(ctx, r"""if true { let rows = [[]]; print f"{rows[-1].join(13)}" }
""", 2, forced)?
    assert "check.type-mismatch" in arg.stderr and ! ("check.local-inference" in arg.stderr), arg.stderr

    let splice = local_inference_run_route(ctx, r"""if true { let other = [[]]; let rows = [[], @other]; print f"{rows[-1].len()}" }
""", 2, forced)?
    assert "check.local-inference" in splice.stderr and ! ("compact.indexed-build" in splice.stderr), splice.stderr
  }
}

test empty_list_queries_follow_all_empty_match_arms { |ctx|
  for forced in [false, true] {
    for source in [
      r"""if true { let row = match true { true => [], false => [] }; print f"{row.len()}" }
""",
      r"""if true { let row = match true { true => [], false => [] }; print f"{row.is_empty()}" }
""",
      r"""if true { let row = match true { true => [], false => [] }; let _ = row.push(7) }
""",
    ] {
      let output = local_inference_run_route(ctx, source, 2, forced)?
      assert "check.local-inference" in output.stderr, output.stderr
      assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
      assert ! ("compact.indexed-build" in output.stderr), output.stderr
    }

    let good = local_inference_run_route(ctx, r"""if true {
  let typed: List[Int] = match true { true => [], false => [] }
  let inferred = match true { true => [], false => [1] }
  let sibling: List[Int] = []
  let mixed = match true { true => [], false => sibling }
  let inert = match true { true => [], false => [] }
  let _ = inert
  print f"{typed.len()}:{inferred.len()}:{mixed.len()}"
}
""", 0, forced)?
    assert good.stdout == "0:0:0\n" and good.stderr == "", good.stdout

    for source in [
      r"""if true { let row = match true { true => [], false => [] }; print f"{row.join(13)}" }
""",
      r"""if true { let row = match true { true => [], 4 => [] }; print f"{row.len()}" }
""",
    ] {
      let bad = local_inference_run_route(ctx, source, 2, forced)?
      assert "check.type-mismatch" in bad.stderr and ! ("check.local-inference" in bad.stderr), bad.stderr
    }
  }
}

test nested_empty_list_provenance_preserves_inferred_and_inert_shapes { |ctx|
  let output = test.expect(ctx, r"""if true {
  let mixed = if true { [] } else { [1] }
  let typed: List[Int] = if true { [] } else { [] }
  let dynam: List[Any] = []
  let row = {v: typed, scalar: 5}
  let inferred = [[], [1]]
  let unqueried = {v: [], scalar: 7}
  let unused = [[]]
  let _ = []
  print f"{mixed.len()}:{row.v.len()}:{inferred[0].len()}:{inferred[1].len()}:{unqueried.scalar}:{dynam.is_empty()}"
  if true {
    let row = {v: ["one"]}
    print f"{row.v.join(",")}"
  }
}
""", status: 0)?
  assert output.stdout == "0:0:0:1:7:true\none\n", output.stdout
}

test nested_empty_list_preserves_the_proven_typed_sibling { |ctx|
  let output = test.expect(
    ctx,
    r"""if true {
  let row = {inert: [], typed: [1]}
  print f"{row.typed.len()}"
  print f"{({inert: [], typed: [1, 2]}).typed.len()}"
  if true {
    let row = {inert: [], typed: [1, 2, 3]}
    print f"{row.typed.len()}"
  }
  print f"{row.typed.len()}"
  let first = {...{typed: ["shadowed"]}, inert: [], typed: [1, 2]}
  let last = {typed: ["shadowed"], ...{typed: [1, 2, 3]}, inert: []}
  print f"{first.typed.len()}:{last.typed.len()}"
  let empty: List[Str] = []
  let typed = {inert: empty, typed: [1]}
  let inert = {unqueried: [], scalar: 7}
  print f"{typed.inert.is_empty()}:{typed.typed.len()}:{inert.scalar}"
}
""",
    status: 0,
  )?
  assert output.stdout == "1\n2\n3\n1\n2:3\ntrue:1:7\n", output.stdout
  assert output.stderr == "", output.stderr
}

test nested_empty_list_does_not_supply_a_contract_for_an_unproved_field { |ctx|
  for item in [
    {
      source: r"""if true { let row = {inert: [], typed: [1]}; print f"{row.inert.len()}" }
""",
      code: "check.local-inference",
    },
    {
      source: r"""if true { let row = {inert: [], typed: [1]}; let _: List[Str] = row.typed; print "unreachable" }
""",
      code: "check.type-mismatch",
    },
    {
      source: r"""if true { let row = {typed: [1], ...{typed: ["new"]}, inert: []}; let _: List[Int] = row.typed; print "unreachable" }
""",
      code: "check.type-mismatch",
    },
    {
      source: r"""if true { let row = {typed: [1], ...{other: 2}, inert: []}; print f"{row.typed.len()}" }
""",
      code: "check.spread-hides-field",
    },
  ] {
    let output = test.expect(ctx, item.source, status: 2)?
    assert item.code in output.stderr, output.stderr
    assert ! ("compact.indexed-build" in output.stderr), output.stderr
  }
}

test top_level_empty_list_sibling_preserves_the_typed_list { |ctx|
  let output = test.expect(
    ctx,
    r"""let row = {inert: [[]], typed: [1]}
print f"{row.typed.len()}"
if true {
  let row = {inert: [], typed: ["inner", "second"]}
  print f"{row.typed.join(",")}"
}
if true { print f"{row.typed.len()}" }
let last = {typed: ["shadowed"], ...{typed: [1, 2, 3]}, inert: []}
print f"{last.typed.len()}"
var changed = {inert: [], typed: [1]}
changed = {inert: [], typed: [1, 2]}
print f"{changed.typed.len()}"
""",
    status: 0,
  )?
  assert output.stdout == "1\ninner,second\n1\n3\n2\n", output.stdout
  assert output.stderr == "", output.stderr
}

test top_level_empty_list_sibling_preserves_diagnostics { |ctx|
  for item in [
    {
      source: r"""let row = {inert: [], typed: [1]}
print f"{row.inert.len()}"
""",
      code: "check.local-inference",
    },
    {
      source: r"""let row = {typed: [1], ...{typed: ["new"]}, inert: []}
let _: List[Int] = row.typed
""",
      code: "check.type-mismatch",
    },
    {
      source: r"""let row = {inert: [], typed: [1]}
row = {inert: [], typed: [1, 2]}
""",
      code: "check.assign-let",
    },
  ] {
    let output = test.expect(ctx, item.source, status: 2)?
    assert item.code in output.stderr, output.stderr
    assert ! ("compact.indexed-build" in output.stderr), output.stderr
  }
}

test literal_empty_list_queries_keep_specific_errors { |ctx|
  for item in [
    {source: r"""if true { [].len(); print "unused" }
""", code: "check.ignored-result"},
    {source: r"""if true { [].is_empty(); print "unused" }
""", code: "check.bool-statement"},
    {source: r"""if true { print f"{[].len(1)}" }
""", code: "check.arity"},
  ] {
    let output = test.expect(ctx, item.source, status: 2)?
    assert item.code in output.stderr, output.stderr
    assert !("check.local-inference" in output.stderr), output.stderr
  }
}


test script_loop_items_name_the_missing_empty_list_type { |ctx|
  for source in [
    r"""for row in [[]] { print f"{row.len()}" }
""",
    r"""for row in [[], []] { let alias = row; print f"{alias.is_empty()}" }
""",
    r"""if true { for row in [[]] { print f"{row.join(",")}" } }
""",
  ] {
    let output = test.expect(ctx, source, status: 2)?
    assert "check.local-inference" in output.stderr, output.stderr
    assert "no unique concrete type is established for this initializer" in output.stderr, output.stderr
    assert "this list method requires a concrete receiver type" in output.stderr, output.stderr
    assert ! ("compact.indexed-build" in output.stderr), output.stderr
  }
}

test script_loop_items_preserve_typed_shadowed_and_inert_values { |ctx|
  let output = test.expect(ctx, r"""let typed: List[List[Int]] = [[], [1]]
for row in typed { print f"{row.len()}" }
for row in [[]] { let _ = row; print "inert" }
for row in [[]] { let row = [1, 2, 3]; print f"{row.len()}" }
for row in [] { print "unreachable" }
if true {
  let inferred = [[], [1]]
  print f"{inferred[0].len()}:{inferred[1].len()}"
}
""", status: 0)?
  assert output.stdout == "0\n1\ninert\n3\n0:1\n", output.stdout
  assert output.stderr == ""

  let invalid = test.expect(ctx, r"""for row in [[]] { print f"{row.join(13)}" }
""", status: 2)?
  assert "check.type-mismatch" in invalid.stderr, invalid.stderr
  assert ! ("check.local-inference" in invalid.stderr), invalid.stderr
}

test direct_nested_list_for_uses_independently_typed_siblings { |ctx|
  let accepted = test.expect(
    ctx,
    r"""for row in [[], [1]] {
  let typed: List[Int] = row
  print f"{typed.len()}"
}
proc reverse() [io] {
  for row in [[1], []] { print f"{row.len()}" }
}
reverse()
proc splice_source() [io] -> List[List[Int]] {
  print "one splice"
  [[1, 2]]
}
for row in [[], @splice_source()] { print f"{row.len()}" }
for row in [[], [true]] {
  let typed: List[Bool] = row
  print f"{typed.len()}"
}
for row in [[], ["apple", "pear"]] {
  let typed: List[Str] = row
  print f"fruits: {typed.join(",")}"
}
""",
    status: 0,
  )?
  assert accepted.stdout == "0\n1\n1\n0\none splice\n0\n2\n0\n1\nfruits: \nfruits: apple,pear\n", accepted.stdout
  assert accepted.stderr == "", accepted.stderr
}

test direct_nested_list_for_preserves_type_controls { |ctx|
  let accepted = test.expect(
    ctx,
    r"""let typed: List[List[Int]] = [[], [1]]
for row in typed { print f"{row.len()}" }
let empty: List[Int] = []
for row in [empty, @typed] { print f"{row.len()}" }
for row in [@[], [1]] { print f"{row.len()}" }
for row in [[], []] { let _ = row; print "inert" }
for row in [[], @[], []] { let _ = row; print "inert splice" }
for row in [] { print "unreachable" }
""",
    status: 0,
  )?
  assert accepted.stdout == "0\n1\n0\n0\n1\n1\ninert\ninert\ninert splice\ninert splice\n", accepted.stdout
  assert accepted.stderr == "", accepted.stderr

  for source in [
    r"""for row in [[], [1], ["text"]] { print f"{row.len()}" }
""",
    r"""let values: List[List[Int]] = [[1]]
for row in [[], @values] { let _: List[Str] = row }
""",
  ] {
    let refused = test.expect(ctx, source, status: 2, stderr: ["check.type-mismatch"])?
    assert "compact.indexed-build" not in refused.stderr, refused.stderr
  }
}

test direct_nested_list_for_does_not_establish_an_unproved_item_contract { |ctx|
  let unknown = test.expect(
    ctx,
    r"""for row in [[], []] { print f"{row.len()}" }
""",
    status: 2,
    stderr: ["check.local-inference", "no unique concrete type is established"],
  )?
  assert "compact.indexed-build" not in unknown.stderr, unknown.stderr

  let invalid = test.expect(
    ctx,
    r"""let known: List[NonEmpty[Int]] = [[1]]
let wrong: List[NonEmpty[Int]] = [[], @known]
for row in wrong { print f"{row.len()}" }
""",
    status: 2,
    stderr: ["check.validated-literal", "an empty list literal is not a NonEmpty[Int]"],
  )?
  assert "compact.indexed-build" not in invalid.stderr, invalid.stderr
}

test script_list_takes_its_element_type_from_any_use { |ctx|
  let output = test.expect(
    ctx,
    r"""var early = []
proc count() [] -> Int { early.len() }
early += [1]
print f"{count()}:{(early + [2]).len()}:{([2] + early).len()}:{([early] + [[2]]).len()}"
print f"{(if true { early } else { [2] }).len()}:{(match 1 { 1 => early, else => [2] }).len()}"
print f"{[2].extend(early).len()}:{(collect { yield early }).len()}"
var total = [0]
total += early
print f"{total.len()}"

var filled = []
proc fill(value: Int) { filled += [value] }
fill(4)
fill(5)
for value in filled { print f"{value}" }

var pushed = []
proc push(value: Str) [] -> Int { pushed = pushed.push(value)
  pushed.len() }
let _ = push("a")
print f"{push("b")}:{pushed.join(",")}"

if true {
  var item = []
  print f"{[@item, 1].len()}"
  var passed = []
  let typed: List[Int] = passed
  print f"{typed.len()}"
  var grown = []
  grown = grown.push(7)
  print f"{grown.len()}"
}
""",
    status: 0,
  )?
  assert output.stdout == "1:2:2:2\n1:1\n2:1\n2\n4\n5\n2:a,b\n1\n0\n1\n", output.stdout
  assert output.stderr == "", output.stderr
}

test script_list_without_an_element_type_is_refused_at_every_use { |ctx|
  for read in [
    "[v for v in x].len()",
    "(x |> collect()).len()",
    "(x |> where true |> collect()).len()",
    "x[0..0].len()",
    "(x + x).len()",
    "[@x].len()",
    "[x].len()",
    "(if true { x } else { [] }).len()",
    "(collect { yield x }).len()",
  ] {
    for source in [f"var x = []\nlet n = {read}\n", f"if true {{ var x = []; let n = {read} }}\n"] {
      let output = test.expect(ctx, source, status: 2, stderr: ["check.local-inference", "no unique concrete type is established"])?
      assert "compact.indexed-build" not in output.stderr, output.stderr
    }
  }
  let _ = test.expect(ctx, "var x = []\nfor item in x { print $item }\n", status: 2, stderr: ["check.local-inference"])?
  let _ = test.expect(ctx, "var x = []\nx += [1]\nx += [\"a\"]\n", status: 2, stderr: ["check.type-mismatch", "expected Int, found Str"])?
}

test script_list_inference_leaves_exports_records_and_factories_as_they_are { |ctx|
  for source in [
    "export let deps = []\n",
    "export let deps = []\nfor dep in deps { print $dep }\n",
    "let row = {a: []}\n",
    "var row = {a: []}\nrow.a += [1]\nassert row.a.len() == 1\n",
    "var row = {a: []}\nrow = {a: [1]}\nassert row.a.len() == 1\n",
    "var entries = map.empty()\nentries[\"a\"] = 1\nassert entries.len() == 1\n",
  ] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stderr == "", output.stderr
  }
  for source in [
    "export let deps = []\nlet n = deps.len()\n",
    "export let deps = []\nlet n = (deps + [1]).len()\n",
    "let row = {a: []}\nlet n = row.a.len()\n",
    "let entries = map.empty()\n",
    "let entries = map.empty()\nlet n = entries.len()\n",
    "let seen = set.empty()\n",
  ] {
    let output = test.expect(ctx, source, status: 2, stderr: ["check.local-inference"])?
    assert "compact.indexed-build" not in output.stderr, output.stderr
  }
}

test extend_supplies_the_item_type_of_an_empty_list_literal { |ctx|
  for source in [
    "proc total() [io] { let out = [].extend([7]); print (out.len()) }\ntotal()\n",
    "let out = [].extend([7])\nprint (out.len())\n",
    "let out = [].push(7)\nprint (out.len())\n",
  ] {
    let output = test.expect(ctx, source, status: 0)?
    assert output.stdout == "1\n", output.stdout
    assert output.stderr == "", output.stderr
  }
}

test local_empty_list_refuses_null_and_plain_values_in_either_order { |ctx|
  for case in [
    {first: "{a: 1, b: null}", second: "{a: 1, b: 2}"},
    {first: "{a: 1, b: 2}", second: "{a: 1, b: null}"},
    {first: "null", second: "2"},
    {first: "2", second: "null"},
  ] {
    let updates = "var x = []\nx += [" + case.first + "]\nx += [" + case.second + "]\nlet n = x.len()\n"
    for source in [updates, "proc f() {\n" + updates + "}\nf()\n"] {
      let output = test.expect(ctx, source, status: 2, stderr: ["check.type-mismatch", "Int", "Null"])?
      assert "compact.indexed-build" not in output.stderr, output.stderr
    }
  }
  let output = test.expect(ctx, r"""proc f(maybe: Int?) [io] {
  var x = []
  x += [null]
  x += [maybe]
  print ${x.len()}
}
f(2)
""", status: 0)?
  assert output.stdout == "2\n", output.stdout
}

# Each read is validated, so the list may hold what the later items do not say.
test local_empty_list_takes_unchecked_items_beside_known_ones { |ctx|
  let output = test.expect(ctx, r"""pure total(raw: Any) -> Int {
  var names = []
  if let Ok(items) = raw.require(List[Any]) { names += items }
  names += [name for name in ["ab"]]
  var count = 0
  for name in names {
    guard let text = name.require(Str) else { continue }
    count += text.count_chars()
  }
  count
}
print ${total([1])}
""", status: 0)?
  assert output.stdout == "2\n", output.stdout
}
