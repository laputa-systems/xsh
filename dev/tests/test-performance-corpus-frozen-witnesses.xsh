use performance.corpus.frozen_witness_corpus as corpus
use performance.corpus.trees
use performance.corpus.tsv
use performance.corpus.typing.cohort_sites as cohort

# Native port of dev/performance/corpus/test_frozen_witnesses.py. The frozen
# tables come from Git at the checkpoint, so these tests run in a checkout that
# holds it. The command-line test runs frozen_witnesses.xsh with this test's xsh.

type Outcome = {code: Int, stderr: Str}

type Change = {site: Int, reason: Str}

# The checkout that holds this test: dev/tests/NAME.xsh is two levels below it.
proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  Ok(ctx.file.resolve()?.parent().parent().parent())
}

const CHECKPOINT_ABSENT = "the frozen checkpoint commit is not in this repository's history"

# The frozen tables are read from the checkpoint commit, which no branch of the
# public repository reaches; a clone without it cannot run these tests.
proc checkpoint_present(root: Path) [process, error] -> Result[Bool, Error] {
  let safe = f"safe.directory={root}"
  let object = f"{corpus.CHECKPOINT}^{{commit}}"
  let found = run.capture --text git -C $root -c $safe cat-file -e $object
  Ok(found.status.ok)
}

pure span(start: Int, end: Int) -> cohort.Span {
  cohort.Span(start:, end:)
}

# The site that the Python tests built: a private parameter of core/f.xsh.
pure site(site_id: Int, kind: cohort.SiteKind, owner: Str, reason: Str) -> corpus.Site {
  corpus.Site(
    site: site_id,
    project: cohort.Xsh,
    path: "core/f.xsh",
    line: 1,
    kind:,
    category: cohort.EligibleInternal,
    owner:,
    reason:,
    span: span(5, 8),
    owner_span: span(0, 16),
    edit_span: span(4, 8),
  )
}

pure refusal(outcome: Result[Unit, Error]) -> Str {
  if let Err(failure) = outcome {
    failure.message
  } else {
    ""
  }
}

pure classified_as(outcome: Result[corpus.Classified, Error], classification: corpus.Classification, witness_type: corpus.WitnessType) -> Bool {
  if let Ok(found) = outcome {
    found.classification == classification and found.witness_type == witness_type
  } else {
    false
  }
}

# The accepted retained rows, in site order.
pure accepted_rows(loaded: corpus.Corpus) -> List[List[Str]] {
  let ids = corpus.id_set([key.parse_int() ?? 0 for {key, value: _} in loaded.retained])
  [[f"{id}", loaded.retained[f"{id}"]] for id in corpus.sorted_ids(ids)]
}

pure without(rows: List[List[Str]], sites: List[Int]) -> List[List[Str]] {
  [row for row in rows if (row[0].parse_int() ?? -1) not in sites]
}

pure replaced(rows: List[List[Str]], change: Change) -> List[List[Str]] {
  [if row[0] == f"{change.site}" { [row[0], change.reason] } else { row } for row in rows]
}

# A table file of the retained rows, with its header.
proc write_table(path: Path, rows: List[List[Str]]) [fs, error] {
  path.write(tsv.render([["site", "reason"], @rows]))
}

# Runs the validate-retained-candidate command line of frozen_witnesses.xsh.
proc validate_with_cli(ctx: TestContext, root: Path, accepted: Path, candidate: Path) [process, env, fs, error] -> Result[Outcome, Error] {
  let script = fp"{root}/dev/performance/corpus/frozen_witnesses.xsh"
  let module_path = fp"{root}/dev"
  let result = env ({XSH_MODULE_PATH: module_path}) {
    run.capture --text --timeout=120s $ctx.xsh_bin $script -- --validate-retained-candidate $accepted $candidate
  }?
  Outcome(result.status.exit_code()?, result.stderr)
}

