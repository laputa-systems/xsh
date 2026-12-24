use formal.scripts.inventory

# The inventory checker tests. Tests that check many coverage records compute the live state of the checkout
# once (`inventory.live_state`), because it parses every owner's Rust source and every Lean module.

proc repository(ctx: TestContext) [fs, error] -> Result[Path] {
  Ok(ctx.file.resolve()?.parent().parent().parent().parent())
}

proc fixture(ctx: TestContext, name: Str) [fs, error] -> Result[Path] {
  Ok(fp"{ctx.file.resolve()?.parent()}/fixtures/{name}")
}

# The message of a failed result, or `<accepted>` when it succeeded.
pure outcome(result) -> Str {
  match result {
    Ok(_) => "<accepted>"
    Err(failure) => failure.message
  }
}

proc rust(root: Path, relative: Str) [fs, error] -> Result[inventory.RustFile] {
  inventory.rust_file(fp"{root}/{relative}".read_text()?)
}

# `source` with its first `old` replaced by `new`.
pure replace_first(source: Str, old: Str, new: Str) -> Str {
  let parts = source.split(old)
  if parts.len() < 2 { source } else { parts[0] + new + parts[1..].join(old) }
}

# ---------------------------------------------------------------------------------------------------------
type JsonPath = List[Union[Str, Int]]

pure path_arguments(keys: JsonPath) -> List[Any] {
  let parts: List[Any] = [key for key in keys]
  parts
}

# Mutations build a new value so the original evidence remains available for the other controls.
pure with_value(value: Any, keys: JsonPath, replacement: Str) -> Result[Any] {
  json.set(value, path_arguments(keys), json.decode(replacement)?)
}

pure without(value: Any, keys: JsonPath) -> Result[Any] { json.remove(value, path_arguments(keys)) }

pure appended(value: Any, keys: JsonPath, replacement: Str) -> Result[Any] {
  let entries = json.get(value, path_arguments(keys))?.require(List[Any])?
  json.set(value, path_arguments(keys), entries.push(json.decode(replacement)?))
}

pure get(value: Any, keys: JsonPath) -> Any { json.get(value, path_arguments(keys), null) }

pure text(value: Any, keys: JsonPath) -> Str { get(value, keys).require(Str) ?? "" }

pure items(value: Any, keys: JsonPath) -> List[Any] { get(value, keys).require(List[Any]) ?? [] }

pure texts(value: Any, keys: JsonPath) -> List[Str] { [item.require(Str) ?? "" for item in items(value, keys)] }

pure quoted(value: Str) -> Result[Str] { json.encode(value) }

pure encoded(value: Any) -> Result[Str] { json.encode(value) }

# ---------------------------------------------------------------------------------------------------------
# Coverage records.

proc git_object(root: Path, revision: Str) [process] -> Str? {
  let location = root.display()
  let result = try { run.capture --text git -C $location rev-parse --verify --end-of-options $revision }
  if let Ok(captured) = result {
    if captured.status.ok { captured.stdout.trim() } else { null }
  } else {
    null
  }
}

# The source identity of `revision` as JSON text, or null when the checkout does not have the commit.
proc source_identity(root: Path, revision: Str) [process, error] -> Result[Str?] {
  guard let commit_id = git_object(root, revision + "^{commit}") else { return Ok(null) }
  let tree = git_object(root, commit_id + "^{tree}") ?? ""
  Ok("{\"commit\":" + quoted(commit_id)? + ",\"tree\":" + quoted(tree)? + "}")
}

proc head_identity(root: Path) [process, error] -> Result[Str] {
  if let identity = source_identity(root, "HEAD")? { identity } else { fail "the checkout has no HEAD commit" }
}

proc recorded_coverage(root: Path) [fs, error] -> Result[Any] { inventory.load_json(fp"{root}/formal/coverage.json") }

# The recorded coverage frozen at HEAD. A shallow clone may not have the recorded frozen commit, and every
# mutation below is about a later check, so the mutations start from a commit that the checkout has.
proc coverage(root: Path) [fs, process, error] -> Result[Any] {
  with_value(recorded_coverage(root)?, ["source_identity"], head_identity(root)?)
}

# The recorded coverage frozen at HEAD with one finite conformance case from `case_fixture`.
proc coverage_with_case(ctx: TestContext, root: Path, case_fixture: Str) [fs, process, error] -> Result[Any] {
  let case = inventory.load_json(fixture(ctx, case_fixture)?)?
  var value = with_value(coverage(root)?, ["source_state"], "\"frozen-post-consolidation\"")?
  value = with_value(value, ["finite_conformance", "status"], "\"passed\"")?
  with_value(value, ["finite_conformance", "cases"], "[" + encoded(case)? + "]")
}

proc frozen_coverage_with_case(ctx: TestContext, root: Path) [fs, process, error] -> Result[Any] { coverage_with_case(ctx, root, "xsht-case.json") }

proc cargo_coverage_with_case(ctx: TestContext, root: Path) [fs, process, error] -> Result[Any] { coverage_with_case(ctx, root, "cargo-case.json") }

proc lean(root: Path) [fs, error] -> Result[inventory.Lean] {
  inventory.lean_of(root, inventory.lean_module_sources(fp"{root}/formal")?)
}

# One coverage edit and the error it must cause.
type Mutation = {label: Str, coverage: Any, message: Str}

proc expect_rejected(root: Path, live: inventory.Live, mutations: List[Mutation]) [fs, process, error] {
  for mutation in mutations {
    let message = outcome(inventory.validate_coverage(root, mutation.coverage, live:))
    assert mutation.message in message, f"{mutation.label}: {message}"
  }
}

# ---------------------------------------------------------------------------------------------------------
# The recorded inventory.

# Pin the membership of the reviewed baseline, not a global count that changes whenever a new
# theorem is registered. Identity is a JSON tuple rather than a joined string, so distinct tuples
# cannot collide. The live validator separately checks every new row and all certificate/obligation
# boundaries. Updating the baseline is an explicit review decision, not an automatic count bump.
pure frozen_fragment_membership(roots: List[Any], baseline: List[Any]) -> Result[Bool] {
  let ids = set.from([text(row, ["id"]) for row in roots])
  return Ok(false) when ids.len() != roots.len() or baseline.is_empty()
  let actual = set.from(collect {
    for row in roots { yield encoded([text(row, ["id"]), text(row, ["module"]), text(row, ["declaration"])])? }
  })
  let pinned = collect {
    for row in baseline {
      let identity = row.require(List[Str])?
      return Ok(false) when identity.len() != 3
      yield encoded(identity)?
    }
  }
  return Ok(false) when set.from(pinned).len() != pinned.len()
  Ok([key for key in pinned if !(key in actual)].is_empty())
}

proc frozen_baseline(ctx: TestContext) [fs, error] -> Result[List[Any]] {
  inventory.load_json(fixture(ctx, "frozen-fragment-membership.json")?)?.require()
}

test test_current_owner_sets_match_frozen_inventory { |ctx|
  let root = repository(ctx)?
  let recorded = recorded_coverage(root)?
  let commit = text(recorded, ["source_identity", "commit"])
  # A shallow clone may not have the recorded frozen commit; the commit's tree is then checked where the
  # history is complete, and the rest of the record is checked against HEAD.
  let recorded_tree = git_object(root, commit + "^{tree}")
  let checked = if recorded_tree == null { coverage(root)? } else { recorded }
  if let tree = recorded_tree { assert tree == text(recorded, ["source_identity", "tree"]) }
  let summary = inventory.validate_coverage(root, checked)?
  assert summary.owners == inventory.owner_specs().len()
  assert summary.owners == 91
  assert set.from(get(recorded, ["core_inventory"]).require(Record)?.keys()) == set.from([spec.id for spec in inventory.owner_specs()])
  let roots = items(recorded, ["fragment_roots"])
  assert summary.fragment_roots == roots.len()
  assert frozen_fragment_membership(roots, frozen_baseline(ctx)?)?, "the reviewed fragment root baseline changed"
  let certificates = set.from([text(row, ["id"]) for row in items(recorded, ["artifact_certificates"])])
  assert certificates == set.from([
    "artifact.integer-arithmetic-locals", "artifact.integer-calls-conditional", "artifact.integer-assignments",
    "artifact.boolean-comparison-control", "artifact.checked-facts", "artifact.scoped-checked-facts",
    "artifact.result-construction-control", "artifact.result-propagation-control", "artifact.integer-let-calls",
    "artifact.integer-computed-let-calls", "artifact.integer-several-let-calls", "artifact.integer-record-local-ir",
    "artifact.integer-record-local-pair", "artifact.raw-ir-structure", "artifact.raw-ir-features",
  ])
  assert summary.artifact_certificates == certificates.len()
  assert summary.obligations == 77
  let closed = [text(row, ["id"]) for row in items(recorded, ["universal_theorems"]) if text(row, ["status"]) == "closed"] |> sort |> collect
  assert closed == ["BASE-NUM", "EFF-BOUNDS", "EFF-LATTICE", "EFF-SOLVE", "PAR-BOUND", "VAL-ERASE", "VAL-PRESERVE", "VAL-REQUIRE", "VAL-STORE", "VAL-UNION", "VAL-WIDEN"]
  assert summary.closed_obligations == closed.len()
  assert text(recorded, ["source_state"]) == "frozen-post-consolidation"
  assert text(recorded, ["finite_conformance", "status"]) == "passed"
  let arithmetic = "runtime::eval::indexed::full::formal_bridge::arithmetic::tests::"
  let facts = "runtime::eval::indexed::full::formal_bridge::facts::tests::"
  let expected_cases = ["tests/xsh/float-equality.xsh::test_float_constant_equality_uses_ieee_values", "tests/xsh/float-equality.xsh::test_float_runtime_equality_uses_ieee_values", "tests/xsh/float-equality.xsh::test_keyed_stages_compare_recursive_float_keys_semantically", "tests/xsh/float-equality.xsh::test_keyed_stages_use_ieee_float_equality", @[arithmetic + name for name in [
    "exported_documents_are_the_lean_certified_bytes",
    "exported_artifact_has_an_integer_arithmetic_row_over_an_identifier_operand",
    "exported_artifact_has_a_conditional_over_parameters_and_a_call_to_it",
    "structurally_malformed_calls_and_conditionals_are_rejected",
    "source_and_artifact_association_is_explicit",
    "wire_corruptions_are_rejected_by_the_decoder",
    "tampered_observations_are_rejected_against_the_scheduled_run",
    "mutated_programs_are_rejected_by_the_verifier_or_the_recorded_run",
  ]], @[facts + name for name in [
    "exported_facts_are_the_lean_certified_bytes",
    "a_wrong_checker_fact_changes_the_export",
    "a_wrong_exported_document_is_not_the_recorded_one",
  ]], @[arithmetic + name for name in [
    "exported_assignment_rows_are_the_typed_integer_family",
    "mutated_assignments_are_rejected_by_the_verifier_or_the_recorded_run",
    "structurally_malformed_assignments_are_rejected",
  ]]]
  assert [text(case, ["test_id"]) for case in items(recorded, ["finite_conformance", "cases"])] == expected_cases
}

test test_frozen_fragment_membership_rejects_removal_replacement_and_duplicate { |ctx|
  let roots = items(recorded_coverage(repository(ctx)?)?, ["fragment_roots"])
  let baseline = frozen_baseline(ctx)?
  let pinned_id = baseline[0].require(List[Str])?[0]
  let matching = [row for row in roots if text(row, ["id"]) == pinned_id]
  assert matching.len() == 1
  let first = matching[0]
  let dropped = [row for row in roots if text(row, ["id"]) != pinned_id]
  let replacement = with_value(first, ["id"], quoted("fragment.synthetic.replacement")?)?
  let renamed_theorem = with_value(first, ["declaration"], quoted("Xsh.Synthetic.replacement")?)?
  let moved_theorem = with_value(first, ["module"], quoted("Xsh.Synthetic")?)?
  assert frozen_fragment_membership(roots, baseline)?
  assert !frozen_fragment_membership(dropped, baseline)?
  assert !frozen_fragment_membership(dropped.push(replacement), baseline)?
  assert !frozen_fragment_membership(dropped.push(renamed_theorem), baseline)?
  assert !frozen_fragment_membership(dropped.push(moved_theorem), baseline)?
  assert !frozen_fragment_membership(roots.push(first), baseline)?
  assert !frozen_fragment_membership(roots, baseline.push(baseline[0]))?
  # This only tests that a distinct addition does not erase baseline membership; the live validator
  # still independently rejects synthetic or invalid theorem declarations.
  assert frozen_fragment_membership(roots.push(replacement), baseline)?
}

test test_root_import_reaches_every_project_module { |ctx|
  let root = repository(ctx)?
  let modules = lean(root)?
  assert inventory.reachable_lean_modules(modules)? == set.from(modules.modules.keys())
}

# One pinned check from `fixtures/pinned-fragment-roots.json` against the recorded fragment roots.
pure pinned_check_holds(check: Any, roots: List[Any]) -> Result[Bool] {
  let field = text(check, ["field"])
  let relation = text(check, ["relation"])
  let values = set.from(texts(check, ["values"]))
  if relation == "contains" {
    return Ok([value for value in values.to_list() if [row for row in roots if value in text(row, [field])].is_empty()].is_empty())
  }
  let modules = set.from(texts(check, ["modules"]))
  let prefix: Str? = if get(check, ["prefix"]) is Str { text(check, ["prefix"]) } else { null }
  let selected = collect {
    for row in roots {
      let unit = text(row, ["module"])
      let chosen = if let start = prefix { unit.starts_with(start) } else { unit in modules }
      yield text(row, [field]) when chosen
    }
  }
  let found = set.from(selected)
  match relation {
    "equal" => Ok(found == values)
    "subset" => Ok([value for value in values.to_list() if !(value in found)].is_empty())
    else => { fail f"unknown relation {relation}" }
  }
}

test test_fragment_roots_cover_every_theorem_module { |ctx|
  let root = repository(ctx)?
  let recorded = recorded_coverage(root)?
  let roots = items(recorded, ["fragment_roots"])
  let modules = lean(root)?
  let reachable = inventory.reachable_lean_modules(modules)?
  let certified = set.from([text(row, ["module"]) for row in items(recorded, ["artifact_certificates"])])
  let ids = inventory.validate_fragment_roots(get(recorded, ["fragment_roots"]), modules, reachable, certified,
    inventory.closed_obligation_modules(get(recorded, ["universal_theorems"])))?
  assert ids.len() == roots.len()
  for check in items(inventory.load_json(fixture(ctx, "pinned-fragment-roots.json")?)?, ["checks"]) {
    assert pinned_check_holds(check, roots)?, encoded(check)?
  }
  for row in roots {
    continue unless text(row, ["module"]) == "Xsh.Validation.BoundedRefinements"
    assert "independent mathematical relation" in text(row, ["scope"])
    assert "not XSH assignability" in text(row, ["scope"])
    assert "Does not model XSH assignability or prove VAL-WIDEN" in text(row, ["boundary"])
  }
  let widen = [row for row in items(recorded, ["universal_theorems"]) if text(row, ["id"]) == "VAL-WIDEN"]
  assert widen.len() == 1
  assert text(widen[0], ["status"]) == "closed"
  assert text(widen[0], ["module"]) == "Xsh.Validation.Core.Widen"
  assert text(widen[0], ["declaration"]) == "Xsh.Validation.Core.Widen.validated_widening"
}