test test_frozen_table_ignores_inherited_git_overrides { |ctx|
  let root = repository(ctx)?
  guard checkpoint_present(root)? else {
    test.skip(CHECKPOINT_ABSENT)
    return
  }
  let expected = corpus.frozen_table(root, corpus.ELIGIBILITY_PATH)?
  let overrides: Map[Str] = {GIT_DIR: f"{ctx.temp_root}/missing-repository", GIT_CONFIG_COUNT: "invalid"}
  let observed = env (overrides) { corpus.frozen_table(root, corpus.ELIGIBILITY_PATH)? }?
  assert observed == expected
}

test test_candidate_revises_only_the_verified_host_link_context_reason { |ctx|
  let root = repository(ctx)?
  guard checkpoint_present(root)? else {
    test.skip(CHECKPOINT_ABSENT)
    return
  }
  let loaded = corpus.load_corpus(root)?
  let accepted = accepted_rows(loaded)
  let proc_sites = corpus.proc_contract_sites(loaded.sites, loaded.retained)
  let effect_sites = corpus.effect_clause_sites(loaded.sites, loaded.retained)
  let reason = "source meaning selector: context.Context supplies the nominal family for target-typed .Linux and .X86_64 variants in proc host_link_tools"
  let candidate = replaced(accepted, Change(site: 3209, reason:))
  corpus.validate_frozen_candidate_rows(accepted, candidate, proc_sites, effect_sites)
  let other_proc = [id for id in corpus.sorted_ids(proc_sites) if id != 3209]
  for change in [Change(3209, "guessed"), Change(site: other_proc[0], reason:)] {
    let invalid = replaced(accepted, change)
    assert "frozen retained row" in refusal(corpus.validate_frozen_candidate_rows(accepted, invalid, proc_sites, effect_sites))
  }
  let wrong_original = replaced(accepted, Change(3209, "guessed"))
  assert "frozen retained row" in refusal(corpus.validate_frozen_candidate_rows(wrong_original, candidate, proc_sites, effect_sites))
}

test test_host_link_context_selector_authenticates_the_source_annotation { |ctx|
  let source = "proc host_link_tools(ctx: context.Context) {}\n"
  let start = source.find("context.Context") ?? -1
  let selected = corpus.Site(
    site: 3209,
    project: cohort.Xsh,
    path: "dev/docker.xsh",
    line: 1,
    kind: cohort.ParameterType,
    category: cohort.EligibleInternal,
    owner: "proc host_link_tools parameter ctx",
    reason: corpus.PROC_PARAMETER_REASON,
    span: span(start, start + "context.Context".byte_len()),
    owner_span: span(0, source.byte_len()),
    edit_span: span(start - 2, start + "context.Context".byte_len()),
  )
  let root = ctx.temp_root
  fp"{root}/xsh/dev".mkdir()
  fp"{root}/laputa/dev".mkdir()
  fp"{root}/xsh/dev/docker.xsh".write(source)
  fp"{root}/laputa/dev/docker.xsh".write(source)
  fp"{root}/xsh/dev/other.xsh".write(source)
  assert corpus.host_link_context_selector_reason(root, selected)? == corpus.HOST_LINK_CONTEXT_REASON
  let changes = [
    {...selected, site: 3210},
    {...selected, kind: cohort.LocalType},
    {...selected, project: cohort.Laputa},
    {...selected, path: "dev/other.xsh"},
    {...selected, owner: "proc other parameter ctx"},
    {...selected, reason: "guessed"},
  ]
  for invalid in changes {
    let outcome = corpus.host_link_context_selector_reason(root, invalid)
    assert outcome is Err(_)
    assert "nominal context meaning selector" in (if let Err(failure) = outcome { failure.message } else { "" })
  }
  fp"{root}/xsh/dev/docker.xsh".write("proc host_link_tools(ctx: context.Options) {}\n")
  let changed = corpus.host_link_context_selector_reason(root, selected)
  assert "nominal context meaning selector" in (if let Err(failure) = changed { failure.message } else { "" })
}