test test_artifact_certificate_is_not_a_fragment_root { |ctx|
  let recorded = recorded_coverage(repository(ctx)?)?
  let certificate = items(recorded, ["artifact_certificates"])[0]
  assert text(certificate, ["evidence_class"]) == "ARTIFACT_CERTIFIED"
  assert text(certificate, ["artifact_kind"]) == "source-ir-pair"
  let fragment_declarations = set.from([text(row, ["declaration"]) for row in items(recorded, ["fragment_roots"])])
  let named = [text(certificate, ["certificate"]), @texts(certificate, ["supporting_theorems"]), @texts(certificate, ["rejection_theorems"])]
  assert [name for name in named if name in fragment_declarations].is_empty()
  assert set.from([text(row, ["evidence_class"]) for row in items(recorded, ["fragment_roots"])]) == set.from(["SPEC_PROVED"])
}

# ---------------------------------------------------------------------------------------------------------
# Rejected coverage records.

test test_fragment_root_and_certificate_mutations_fail { |ctx|
  let root = repository(ctx)?
  let live = inventory.live_state(root)?
  let base = coverage(root)?
  let roots = items(base, ["fragment_roots"])
  let first_root = encoded(roots[0])?
  let kept = [encoded(row)? for row in roots if text(row, ["module"]) != "Xsh.Values.Scalars"]
  var mutations = [
    Mutation(label: "missing module", coverage: with_value(base, ["fragment_roots"], "[" + kept.join(",") + "]")?, message: "missing fragment roots"),
    Mutation(label: "duplicate root", coverage: appended(base, ["fragment_roots"], first_root)?, message: "duplicate fragment root id"),
    Mutation(label: "missing theorem", coverage: with_value(base, ["fragment_roots", 0, "declaration"], "\"Xsh.Foundation.missing_root\"")?,
      message: "not a public theorem"),
  ]

  var reopened = base
  for index in range(items(base, ["universal_theorems"]).len()) {
    continue unless text(base, ["universal_theorems", index, "id"]) == "VAL-ERASE"
    reopened = with_value(reopened, ["universal_theorems", index, "status"], "\"planned\"")?
    reopened = without(reopened, ["universal_theorems", index, "module"])?
    reopened = without(reopened, ["universal_theorems", index, "declaration"])?
  }
  mutations += [Mutation(label: "closed module without its row", coverage: reopened, message: "missing fragment roots")]

  let planned = [index for index in range(items(base, ["universal_theorems"]).len()) if text(base, ["universal_theorems", index, "status"]) == "planned"]
  var closing = with_value(base, ["universal_theorems", planned[0], "proof_root_id"], quoted(text(roots[0], ["id"]))?)?
  closing = with_value(closing, ["universal_theorems", planned[0], "status"], "\"proved\"")?
  mutations += [Mutation(label: "fragment closes an obligation", coverage: closing, message: "cannot close theorem obligation")]

  let certificate: JsonPath = ["artifact_certificates", 0]
  let fields = [
    ["evidence_class", "\"SPEC_PROVED\"", "must use ARTIFACT_CERTIFIED"],
    ["artifact_kind", "\"transcript\"", "unknown artifact kind"],
    ["proposition", "\" \"", "proposition must be nonempty text"],
    ["boundary", "\"\"", "boundary must be nonempty text"],
    ["artifact_definitions", "[]", "definitions must list at least 1"],
    ["rejection_theorems", "[]", "rejection theorems must list at least 1"],
    ["module", "\"Xsh.Absent\"", "names missing module"],
    ["unrecorded", "true", "invalid shape"],
  ]
  for row in fields {
    mutations += [Mutation(label: f"certificate {row[0]}", coverage: with_value(base, [@certificate, row[0]], row[1])?, message: row[2])]
  }
  let absent = "\"Xsh.Conformance.Vertical.absent\""
  for row in [["artifact_definitions", "identity is not a definition"], ["supporting_theorems", "not a public theorem"], ["rejection_theorems", "not a public theorem"]] {
    mutations += [Mutation(label: f"absent {row[0]}", coverage: with_value(base, [@certificate, row[0], 0], absent)?, message: row[1])]
  }
  let definition = text(base, [@certificate, "artifact_definitions", 0]) |> quoted(_)?
  mutations += [
    Mutation(label: "definition as certificate", coverage: with_value(base, [@certificate, "certificate"], definition)?, message: "not a public theorem"),
    Mutation(label: "repeated declaration", coverage: appended(base, [@certificate, "supporting_theorems"], quoted(text(base, [@certificate, "certificate"]))?)?,
      message: "duplicate artifact certificate declaration"),
    Mutation(label: "repeated certificate", coverage: appended(base, ["artifact_certificates"], encoded(get(base, certificate))?)?,
      message: "duplicate artifact certificate id"),
    Mutation(label: "no certificates", coverage: with_value(base, ["artifact_certificates"], "[]")?, message: "missing fragment roots"),
  ]

  var shared = with_value(json.decode(first_root)?, ["id"], "\"fragment.duplicate-certificate\"")?
  shared = with_value(shared, ["module"], quoted(text(base, [@certificate, "module"]))?)?
  shared = with_value(shared, ["declaration"], quoted(text(base, [@certificate, "rejection_theorems", 0]))?)?
  mutations += [Mutation(label: "certificate as fragment root", coverage: appended(base, ["fragment_roots"], encoded(shared)?)?,
    message: "both fragment roots and artifact certificates")]
  expect_rejected(root, live, mutations)
}

test test_schema_owner_and_evidence_class_mutations_fail { |ctx|
  let root = repository(ctx)?
  let live = inventory.live_state(root)?
  let base = coverage(root)?
  let classes = [encoded(row)? for row in items(base, ["evidence_classes"])]
  expect_rejected(root, live, [
    Mutation(label: "schema 2", coverage: with_value(base, ["schema"], "2")?, message: "unsupported coverage schema"),
    Mutation(label: "schema 3", coverage: with_value(base, ["schema"], "3")?, message: "unsupported coverage schema"),
    Mutation(label: "schema true", coverage: with_value(base, ["schema"], "true")?, message: "unsupported coverage schema"),
    Mutation(label: "no certificate list", coverage: without(base, ["artifact_certificates"])?, message: "coverage root keys differ"),
    Mutation(label: "four evidence classes", coverage: with_value(base, ["evidence_classes"], "[" + classes[..4].join(",") + "]")?,
      message: "five campaign evidence classes"),
    Mutation(label: "stale boundary", coverage: with_value(base, ["core_inventory", "runtime.value", "boundary"], "\"everything\"")?,
      message: "stale boundary metadata"),
    Mutation(label: "missing owner", coverage: without(base, ["core_inventory", "types.semantic"])?, message: "owner entries differ"),
  ])
  assert "duplicate fixture entries" in outcome(inventory.compare_owner_items("fixture", ["Any", "Any"], ["Any"]))
}

test test_source_identity_mutations_fail { |ctx|
  let root = repository(ctx)?
  let live = inventory.live_state(root)?
  let base = coverage(root)?
  let frozen = frozen_coverage_with_case(ctx, root)?
  let commit = text(frozen, ["source_identity", "commit"])
  let tree = text(frozen, ["source_identity", "tree"])
  let unfrozen = with_value(frozen, ["source_state"], "\"provisional-during-consolidation\"")?
  var mutations = [
    Mutation(label: "provisional with cases", coverage: with_value(unfrozen, ["source_identity"], "null")?, message: "require a frozen source identity"),
    Mutation(label: "frozen without identity", coverage: with_value(base, ["source_identity"], "null")?, message: "requires exact commit and tree"),
    Mutation(label: "unknown commit", coverage: with_value(frozen, ["source_identity", "commit"], quoted("0000000000000000000000000000000000000000")?)?, message: "commit does not exist"),
    Mutation(label: "short commit", coverage: with_value(frozen, ["source_identity", "commit"], quoted(commit[..-1])?)?, message: "full lowercase Git object id"),
    Mutation(label: "short tree", coverage: with_value(frozen, ["source_identity", "tree"], quoted(tree[..-1])?)?, message: "full lowercase Git object id"),
    Mutation(label: "provisional with identity", coverage: with_value(with_value(base, ["source_state"], "\"provisional-during-consolidation\"")?, ["source_identity"],
      "{\"commit\":" + quoted("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")? + ",\"tree\":" + quoted("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")? + "}")?, message: "cannot carry a frozen source identity"),
  ]
  # A clone of depth one has no parent commit to take a different tree from.
  if let parent = source_identity(root, "HEAD^")? {
    let parent_tree = text(json.decode(parent)?, ["tree"])
    mutations += [Mutation(label: "parent tree", coverage: with_value(frozen, ["source_identity", "tree"], quoted(parent_tree)?)?,
      message: "does not match the commit root tree")]
  }
  expect_rejected(root, live, mutations)
}

test test_frozen_source_commit_must_be_in_the_history_of_head { |ctx|
  let root = repository(ctx)?
  let location = root.display()
  let frozen = frozen_coverage_with_case(ctx, root)?
  let tree = text(frozen, ["source_identity", "tree"])
  let objects = (run.text git -C $location rev-parse --path-format=absolute --git-path objects).trim()
  # The side commit goes to a scratch object store, so the repository is not changed.
  let overlay: Map[Str] = {
    GIT_OBJECT_DIRECTORY: test.temp_dir(ctx)?.display(),
    GIT_ALTERNATE_OBJECT_DIRECTORIES: objects,
    GIT_AUTHOR_NAME: "t",
    GIT_AUTHOR_EMAIL: "t@t",
    GIT_COMMITTER_NAME: "t",
    GIT_COMMITTER_EMAIL: "t@t",
  }
  let message = env (overlay) {
    let side = (run.text git -C $location commit-tree $tree -p HEAD -m side).trim()
    outcome(inventory.validate_coverage(root, with_value(frozen, ["source_identity", "commit"], quoted(side)?)?))
  }?
  assert "not in the history of HEAD" in message, message
}

# ---------------------------------------------------------------------------------------------------------
# Accepted source identities and finite conformance transcripts.

test test_frozen_source_identities_and_named_cases_are_accepted { |ctx|
  let root = repository(ctx)?
  let live = inventory.live_state(root)?
  let frozen = frozen_coverage_with_case(ctx, root)?
  let _ = inventory.validate_coverage(root, frozen, live:)?
  if let parent = source_identity(root, "HEAD^")? {
    let _ = inventory.validate_coverage(root, with_value(frozen, ["source_identity"], parent)?, live:)?
  }
  let stdout: JsonPath = ["finite_conformance", "cases", 0, "actual_result", "stdout"]
  let slower = with_value(frozen, stdout, quoted(text(frozen, stdout).replace("ok 0ms", with: "ok 48ms"))?)?
  let _ = inventory.validate_coverage(root, slower, live:)?
  let cargo = cargo_coverage_with_case(ctx, root)?
  let _ = inventory.validate_coverage(root, cargo, live:)?
  let slower_cargo = with_value(cargo, stdout, quoted(text(cargo, stdout).replace("finished in 0.01s", with: "finished in 91.47s"))?)?
  let _ = inventory.validate_coverage(root, slower_cargo, live:)?
  let refiltered = with_value(slower_cargo, stdout, quoted(text(slower_cargo, stdout).replace("12 filtered out", with: "13 filtered out"))?)?
  assert "result does not match expectation" in outcome(inventory.validate_coverage(root, refiltered, live:))
  let without_artifact = without(cargo, ["finite_conformance", "cases", 0, "binary_sha256s", "cargo-test:xsh:lib"])?
  assert "binary roles must be" in outcome(inventory.validate_coverage(root, without_artifact, live:))
}

# The finite conformance checks of the coverage `record`, as `validate_coverage` runs them after its earlier checks.
pure finite_outcome(record: Any) -> Str {
  outcome(inventory.validate_finite_conformance(get(record, ["finite_conformance"]), get(record, ["source_state"]), get(record, ["source_identity"])))
}

test test_finite_conformance_case_rows_fail { |ctx|
  let root = repository(ctx)?
  let frozen = frozen_coverage_with_case(ctx, root)?
  let case: JsonPath = ["finite_conformance", "cases", 0]
  assert finite_outcome(frozen) == "<accepted>"
  let cases = [
    [appended(frozen, ["finite_conformance", "cases"], encoded(get(frozen, case))?)?, "duplicate finite conformance case name"],
    [with_value(frozen, [@case, "evidence_class"], "\"SPEC_PROVED\"")?, "must use RUST_CONFORMANCE"],
    [with_value(frozen, [@case, "binary_sha256s", "xsht"], "\"\"")?, "binary SHA-256 per role"],
    [without(frozen, [@case, "binary_sha256s", "xsh"])?, "binary roles must be"],
    [with_value(frozen, [@case, "profile"], "\" \"")?, "binary profile"],
    [with_value(frozen, [@case, "target"], "\" \"")?, "binary target"],
    [with_value(frozen, [@case, "status"], "\"failed\"")?, "must have passed status"],
    [with_value(frozen, [@case, "actual_result", "exit_code"], "1")?, "result does not match expectation"],
    [with_value(frozen, [@case, "command"], "[\"true\"]")?, "unsupported evidence runner"],
    [with_value(frozen, [@case, "test_id"], "\"some-other-test\"")?, "test identifier does not match argv"],
    [appended(frozen, [@case, "command"], "\"--help\"")?, "exact xsht test command"],
    [with_value(frozen, [@case, "actual_result"], "null")?, "actual result must record"],
  ]
  for row in cases {
    let message = finite_outcome(row[0])
    assert row[1].require(Str)? in message, message
  }
  let normalized = "{\"exit_code\":0,\"stdout\":" + quoted(text(frozen, [@case, "actual_result", "stdout"]))? + ",\"stderr\":\"\"}"
  assert "normalized test outcome" in finite_outcome(with_value(frozen, [@case, "expected_result"], normalized)?)
  let stdout = [@case, "actual_result", "stdout"]
  assert "unexpected xsht result output" in finite_outcome(with_value(frozen, stdout, quoted(text(frozen, stdout) + "unexpected output\n")?)?)
  let cargo = cargo_coverage_with_case(ctx, root)?
  assert finite_outcome(cargo) == "<accepted>"
  let soon = quoted(text(cargo, stdout).replace("finished in 0.01s", with: "finished in soon"))?
  assert "invalid cargo test result transcript" in finite_outcome(with_value(cargo, stdout, soon)?)
}

proc transcript(stdout: Str) [error] -> Result[Str] { Ok("{\"exit_code\":0,\"stdout\":" + quoted(stdout)? + ",\"stderr\":\"\"}") }