test test_candidate_restores_only_the_whole_verified_wc_meaning_group { |ctx|
  let root = repository(ctx)?
  guard checkpoint_present(root)? else {
    test.skip(CHECKPOINT_ABSENT)
    return
  }
  let loaded = corpus.load_corpus(root)?
  let accepted = accepted_rows(loaded)
  let proc_sites = corpus.proc_contract_sites(loaded.sites, loaded.retained)
  let effect_sites = corpus.effect_clause_sites(loaded.sites, loaded.retained)
  let restored = [
    ["17", "source meaning selector: ByteCount UInt fields and return schema in pure byte_count"],
    ["20", "source meaning selector: ByteCount UInt fields and return schema in pure add_bytes"],
    ["79", "source meaning selector: Counts UInt fields and return schema in pure count_data"],
    ["82", "source meaning selector: Counts UInt fields and return schema in pure add_counts"],
  ]
  corpus.validate_frozen_candidate_rows(accepted, accepted + restored, proc_sites, effect_sites)
  assert "all four" in refusal(corpus.validate_frozen_candidate_rows(accepted, accepted + restored[..1], proc_sites, effect_sites))
  assert "meaning selector" in refusal(corpus.validate_frozen_candidate_rows(accepted, [@accepted, @restored[..3], ["82", "guessed"]], proc_sites, effect_sites))
  assert "outside" in refusal(corpus.validate_frozen_candidate_rows(accepted, [@accepted, @restored, ["22", "guessed"]], proc_sites, effect_sites))
}

test test_frozen_candidate_allows_zero_or_all_effects_and_rejects_other_cohorts { |ctx|
  let root = repository(ctx)?
  guard checkpoint_present(root)? else {
    test.skip(CHECKPOINT_ABSENT)
    return
  }
  let loaded = corpus.load_corpus(root)?
  let accepted = accepted_rows(loaded)
  let proc_sites = corpus.proc_contract_sites(loaded.sites, loaded.retained)
  let effect_sites = corpus.effect_clause_sites(loaded.sites, loaded.retained)
  let proc_ids = corpus.sorted_ids(proc_sites)
  let effect_ids = corpus.sorted_ids(effect_sites)
  let selected_proc = proc_ids[..2]
  let accepted_path = fp"{ctx.temp_root}/accepted.tsv"
  let candidate_path = fp"{ctx.temp_root}/candidate.tsv"

  write_table(accepted_path, accepted)
  write_table(candidate_path, without(accepted, selected_proc))
  assert validate_with_cli(ctx, root, accepted_path, candidate_path)?.code == 0
  write_table(candidate_path, without(accepted, selected_proc + effect_ids))
  assert validate_with_cli(ctx, root, accepted_path, candidate_path)?.code == 0

  write_table(candidate_path, without(accepted, [effect_ids[0]]))
  let partial = validate_with_cli(ctx, root, accepted_path, candidate_path)?
  assert partial.code != 0
  assert "zero or all 202" in partial.stderr

  let accepted_ids = [row[0].parse_int() ?? 0 for row in accepted] |> sort()
  write_table(candidate_path, [@accepted, [f"{accepted_ids[-1] + 1}", "foreign"]])
  assert validate_with_cli(ctx, root, accepted_path, candidate_path)?.code != 0

  let nonproc = [id for id in accepted_ids if id not in proc_ids and id not in effect_ids]
  write_table(candidate_path, without(accepted, [nonproc[0]]))
  assert "outside selected Proc and joint-effect" in validate_with_cli(ctx, root, accepted_path, candidate_path)?.stderr

  let changed_reason = [if row[0] == f"{nonproc[0]}" { [row[0], row[1] + " changed"] } else { row } for row in accepted]
  write_table(candidate_path, changed_reason)
  assert "changes a frozen retained row" in validate_with_cli(ctx, root, accepted_path, candidate_path)?.stderr

  write_table(accepted_path, changed_reason)
  write_table(candidate_path, accepted)
  assert "accepted table does not match the frozen retained cohort" in validate_with_cli(ctx, root, accepted_path, candidate_path)?.stderr
}