test test_xsht_case_requires_one_named_passing_test { |ctx|
  let frozen = frozen_coverage_with_case(ctx, repository(ctx)?)?
  let case: JsonPath = ["finite_conformance", "cases", 0]
  let id = text(frozen, [@case, "test_id"])
  let outcomes = [
    ["no matching tests", "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 skipped\n"],
    ["multiple tests", f"running 2 tests\n{id} ... ok 0ms\ntests/xsh/other.xsh::test_other ... ok 0ms\ntest result: ok. 2 passed; 0 failed; 0 skipped\n"],
    ["wrong test id", "running 1 tests\ntests/xsh/other.xsh::test_other ... ok 0ms\ntest result: ok. 1 passed; 0 failed; 0 skipped\n"],
    ["skipped test", f"running 1 tests\n{id} ... skipped: unavailable 0ms\ntest result: ok. 0 passed; 0 failed; 1 skipped\n"],
  ]
  for row in outcomes {
    let message = finite_outcome(with_value(frozen, [@case, "actual_result"], transcript(row[1])?)?)
    assert message != "<accepted>", row[0]
  }
}

test test_cargo_case_requires_one_named_passing_test { |ctx|
  let cargo = cargo_coverage_with_case(ctx, repository(ctx)?)?
  let case: JsonPath = ["finite_conformance", "cases", 0]
  let id = text(cargo, [@case, "test_id"])
  let summary = "0 measured; "
  let outcomes = [
    ["no matching tests", f"running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; {summary}0 filtered out; finished in 0.00s\n"],
    ["multiple tests", f"running 2 tests\ntest {id} ... ok\ntest extra::test ... ok\ntest result: ok. 2 passed; 0 failed; 0 ignored; {summary}1 filtered out; finished in 0.01s\n"],
    ["ignored test", f"running 1 test\ntest {id} ... ignored\ntest result: ok. 0 passed; 0 failed; 1 ignored; {summary}1 filtered out; finished in 0.00s\n"],
    ["wrong test id", f"running 1 test\ntest another::test ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; {summary}1 filtered out; finished in 0.01s\n"],
  ]
  for row in outcomes {
    let message = finite_outcome(with_value(cargo, [@case, "actual_result"], transcript(row[1])?)?)
    assert message != "<accepted>", row[0]
  }
}

test test_duplicate_json_keys_fail { |ctx|
  assert "duplicate JSON object key" in outcome(inventory.load_json(fixture(ctx, "duplicate-key.json")?))
}

# ---------------------------------------------------------------------------------------------------------
# Lean modules, fragment roots and obligations.

test test_mutating_a_lookup_cannot_authenticate_a_forged_theorem { |ctx|
  let root = repository(ctx)?
  let recorded = recorded_coverage(root)?
  let modules = lean(root)?
  let reachable = inventory.reachable_lean_modules(modules)?
  let certified = set.from([text(row, ["module"]) for row in items(recorded, ["artifact_certificates"])])
  let _ = inventory.validate_fragment_roots(get(recorded, ["fragment_roots"]), modules, reachable, certified,
    inventory.closed_obligation_modules(get(recorded, ["universal_theorems"])))?
  let unit = text(recorded, ["fragment_roots", 0, "module"])
  let forged = "Xsh.InventoryForged.root"
  let declarations = inventory.lean_declarations(modules.modules.get(unit)?.read_text()?)?.theorems
  assert !(forged in declarations)
  # Values do not change in place: a copy with the forged theorem leaves the index that the check reads alone.
  assert forged in declarations.add(forged)
  var roots = with_value(get(recorded, ["fragment_roots"]), [0, "id"], quoted(f"fragment.{forged}")?)?
  roots = with_value(roots, [0, "declaration"], quoted(forged)?)?
  assert "is not a public theorem" in outcome(inventory.validate_fragment_roots(roots, modules, reachable, certified, set.from([])))
}

proc fixture_lean(ctx: TestContext, root: Path) [fs, error] -> Result[inventory.Lean] {
  var modules: Map[Str, Path] = {}
  inventory.lean_of(root, modules.set("Xsh.Fixture", fixture(ctx, "commented_theorem.lean.txt")?))
}

test test_comment_only_declaration_cannot_satisfy_a_fragment_root { |ctx|
  let root = repository(ctx)?
  assert inventory.lean_declarations(fixture(ctx, "commented_theorem.lean.txt")?.read_text()?)?.theorems == set.from(["Xsh.Fixture.real_theorem"])
  let roots = json.decode("[{\"id\":\"fragment.fixture.comment\",\"module\":\"Xsh.Fixture\",\"declaration\":\"Xsh.Fixture.not_a_theorem\","
    + "\"evidence_class\":\"SPEC_PROVED\",\"status\":\"fragment\",\"scope\":\"No proof scope.\",\"boundary\":\"No theorem exists in this module.\"}]")?
  let message = outcome(inventory.validate_fragment_roots(roots, fixture_lean(ctx, root)?, set.from(["Xsh.Fixture"]), set.from([]), set.from([])))
  assert "not a public theorem" in message, message
}

test test_unreachable_theorem_root_module_fails { |ctx|
  let modules = lean(repository(ctx)?)?
  let reachable = set.from([unit for unit in inventory.reachable_lean_modules(modules)?.to_list() if unit != "Xsh.Values.Scalars"])
  let roots = json.decode("[{\"id\":\"fragment.scalar.round-trip\",\"module\":\"Xsh.Values.Scalars\",\"declaration\":\"Xsh.Values.decode_encode_int\","
    + "\"evidence_class\":\"SPEC_PROVED\",\"status\":\"fragment\",\"scope\":\"Scalar representation only.\","
    + "\"boundary\":\"No full-language or Rust conformance claim.\"}]")?
  let message = outcome(inventory.validate_fragment_roots(roots, modules, reachable, set.from([]), set.from([])))
  assert "unreachable Lean theorem modules" in message, message
}

proc plan(root: Path) [fs, error] -> Result[Str] { fp"{root}/xsh-lean.md".read_text() }

# Every recorded obligation as a planned row without a root.
proc planned_obligations(root: Path) [fs, error] -> Result[Any] {
  let rows: List[Str] = collect {
    for entry in items(recorded_coverage(root)?, ["universal_theorems"]) {
      var row = entry
      for key in ["module", "declaration"] {
        if key in get(row, []).require(Record)?.keys() { row = without(row, [key])? }
      }
      yield encoded(with_value(row, ["status"], "\"planned\"")?)?
    }
  }
  json.decode("[" + rows.join(",") + "]")
}

# The planned obligations with the first one closed by the fixture's theorem.
proc closed_obligations(root: Path) [fs, error] -> Result[Any] {
  var obligations = with_value(planned_obligations(root)?, [0, "status"], "\"closed\"")?
  obligations = with_value(obligations, [0, "module"], "\"Xsh.Fixture\"")?
  with_value(obligations, [0, "declaration"], "\"Xsh.Fixture.real_theorem\"")
}

pure closed_outcome(plan_text: Str, obligations: Any, modules: inventory.Lean, reachable: Set[Str], fragment_declarations: Set[Str] = set.from([])) -> Str {
  outcome(inventory.validate_obligation_entries(plan_text, obligations, set.from([]), modules, reachable, fragment_declarations))
}

test test_closed_obligation_rules { |ctx|
  let root = repository(ctx)?
  let text_plan = plan(root)?
  let obligations = closed_obligations(root)?
  let modules = fixture_lean(ctx, root)?
  let reachable = set.from(["Xsh.Fixture"])
  assert inventory.validate_obligation_entries(text_plan, obligations, set.from([]), modules, reachable, set.from([]))?.len() == 77
  let first = obligations
  let cases = [
    [with_value(first, [0, "declaration"], "\"Xsh.Fixture.not_a_theorem\"")?, "not a public theorem"],
    [with_value(with_value(first, [0, "module"], "\"Xsh.Absent\"")?, [0, "declaration"], "\"Xsh.Absent.real_theorem\"")?, "names missing module"],
    [with_value(first, [0, "declaration"], "\"Xsh.Other.real_theorem\"")?, "qualified by Xsh.Fixture"],
    [with_value(with_value(with_value(first, [1, "status"], "\"closed\"")?, [1, "module"], "\"Xsh.Fixture\"")?, [1, "declaration"],
      "\"Xsh.Fixture.real_theorem\"")?, "reuses root declaration"],
    [with_value(first, [0, "status"], "\"planned\"")?, "cannot claim a proof root"],
    [without(without(first, [0, "module"])?, [0, "declaration"])?, "must name its root"],
    [with_value(first, [0, "status"], "\"proved\"")?, "planned or closed"],
    [with_value(first, [0, "proof_root_id"], "\"full.OTHER\"")?, "full proof-root id"],
    [with_value(first, [0, "evidence_class"], "\"RUST_CONFORMANCE\"")?, "must use SPEC_PROVED"],
  ]
  for row in cases {
    let message = closed_outcome(text_plan, row[0], modules, reachable)
    assert row[1].require(Str)? in message, message
  }
  assert "unreachable from Xsh" in closed_outcome(text_plan, obligations, modules, set.from([]))
  assert "cannot close theorem obligation" in closed_outcome(text_plan, obligations, modules, reachable, fragment_declarations: set.from(["Xsh.Fixture.real_theorem"]))
}

test test_block_commented_import_does_not_make_closed_root_reachable { |ctx|
  let root = repository(ctx)?
  let text_plan = plan(root)?
  let obligations = closed_obligations(root)?
  let directory = test.temp_dir(ctx)?
  let module_root = fp"{directory}/Xsh.lean"
  var files: Map[Str, Path] = {}
  files = files.set("Xsh.Fixture", fixture(ctx, "commented_theorem.lean.txt")?).set("Xsh", module_root)
  for source in ["/-\nimport Xsh.Fixture\n-/\n", "/- outer\n/- inner -/\nimport Xsh.Fixture\n-/\n"] {
    module_root.write(source)
    let modules = inventory.lean_of(root, files)?
    let reachable = inventory.reachable_lean_modules(modules)?
    assert reachable == set.from(["Xsh"]), source
    assert "unreachable from Xsh" in closed_outcome(text_plan, obligations, modules, reachable), source
  }
  module_root.write("/- ignored -/\nimport Xsh.Fixture -- active\n")
  let modules = inventory.lean_of(root, files)?
  let reachable = inventory.reachable_lean_modules(modules)?
  assert reachable == set.from(["Xsh", "Xsh.Fixture"])
  assert inventory.validate_obligation_entries(text_plan, obligations, set.from([]), modules, reachable, set.from([]))?.len() == 77
}

test test_obligation_rows_must_match_the_plan { |ctx|
  let root = repository(ctx)?
  let text_plan = plan(root)?
  let obligations = planned_obligations(root)?
  let rows = [encoded(row)? for row in items(obligations, [])]
  let empty = inventory.Lean(root:, modules: {}, declarations: {})
  let shorter = json.decode("[" + rows[..-1].join(",") + "]")?
  assert "plan obligation entries differ" in closed_outcome(text_plan, shorter, empty, set.from([]))
  let repeated = appended(obligations, [], rows[0])?
  assert "duplicate obligation id" in closed_outcome(text_plan, repeated, empty, set.from([]))
}

# ---------------------------------------------------------------------------------------------------------
# Owner extraction from Rust sources.

test test_constructor_add_remove_and_rename_drift { |ctx|
  let source = fixture(ctx, "arena.rs")?.read_text()?
  let inventoried = inventory.extract_enum(inventory.rust_file(source)?, "ArenaExprTag")?
  assert inventoried == ["Null", "BoolFalse", "Call"]
  assert inventory.extract_enum(inventory.rust_file(source)?, "Type")? == [
    "Any",
    "List(tokens:[\"Box\",\"<\",\"Type\",\">\"])",
    "Result{ok:tokens:[\"Box\",\"<\",\"Type\",\">\"],error:tokens:[\"Box\",\"<\",\"Type\",\">\"]}",
  ]
  for changed in [source.replace("    Call,\n", with: "    Call,\n    Retry,\n"), source.replace("    BoolFalse,\n", with: ""), source.replace("    Call,\n", with: "    Invoke,\n")] {
    let live = inventory.extract_enum(inventory.rust_file(changed)?, "ArenaExprTag")?
    assert outcome(inventory.compare_owner_items("syntax.arena.expr", inventoried, live)) != "<accepted>"
  }
}

test test_enum_payload_schema_drift { |ctx|
  let source = fixture(ctx, "arena.rs")?.read_text()?
  let inventoried = inventory.extract_enum(inventory.rust_file(source)?, "Type")?
  let live = inventory.extract_enum(inventory.rust_file(source.replace("error: Box<Type>", with: "error: Vec<Type>"))?, "Type")?
  assert outcome(inventory.compare_owner_items("types.fixture", inventoried, live)) != "<accepted>"
}

test test_enum_body_search_stops_at_declaration_end {
  for source in ["enum Target; enum Other { A }", "mod outer { enum Target } enum Other { A }"] {
    let message = outcome(inventory.extract_enum(inventory.rust_file(source)?, "Target"))
    assert "unsupported enum declaration for Target" in message, message
  }
}

test test_token_fingerprint_preserves_boundaries_in_payloads_and_bodies {
  let left = ["ab", "c"]
  let right = ["a", "bc"]
  assert left.join("") == right.join("")
  assert inventory.token_fingerprint(left) != inventory.token_fingerprint(right)
  let left_schema = inventory.extract_enum(inventory.rust_file("enum Payload { Item(payload!(ab c)) }")?, "Payload")?
  let right_schema = inventory.extract_enum(inventory.rust_file("enum Payload { Item(payload!(a bc)) }")?, "Payload")?
  assert left_schema != right_schema
  assert "owner drift in types.fixture" in outcome(inventory.compare_owner_items("types.fixture", left_schema, right_schema))
  let left_body = inventory.function_body(inventory.rust_file("fn body() { macro_rules! m { (ab c) => {}; } }")?, "body")?
  let right_body = inventory.function_body(inventory.rust_file("fn body() { macro_rules! m { (a bc) => {}; } }")?, "body")?
  assert left_body != right_body
  assert "owner drift in body.fixture" in outcome(inventory.compare_owner_items("body.fixture", [left_body], [right_body]))
}

test test_lowered_value_codec_routes { |ctx|
  let root = repository(ctx)?
  let source = fp"{root}/src/runtime/eval.rs".read_text()?
  let schema_file = rust(root, "src/runtime/eval/indexed/full.rs")?
  let schema = inventory.parse_lowered_value_schema(schema_file)?
  let changed = source.replace("    ResultErr(Box<Value>),", with: "    ResultErr(Box<Value>),\n    Unrouted,")
  assert changed != source
  let unrouted = inventory.extract_enum(inventory.rust_file(changed)?, "LoweredValue")?
  assert "codec routes differ" in outcome(inventory.reconcile_lowered_value_routes(unrouted, schema))
  let variants = inventory.extract_enum(inventory.rust_file(source)?, "LoweredValue")?
  assert "duplicate LoweredValue codec routes" in outcome(inventory.reconcile_lowered_value_routes(variants, [@schema, schema[0]]))
}