test test_frozen_tables_keep_the_accepted_denominators_and_effect_partition { |ctx|
  let root = repository(ctx)?
  guard checkpoint_present(root)? else {
    test.skip(CHECKPOINT_ABSENT)
    return
  }
  let loaded = corpus.load_corpus(root)?
  let retained_sites = [entry for entry in loaded.sites if f"{entry.site}" in loaded.retained]
  assert loaded.sites.len() == 9194
  assert loaded.eligibility.len() == 9194
  assert loaded.retained.len() == 1843
  assert [entry for entry in loaded.sites if entry.category == .EligibleLocal].len() == 693
  assert [entry for entry in loaded.sites if entry.category == .EligibleInternal].len() == 2190
  assert [entry for entry in retained_sites if entry.kind == .EffectList].len() == 202
  assert loaded.individual_effect_ids.len() == 142
  assert loaded.effect_facts.len() == 60
  var expected = 0
  for entry in corpus.EXPECTED_COUNTS {
    expected += entry.count
  }
  assert expected == loaded.retained.len()
}

test test_classifications_keep_source_observations_separate_from_causes {
  let parameter = site(1, cohort.ParameterType, "proc f parameter x", corpus.PROC_PARAMETER_REASON)
  assert classified_as(corpus.classification(parameter, b"Str", b"proc f(x: Str) {}"), corpus.ProcParameterContract, corpus.DeclarationRecheck)
  let effect = site(1, cohort.EffectList, "proc f effects", corpus.EFFECT_REASON)
  assert classified_as(corpus.classification(effect, b"[io]", b"proc f() [io] {}"), corpus.EffectJointProofPending, corpus.AllEffectsJoint)
  let diagnostic = site(1, cohort.ParameterType, "pure f parameter x", "joint check check.infer-return in pure f; restore declaration group")
  assert classified_as(corpus.classification(diagnostic, b"Str", b"pure f(x: Str) -> Str {}"), corpus.HistoricalDiagnosticOnlyPending, corpus.DeclarationGroupRecheck)
}

test test_map_selector_class_requires_the_literal_source_shape {
  let candidate = site(1, cohort.LocalType, "var labels", "")
  assert classified_as(corpus.classification(candidate, b"Map[Str]", b"var labels: Map[Str] = {}"), corpus.EmptyMapRecordSelection, corpus.SourceMeaningControl)
  let explicit_key = site(1, cohort.LocalType, "var snippets", "")
  assert classified_as(corpus.classification(explicit_key, b"Map[Str, Snippet]", b"var snippets: Map[Str, Snippet] = {}"), corpus.EmptyMapRecordSelection, corpus.SourceMeaningControl)
  assert corpus.classification(candidate, b"Map[Str]", b"var labels: Map[Str] = Map[Str]()") is Err(_)
  let pending = {...candidate, reason: "joint check check.local-inference in var labels"}
  assert classified_as(corpus.classification(pending, b"Map[Str]", b"var labels: Map[Str] = {x: \"x\"}"), corpus.HistoricalDiagnosticOnlyPending, corpus.DeclarationGroupRecheck)
}

test test_nonempty_map_selector_requires_a_map_literal {
  let candidate = site(3598, cohort.LocalType, "const fence_labels", "")
  assert classified_as(corpus.classification(candidate, b"Map[Str]", b"const fence_labels: Map[Str] = {xsh: \"xsh\"}"), corpus.MapLiteralSelection, corpus.SourceMeaningControl)
  assert corpus.classification(candidate, b"Map[Str]", b"const fence_labels: Map[Str] = {}") is Err(_)
}

test test_interpolation_source_fact_does_not_assign_a_concrete_type_cause {
  let input_site = site(2850, cohort.ParameterType, "pure f parameter x", "")
  assert classified_as(
    corpus.classification(input_site, b"Str", b"proc f(field: Str) { print f\"{field}\"; read meminfo.value }"),
    corpus.InterpolationContractPending,
    corpus.SourceObservationContractRecheck,
  )
}

test test_nominal_and_membership_probe_pairs_only_erase_the_target_annotation { |ctx|
  let root = fp"{repository(ctx)?}/dev/performance/corpus/witnesses"
  let pairs = [
    ["constructor-unique.annotated.xsh", "constructor-unique.erased.xsh", " -> ProbeError"],
    ["constructor-shared-invalid.annotated.xsh", "constructor-shared-invalid.erased.xsh", " -> FirstError"],
    ["membership-element.annotated.xsh", "membership-element.erased.xsh", ": DependencyKind"],
    ["membership-element.annotated.xsh", "membership-list.erased.xsh", ": List[DependencyKind]"],
  ]
  for pair in pairs {
    let annotated = fp"{root}/{pair[0]}".read_bytes()?
    let erased = fp"{root}/{pair[1]}".read_bytes()?
    let pieces = annotated.split(bytes.from_text(pair[2]))
    assert pieces.len() == 2
    assert bytes.concat(pieces) == erased
  }
}

test test_source_context_shapes_keep_the_seventeen_site_partition {
  assert corpus.SOURCE_CONTEXT_CLASSES.len() == 17
  for expected in corpus.EXPECTED_SOURCE_CONTEXT_SHAPES {
    var count = 0
    for {key: _, value: shape} in corpus.SOURCE_CONTEXT_CLASSES {
      count += 1 when shape == expected.shape
    }
    assert count == expected.sites
  }
  assert corpus.SOURCE_CONTEXT_CLASSES["973"] == .SingleVisibleVariantSpelling
  assert corpus.SOURCE_CONTEXT_CLASSES["3914"] == .SharedVariantSpelling
  assert corpus.SOURCE_CONTEXT_CLASSES["9111"] == .EnumMembershipOperands
  assert corpus.SOURCE_CONTEXT_CLASSES["9112"] == .EnumMembershipOperands
}

test test_historical_shape_totals_preserve_the_713_site_partition {
  var sites = 0
  var groups = 0
  for entry in corpus.EXPECTED_DIAGNOSTIC_SOURCE_SHAPES {
    sites += entry.sites
    groups += entry.groups
  }
  assert sites == 713
  assert groups == 388
}

type ShapeCase = {owner: Str, kinds: List[cohort.SiteKind], shape: corpus.SourceShape}

test test_diagnostic_source_shape_priority_is_reproducible {
  let cases = [
    ShapeCase("pure f() { for x in xs { yield x } }", [cohort.ParameterType, cohort.ReturnType], corpus.CoupledParameterReturn),
    ShapeCase("pure f() { if x == null { return Some(y) } }", [], corpus.MixedStrongCues),
    ShapeCase("pure f() { if x == null { return x } }", [], corpus.OptionalRowJoin),
    ShapeCase("pure f() { for x in xs { yield x } }", [], corpus.IterationCollection),
    ShapeCase("pure f() { {name: value} }", [], corpus.RecordVariantConstruction),
    ShapeCase("pure f() { match x { _ => y } }", [], corpus.VariantMatch),
    ShapeCase("pure f() { helper() }", [], corpus.TypedCallMethod),
    ShapeCase("pure f() { x + y }", [], corpus.OperatorMemberIndex),
    ShapeCase("pure f() { print f\"{x}\" }", [], corpus.FormatInterpolation),
    ShapeCase("var values = []", [cohort.LocalType], corpus.EmptyCollectionInitializer),
    ShapeCase("var enabled = true", [cohort.LocalType], corpus.OtherTypedInitializer),
  ]
  for entry in cases {
    let candidate = site(1, cohort.ParameterType, entry.owner.split("(")[0], "")
    let found = corpus.historical_source_shape(candidate, bytes.from_text(entry.owner), entry.kinds)?
    assert found == entry.shape
  }
}