test test_set_custom_codec_requires_one_encode_decode_and_verify_route { |ctx|
  let source = fp"{repository(ctx)?}/src/runtime/eval/indexed/full.rs".read_text()?
  let verify = "            verify { decode_set_payload(decoder, &mut payload)?; }"
  let missing = source.replace(verify + "\n", with: "")
  assert missing != source
  assert "requires exactly one encode, decode, and verify" in outcome(inventory.parse_lowered_value_schema(inventory.rust_file(missing)?))
  let duplicate = source.replace(verify, with: verify + "\n" + verify)
  assert duplicate != source
  assert "duplicate custom lowered value procedure verify" in outcome(inventory.parse_lowered_value_schema(inventory.rust_file(duplicate)?))
}

test test_function_lookup_finds_one_method_across_multiple_impl_blocks {
  let source = "impl Pool { fn export(&self) {} } impl Pool { fn verify(&self) { check(); } }"
  assert inventory.function_tokens(inventory.rust_file(source)?, "verify", impl_name: "Pool")? == ["{", "check", "(", ")", ";", "}"]
  let duplicate = inventory.rust_file(source + " impl Pool { fn verify(&self) {} }")?
  assert "expected one verify function in Pool, found 2" in outcome(inventory.function_tokens(duplicate, "verify", impl_name: "Pool"))
}

test test_type_tag_payload_buckets_reject_omitted_and_duplicate_routes { |ctx|
  let source = fp"{repository(ctx)?}/src/runtime/eval/indexed/semantic.rs".read_text()?
  let original = inventory.parse_indexed_type_pool_schema(inventory.rust_file(source)?)?
  let old = "Self::List | Self::Stream | Self::Optional | Self::Set"
  let omitted = source.replace(old, with: "Self::List | Self::Stream | Self::Optional")
  assert omitted != source
  let changed = inventory.parse_indexed_type_pool_schema(inventory.rust_file(omitted)?)?
  assert "owner drift in types.indexed_pool_schema" in outcome(inventory.compare_owner_items("types.indexed_pool_schema", original, changed))
  let duplicated = source.replace(old, with: old + " | Self::Set")
  assert duplicated != source
  assert "duplicate TypeTag::has_one_type" in outcome(inventory.parse_indexed_type_pool_schema(inventory.rust_file(duplicated)?))
}

test test_runtime_value_literal_validation_and_operation_owners_are_live { |ctx|
  let root = repository(ctx)?
  let recorded = recorded_coverage(root)?
  let cases = [
    ["src/runtime/value.rs", "Value", "RunError(Box<RunError>)", "RunError(Arc<RunError>)", "runtime.value"],
    ["src/runtime/value.rs", "ResultValue", "Err(Box<Value>)", "Err(Box<RuntimeError>)", "runtime.result_value"],
    ["src/sema/constants.rs", "LiteralConstant", "Float(u64)", "Float(f64)", "constants.literal"],
    ["src/sema/validated.rs", "Validation", "Range(IntRange)", "Range(i64)", "types.validation"],
    ["crates/xsh-registry/src/runtime_op.rs", "RuntimeOp", "FsTempDirIn", "FsTempDirOut", "types.runtime_op"],
  ]
  for row in cases {
    let source = fp"{root}/{row[0]}".read_text()?
    let changed = source.replace(row[2], with: row[3])
    assert changed != source, row[4]
    let live = inventory.extract_enum(inventory.rust_file(changed)?, row[1])?
    let message = outcome(inventory.compare_owner_items(row[4], get(recorded, ["core_inventory", row[4], "items"]), live))
    assert f"owner drift in {row[4]}" in message, message
  }
}

test test_callable_and_stream_rules_detect_contract_drift { |ctx|
  let root = repository(ctx)?
  let callable = fp"{root}/src/sema/types.rs".read_text()?
  let changed_callable = replace_first(callable, "defaulted: false", "defaulted: true")
  assert changed_callable != callable
  assert "owner drift in types.callable_contract" in outcome(inventory.compare_owner_items("types.callable_contract",
    inventory.parse_callable_contract(inventory.rust_file(callable)?)?, inventory.parse_callable_contract(inventory.rust_file(changed_callable)?)?))

  let parameters = fp"{root}/crates/xsh-registry/src/stream_parameters.rs".read_text()?
  let changed_stream = replace_first(parameters, "\"map\"\n            | \"where\"", "\"where\"")
  assert changed_stream != parameters
  assert "owner drift in stream.parameters" in outcome(inventory.compare_owner_items("stream.parameters",
    inventory.parse_stream_parameters(inventory.rust_file(parameters)?)?, inventory.parse_stream_parameters(inventory.rust_file(changed_stream)?)?))

  let encoding = fp"{root}/src/runtime/eval/indexed/semantic.rs".read_text()?
  let changed_encoding = encoding.replace("const PARAM_REST: u32 = 1 << 1;", with: "const PARAM_REST: u32 = 1 << 2;")
  assert changed_encoding != encoding
  assert "owner drift in types.callable_encoding" in outcome(inventory.compare_owner_items("types.callable_encoding",
    inventory.parse_callable_encoding(inventory.rust_file(encoding)?)?, inventory.parse_callable_encoding(inventory.rust_file(changed_encoding)?)?))
}

test test_indexed_ids_and_locations_detect_representation_drift { |ctx|
  let root = repository(ctx)?
  let ids = fp"{root}/src/runtime/eval/indexed.rs".read_text()?
  let changed_ids = ids.replace("const IR_NONE: u32 = u32::MAX;", with: "const IR_NONE: u32 = 0;")
  assert changed_ids != ids
  assert "owner drift in ir.indexed_ids" in outcome(inventory.compare_owner_items("ir.indexed_ids",
    inventory.parse_indexed_id_layout(inventory.rust_file(ids)?)?, inventory.parse_indexed_id_layout(inventory.rust_file(changed_ids)?)?))

  let locations = fp"{root}/src/source.rs".read_text()?
  let end = "pub const fn end(self) -> usize {\n        self.start as usize + self.len as usize"
  let changed_span = locations.replace(end, with: end + " + 1")
  assert changed_span != locations
  assert "owner drift in source.locations" in outcome(inventory.compare_owner_items("source.locations",
    inventory.parse_source_location_layout(inventory.rust_file(locations)?)?, inventory.parse_source_location_layout(inventory.rust_file(changed_span)?)?))
}

test test_lowered_set_payload_is_derived_from_live_enum { |ctx|
  let root = repository(ctx)?
  let recorded = recorded_coverage(root)?
  let source = fp"{root}/src/runtime/eval.rs".read_text()?
  let changed = source.replace("Set(Arc<BTreeSet<MapKey>>)", with: "Set(Arc<Vec<MapKey>>)")
  assert changed != source
  let changed_enum = inventory.extract_enum(inventory.rust_file(changed)?, "LoweredValue")?
  let changed_schema = inventory.reconcile_lowered_value_routes(changed_enum, inventory.parse_lowered_value_schema(rust(root, "src/runtime/eval/indexed/full.rs")?)?)?
  assert ![item for item in changed_schema if item.starts_with("Set=19|custom:tokens:[\"Arc\",\"<\",\"Vec\"")].is_empty()
  assert "ir.lowered_value" in outcome(inventory.compare_owner_items("ir.lowered_value", get(recorded, ["core_inventory", "ir.lowered_value", "items"]), changed_enum))
  assert "ir.values" in outcome(inventory.compare_owner_items("ir.values", get(recorded, ["core_inventory", "ir.values", "items"]), changed_schema))
}