test test_effect_spelling_candidates_are_not_resolved_edges { |ctx|
  let root = repository(ctx)?
  guard checkpoint_present(root)? else {
    test.skip(CHECKPOINT_ABSENT)
    return
  }
  let loaded = corpus.load_corpus(root)?
  let found = corpus.effect_spelling_candidate_components(loaded.sites, loaded.retained, loaded.effect_facts)?
  assert found.labels.len() == 202
  assert found.pairs.len() == 42
  let expected: Map[Int] = {"1": 157, "2": 4, "3": 1, "9": 1, "25": 1}
  assert found.sizes == expected
  var label_counts: Map[Int] = {}
  for {key: _, value: component} in found.labels {
    let name = corpus.effect_component_name(component)
    label_counts[name] = (label_counts.get(name) ?? 0) + 1
  }
  assert label_counts["lint-only-outgoing-spellings-unavailable"] == 119
  assert label_counts["source-fact-no-spelling-candidate"] == 38
  let component_sizes = [count for {key: name, value: count} in label_counts if name.starts_with("lexical-candidate-component:")] |> sort()
  assert component_sizes == [2, 2, 2, 2, 3, 9, 25]
}

test test_reduced_span_tracks_prior_accepted_deletions {
  let original = b"pure f(a: Int, b: Str)"
  let removed = span(8, 13)
  let at = original.find(b"Str") ?? -1
  let retained = {...site(1, cohort.ParameterType, "pure f parameter b", corpus.PROC_PARAMETER_REASON), span: span(at, at + 3), owner_span: span(0, original.len())}
  let reduced = corpus.erase_spans(original, [removed])?
  let removals: Map[List[cohort.Span]] = {}
  let mapped = corpus.reduced_site_bytes(retained, original, reduced, {...removals, "xsh\0core/f.xsh": [removed]})?
  assert reduced[mapped.start..mapped.end] == b"Str"
}

test test_overlapping_source_edits_fail_closed {
  assert corpus.erase_spans(b"abcdef", [span(1, 4), span(3, 5)]) is Err(_)
}

test test_source_paths_reject_traversal_and_symlinks { |ctx|
  let view_root = fp"{ctx.temp_root}/view"
  fp"{view_root}/xsh/core".mkdir()
  fp"{view_root}/xsh/core/f.xsh".write("pure f() {}\n")
  assert corpus.safe_source_file(view_root, cohort.Xsh, "core/f.xsh")? == fp"{view_root}/xsh/core/f.xsh"
  assert corpus.safe_source_file(view_root, cohort.Xsh, "../outside.xsh") is Err(_)
  fp"{view_root}/xsh/linked".symlink(to: fp"{view_root}/xsh/core")
  assert corpus.safe_source_file(view_root, cohort.Xsh, "linked/f.xsh") is Err(_)
}

test test_lockstep_source_view_mutation_breaks_both_baseline_digests { |ctx|
  var roots = []
  var expected: List[trees.ViewDigest] = []
  for name in ["original", "reduced-1040"] {
    let root = fp"{ctx.temp_root}/{name}"
    fp"{root}/xsh".mkdir()
    fp"{root}/laputa".mkdir()
    fp"{root}/xsh/core.xsh".write(b"pure f() {}\n")
    fp"{root}/laputa/plan.xsh".write(b"pure plan() {}\n")
    let digest = corpus.source_view_digest(root)?
    corpus.verify_view_digest(root, digest)
    roots += [root]
    expected += [digest]
  }
  for root in roots {
    fp"{root}/xsh/core.xsh".write(b"pure changed() {}\n")
  }
  for index in range(roots.len()) {
    assert corpus.verify_view_digest(roots[index], expected[index]) is Err(_)
  }
}