test test_named_raw_instruction_schema_rows_parse { |ctx|
  let rows = inventory.parse_instruction_schema(inventory.rust_file(fixture(ctx, "instruction_schema.rs")?.read_text()?)?)?
  assert rows == [
    "ValueEmpty=0|BuildValueRow:ValueView:Value|Empty()|tokens:[\"0\"]|Operands|FrameApply",
    "ValuePair=1|BuildValueRow:ValueView:Value|Pair(left:tokens:[\"BuildExprId\"],right:tokens:[\"Option\",\"<\",\"BuildExprId\",\">\"])"
      + "|tokens:[\"EFFECT_HOST\",\"|\",\"EFFECT_TRACE\"]|Scheduled|FrameControl:EagerAtom",
  ]
}

test test_builtin_type_name_table_is_inventoried { |ctx|
  let names = inventory.parse_builtin_type_names(inventory.rust_file(fixture(ctx, "builtin_type_names.rs")?.read_text()?)?)?
  assert names == ["Any:\"Any\"", "UInt:\"UInt\""]
}

# ---------------------------------------------------------------------------------------------------------
# Implementation proofs.

proc proofs_outcome(root: Path, proofs: Any, obligations: Any, modules: inventory.Lean) [fs, error] -> Str {
  outcome(inventory.validate_implementation_proofs(root, proofs, obligations, modules))
}

test test_implementation_proofs_match_live_sources_and_pins { |ctx|
  let root = repository(ctx)?
  let recorded = recorded_coverage(root)?
  let proofs = get(recorded, ["implementation_proofs"])
  let obligations = get(recorded, ["universal_theorems"])
  let modules = lean(root)?
  assert inventory.validate_implementation_proofs(root, proofs, obligations, modules)? == ["impl.arith.checked_int_binary", "impl.duration.checked_duration_binary"]
  let scalars = [encoded(item)? for item in items(proofs, [0, "proof_sources"]) if text(item, ["path"]) != "formal/Xsh/Values/Scalars.lean"]
  let cases = [
    [with_value(proofs, [0, "proof_sources"], "[" + scalars.join(",") + "]")?, "proof sources differ"],
    [with_value(proofs, [0, "reproduction", 1, "command"], "[\".work/bin/lean-slot\",\"dev/verify/aeneas/check.sh\"]")?, "disposable .work tree"],
    [with_value(proofs, [0, "sources", 0, "sha256"], quoted("0000000000000000000000000000000000000000000000000000000000000000")?)?, "src/arith.rs changed"],
    [with_value(proofs, [1, "translation", "sha256"], quoted("0000000000000000000000000000000000000000000000000000000000000000")?)?, "XshArithSlice.lean changed"],
    [with_value(proofs, [0, "toolchain", "charon"], "\"0.1.316 (0000000)\"")?, "does not pin"],
    [with_value(proofs, [0, "toolchain", "extraction_rust"], "\"nightly-2026-11-09\"")?, "does not pin"],
    [with_value(proofs, [0, "toolchain", "lean"], "\"4.36.0\"")?, "is not leanprover/lean4:v4.36.0"],
    [with_value(proofs, [0, "toolchain", "mathlib"], quoted("0000000000000000000000000000000000000000")?)?, "manifest pins mathlib"],
    [with_value(proofs, [0, "toolchain", "aeneas_library_repository"], "\"https://github.com/AeneasVerif/aeneas.git\"")?, "does not require aeneas"],
    [with_value(proofs, [0, "toolchain", "aeneas_library"], "\"5a392f4b80a4d0d05abc240eb2a7fa70622a9a35\"")?, "manifest pins aeneas"],
    [with_value(proofs, [0, "copies", 0, "declaration"], "\"pub enum UnaryOp {\"")?, "is not the verbatim"],
    [with_value(proofs, [0, "obligation"], "\"BASE-NUM\"")?, "must name a planned obligation"],
    [with_value(proofs, [0, "proof", "negative_controls"], "[\"XshImpl.Controls.absent_control\"]")?, "names no theorem"],
    [with_value(proofs, [0, "proof", "theorem"], "\"XshImpl.Arith.absent_refinement\"")?, "names no theorem"],
    [with_value(proofs, [0, "proof", "specification"], "[\"XshImpl.Arith.decode\"]")?, "is not a formal definition"],
    [with_value(proofs, [0, "translation", "definition"], "\"xsh_arith_slice.arith.absent\"")?, "translation does not define"],
    [with_value(proofs, [0, "evidence_class"], "\"SPEC_PROVED\"")?, "must use EXTRACTED_REFINEMENT"],
  ]
  for row in cases {
    let message = proofs_outcome(root, row[0], obligations, modules)
    assert row[1].require(Str)? in message, message
  }
  assert "stale implementation proof" in proofs_outcome(root, cases[2][0], obligations, modules)
  assert "Scalars.lean" in proofs_outcome(root, cases[0][0], obligations, modules)
  var stale = with_value(proofs, [0, "status"], "\"stale\"")?
  stale = with_value(stale, [0, "sources", 0, "sha256"], quoted("0000000000000000000000000000000000000000000000000000000000000000")?)?
  stale = with_value(stale, [0, "toolchain", "charon"], "\"unpinned\"")?
  assert inventory.validate_implementation_proofs(root, stale, obligations, modules)?.len() == 2
}

# A copy of the sources that the implementation proofs record, without Lake's build trees.
proc implementation_copy(root: Path, directory: Path) [fs, error] -> Result[Path] {
  for tree in ["formal", "dev/verify/aeneas"] {
    fp"{directory}/{tree}".parent().mkdir()
    let _ = fs.copy_tree(fp"{root}/{tree}", fp"{directory}/{tree}")?
  }
  for entry in fs.walk(fp"{directory}/dev/verify/aeneas", gitignore: false, stat: false, hidden: true)? {
    if entry.kind == "dir" and entry.name == ".lake" { entry.path.remove() }
  }
  for name in ["src/arith.rs", "src/duration.rs", "src/syntax/node.rs"] {
    fp"{directory}/{name}".parent().mkdir()
    let _ = fs.copy_file(fp"{root}/{name}", fp"{directory}/{name}")?
  }
  Ok(directory)
}

test test_changed_specifications_make_an_implementation_proof_stale { |ctx|
  let root = repository(ctx)?
  let recorded = recorded_coverage(root)?
  let proofs = get(recorded, ["implementation_proofs"])
  let obligations = get(recorded, ["universal_theorems"])
  let edits = [
    ["formal/Xsh/Core/Arith.lean", "  | .rem, a, b => a.tmod b", "  | .rem, a, b => a.emod b"],
    ["dev/verify/aeneas/lean/XshImpl/ArithSpec.lean", "  (intOp? op).map fun op => Xsh.Core.Arith.checked op left right", "  none"],
  ]
  for edit in edits {
    let copy = implementation_copy(root, fp"{test.temp_dir(ctx)?}/copy")?
    let modules = lean(copy)?
    assert inventory.validate_implementation_proofs(copy, proofs, obligations, modules)?.len() == 2
    let changed = fp"{copy}/{edit[0]}"
    let source = changed.read_text()?
    assert source.split(edit[1]).len() == 2, edit[0]
    changed.write(source.replace(edit[1], with: edit[2]))
    let message = proofs_outcome(copy, proofs, obligations, modules)
    assert message.starts_with("stale implementation proof ") and f"{edit[0]} changed" in message, message
  }
}
