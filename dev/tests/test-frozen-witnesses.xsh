use performance.corpus.compare_tree
use performance.corpus.frozen_witnesses as corpus
use performance.corpus.typing.view_digest

# The checkout this test file belongs to.
proc repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  ctx.file.resolve()?.parent().parent().parent()
}

# A retained site of `core/f.xsh` with fixed spans, as the Python tests built.
pure site(
  site_id: Int = 1,
  kind: Str = "parameter-type",
  owner: Str = "pure f parameter x",
  reason: Str = "",
) -> corpus.Site {
  corpus.Site(
    site: site_id,
    project: "xsh",
    path: "core/f.xsh",
    line: 1,
    kind:,
    category: "eligible-internal",
    owner:,
    reason:,
    span: corpus.Span(start: 5, end: 8),
    owner_span: corpus.Span(start: 0, end: 16),
    edit_span: corpus.Span(start: 4, end: 8),
  )
}

# Asserts that `result` failed with a message that contains `fragment`.
proc fails_with(result: Result[Any, Error], fragment: Str) [error] {
  match result {
    Ok(_) => test.fail(f"expected a failure naming {fragment}")?
    Err(failure) => assert fragment in failure.message, failure.message
  }
}

type Cohorts = {accepted: List[List[Str]], proc_sites: Set[Int], effect_sites: Set[Int]}

# The accepted rows in site order, and the retained Proc and effect sites.
pure cohorts(loaded: corpus.Corpus) -> Cohorts {
  let retained = [entry for entry in loaded.sites if entry.site in loaded.retained]
  Cohorts(
    accepted: [
      [f"{entry.site}", entry.reason]
      for entry in retained
    ],
    proc_sites: set.from(
      [
        entry.site
        for entry in retained
        if entry.reason in [corpus.PROC_PARAMETER_REASON, corpus.PROC_RETURN_REASON]
      ],
    ),
    effect_sites: set.from(
      [
        entry.site
        for entry in retained
        if entry.kind == "effect-list" and entry.reason == corpus.EFFECT_REASON
      ],
    ),
  )
}

# `rows` with the reason of `site_id` replaced.
pure with_reason(rows: List[List[Str]], site_id: Str, reason: Str) -> List[List[Str]] {
  [if row[0] == site_id { [row[0], reason] } else { row } for row in rows]
}

pure classified(found: Result[corpus.Classification, Error]) -> Str {
  match found {
    Ok(value) => f"{value.kind} {value.witness_type}"
    Err(failure) => f"error: {failure.message}"
  }
}

pure table(rows: List[List[Str]]) -> Str {
  let lines = [row.join("\t") + "\n" for row in [["site", "reason"], @rows]]
  lines.join("")
}

type Outcome = {code: Int, stderr: Str}

# Runs the validator on candidate and accepted tables written to `scratch`.
proc validate(
  ctx: TestContext,
  script: Path,
  scratch: Path,
  candidate_rows: List[List[Str]],
  accepted_rows: List[List[Str]],
) [fs, process, error] -> Result[Outcome, Error] {
  let accepted_path = fp"{scratch}/accepted.tsv"
  let candidate_path = fp"{scratch}/candidate.tsv"
  accepted_path.write(table(accepted_rows))
  candidate_path.write(table(candidate_rows))
  let result = run.capture --text --timeout=60s $ctx.xsh_bin $script -- --validate-retained-candidate $accepted_path \
    $candidate_path
  Outcome(result.status.shell_code()?, result.stderr)
}

test test_frozen_table_ignores_inherited_git_overrides { |ctx|
  let root = repository(ctx)?
  let expected = corpus.frozen_table(root, corpus.ELIGIBILITY_PATH)?
  let missing = fp"{ctx.temp_root}/missing-repository".display()
  let found = env ({GIT_DIR: missing, GIT_CONFIG_COUNT: "invalid"}) {
    corpus.frozen_table(root, corpus.ELIGIBILITY_PATH)?
  }?
  assert found == expected
}

test test_candidate_revises_only_the_verified_host_link_context_reason { |ctx|
  let cohort = cohorts(corpus.load_corpus(repository(ctx)?)?)
  let candidate = with_reason(cohort.accepted, "3209", corpus.HOST_LINK_CONTEXT_REASON)
  corpus.validate_frozen_candidate_rows(cohort.accepted, candidate, cohort.proc_sites, cohort.effect_sites)
  let other_proc = (cohort.proc_sites - set.from([3209])).to_list()[0]
  for changed in [["3209", "guessed"], [f"{other_proc}", corpus.HOST_LINK_CONTEXT_REASON]] {
    let invalid = with_reason(cohort.accepted, changed[0], changed[1])
    fails_with(
      corpus.validate_frozen_candidate_rows(cohort.accepted, invalid, cohort.proc_sites, cohort.effect_sites),
      "frozen retained row",
    )
  }

  let wrong_original = with_reason(cohort.accepted, "3209", "guessed")
  fails_with(
    corpus.validate_frozen_candidate_rows(wrong_original, candidate, cohort.proc_sites, cohort.effect_sites),
    "frozen retained row",
  )
}

test test_host_link_context_selector_authenticates_the_source_annotation { |ctx|
  let source = b"proc host_link_tools(ctx: context.Context) {}\n"
  let start = source.find(b"context.Context") ?? 0
  let selected = corpus.Site(
    site: 3209,
    project: "xsh",
    path: "dev/docker.xsh",
    line: 1,
    kind: "parameter-type",
    category: "eligible-internal",
    owner: "proc host_link_tools parameter ctx",
    reason: corpus.PROC_PARAMETER_REASON,
    span: corpus.Span(start:, end: start + 15),
    owner_span: corpus.Span(start: 0, end: source.len()),
    edit_span: corpus.Span(start: start - 2, end: start + 15),
  )
  let root = test.temp_dir(ctx, name: "nominal-context")?
  fp"{root}/xsh/dev".mkdir()
  fp"{root}/laputa/dev".mkdir()
  fp"{root}/xsh/dev/docker.xsh".write(source)
  fp"{root}/laputa/dev/docker.xsh".write(source)
  fp"{root}/xsh/dev/other.xsh".write(source)
  assert corpus.host_link_context_selector_reason(root.display(), selected)? == corpus.HOST_LINK_CONTEXT_REASON
  let changes = [
    {...selected, site: 3210},
    {...selected, kind: "local-type"},
    {...selected, project: "laputa"},
    {...selected, path: "dev/other.xsh"},
    {...selected, owner: "proc other parameter ctx"},
    {...selected, reason: "guessed"},
  ]
  for invalid in changes {
    fails_with(corpus.host_link_context_selector_reason(root.display(), invalid), "nominal context meaning selector")
  }

  fp"{root}/xsh/dev/docker.xsh".write(b"proc host_link_tools(ctx: context.Options) {}\n")
  fails_with(corpus.host_link_context_selector_reason(root.display(), selected), "nominal context meaning selector")
}

test test_candidate_restores_only_the_whole_verified_wc_meaning_group { |ctx|
  let cohort = cohorts(corpus.load_corpus(repository(ctx)?)?)
  let restored = [
    ["17", "source meaning selector: ByteCount UInt fields and return schema in pure byte_count"],
    ["20", "source meaning selector: ByteCount UInt fields and return schema in pure add_bytes"],
    ["79", "source meaning selector: Counts UInt fields and return schema in pure count_data"],
    ["82", "source meaning selector: Counts UInt fields and return schema in pure add_counts"],
  ]
  let accepted = cohort.accepted
  corpus.validate_frozen_candidate_rows(accepted, accepted + restored, cohort.proc_sites, cohort.effect_sites)
  fails_with(
    corpus.validate_frozen_candidate_rows(accepted, accepted + restored[..1], cohort.proc_sites, cohort.effect_sites),
    "all four",
  )
  fails_with(
    corpus.validate_frozen_candidate_rows(
      accepted,
      [@accepted, @restored[..-1], ["82", "guessed"]],
      cohort.proc_sites,
      cohort.effect_sites,
    ),
    "meaning selector",
  )
  fails_with(
    corpus.validate_frozen_candidate_rows(
      accepted,
      [@accepted, @restored, ["22", "guessed"]],
      cohort.proc_sites,
      cohort.effect_sites,
    ),
    "outside",
  )
}

test test_frozen_candidate_allows_zero_or_all_effects_and_rejects_other_cohorts { |ctx|
  let root = repository(ctx)?
  let loaded = corpus.load_corpus(root)?
  let cohort = cohorts(loaded)
  let accepted = cohort.accepted
  let proc_ids = cohort.proc_sites.to_list()
  let selected_proc = set.from([f"{proc_ids[0]}", f"{proc_ids[1]}"])
  let effect_ids = set.from([f"{site_id}" for site_id in cohort.effect_sites])
  let scratch = test.temp_dir(ctx, name: "frozen-candidate")?
  let script = fp"{root}/dev/performance/corpus/frozen_witnesses.xsh"
  let zero_effects = [row for row in accepted if row[0] not in selected_proc]
  let all_effects = [row for row in accepted if row[0] not in selected_proc and row[0] not in effect_ids]
  let zero = validate(ctx, script, scratch, zero_effects, accepted)?
  assert zero.code == 0, zero.stderr
  let all = validate(ctx, script, scratch, all_effects, accepted)?
  assert all.code == 0, all.stderr

  let first_effect = cohort.effect_sites.to_list()[0]
  let partial = validate(ctx, script, scratch, [row for row in accepted if row[0] != f"{first_effect}"], accepted)?
  assert partial.code == 1
  assert "zero or all 202" in partial.stderr, partial.stderr

  let accepted_sites = loaded.retained.keys()
  let foreign = validate(ctx, script, scratch, [@accepted, [f"{accepted_sites[-1] + 1}", "foreign"]], accepted)?
  assert foreign.code == 1

  let other_sites = loaded.retained.keys().to_set() - cohort.proc_sites - cohort.effect_sites
  let nonproc = f"{other_sites.to_list()[0]}"
  let missing = validate(ctx, script, scratch, [row for row in accepted if row[0] != nonproc], accepted)?
  assert "outside selected Proc and joint-effect" in missing.stderr, missing.stderr

  let changed = with_reason(accepted, nonproc, "changed")
  let changed_reason = validate(ctx, script, scratch, changed, accepted)?
  assert "changes a frozen retained row" in changed_reason.stderr, changed_reason.stderr

  let wrong_accepted = validate(ctx, script, scratch, accepted, changed)?
  assert "accepted table does not match the frozen retained cohort" in wrong_accepted.stderr, wrong_accepted.stderr
}

test test_frozen_tables_keep_the_accepted_denominators_and_effect_partition { |ctx|
  let loaded = corpus.load_corpus(repository(ctx)?)?
  let retained_sites = [entry for entry in loaded.sites if entry.site in loaded.retained]
  assert loaded.sites.len() == 9194
  assert loaded.eligibility.len() == 9194
  assert loaded.retained.len() == 1843
  assert (loaded.sites |> where .category == "eligible-local" |> count()) == 693
  assert (loaded.sites |> where .category == "eligible-internal" |> count()) == 2190
  assert (retained_sites |> where .kind == "effect-list" |> count()) == 202
  assert loaded.individual_effect_ids.len() == 142
  assert loaded.effect_facts.len() == 60
  assert (corpus.EXPECTED_COUNTS.values() |> sum) == loaded.retained.len()
}

test test_classifications_keep_source_observations_separate_from_causes {
  let parameter = site(owner: "proc f parameter x", reason: corpus.PROC_PARAMETER_REASON)
  assert classified(corpus.classification(parameter, b"Str", b"proc f(x: Str) {}")) == "proc-parameter-contract declaration-recheck"
  let effect = site(kind: "effect-list", owner: "proc f effects", reason: corpus.EFFECT_REASON)
  assert classified(corpus.classification(effect, b"[io]", b"proc f() [io] {}")) == "effect-joint-proof-pending all-202-effects-joint"
  let diagnostic = site(reason: "joint check check.infer-return in pure f; restore declaration group")
  assert classified(corpus.classification(diagnostic, b"Str", b"pure f(x: Str) -> Str {}")) == "historical-diagnostic-only-pending declaration-group-recheck"
}

test test_map_selector_class_requires_the_literal_source_shape {
  let selection = "empty-map-record-selection one-site-source-meaning-control"
  let candidate = site(kind: "local-type", owner: "var labels")
  assert classified(corpus.classification(candidate, b"Map[Str]", b"var labels: Map[Str] = {}")) == selection
  let explicit_key = site(kind: "local-type", owner: "var snippets")
  assert classified(corpus.classification(explicit_key, b"Map[Str, Snippet]", b"var snippets: Map[Str, Snippet] = {}")) == selection
  assert classified(corpus.classification(candidate, b"Map[Str]", b"var labels: Map[Str] = Map[Str]()")).starts_with(
    "error: ",
  )
  let pending = {...candidate, reason: "joint check check.local-inference in var labels"}
  assert classified(corpus.classification(pending, b"Map[Str]", b"var labels: Map[Str] = {x: \"x\"}")) == "historical-diagnostic-only-pending declaration-group-recheck"
}

test test_nonempty_map_selector_requires_a_map_literal {
  let candidate = site(site_id: 3598, kind: "local-type", owner: "const fence_labels")
  let owner = b"const fence_labels: Map[Str] = {xsh: \"xsh\"}"
  assert classified(corpus.classification(candidate, b"Map[Str]", owner)) == "map-literal-selection one-site-source-meaning-control"
  assert classified(corpus.classification(candidate, b"Map[Str]", b"const fence_labels: Map[Str] = {}")).starts_with(
    "error: ",
  )
}

test test_interpolation_source_fact_does_not_assign_a_concrete_type_cause {
  let owner = b"proc f(field: Str) { print f\"{field}\"; read meminfo.value }"
  assert classified(corpus.classification(site(site_id: 2850), b"Str", owner)) == "interpolation-contract-pending source-observation-contract-recheck"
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
    let annotated = fp"{root}/{pair[0]}".read_text()?
    let erased = fp"{root}/{pair[1]}".read_text()?
    assert annotated.split(pair[2]).len() == 2, pair[0]
    assert annotated.replace(pair[2], with: "") == erased, pair[1]
  }
}

test test_source_context_shapes_keep_the_seventeen_site_partition {
  var counts: Map[Int] = {}
  for entry in corpus.SOURCE_CONTEXT_CLASSES {
    counts[entry.shape] = (counts.get(entry.shape) ?? 0) + 1
  }

  assert counts == corpus.EXPECTED_SOURCE_CONTEXT_SHAPES
  assert corpus.SOURCE_CONTEXT_CLASSES.len() == 17
  assert corpus.source_context_class(973) == "single-visible-variant-spelling"
  assert corpus.source_context_class(3914) == "shared-variant-spelling"
  assert corpus.source_context_class(9111) == "enum-membership-operands"
  assert corpus.source_context_class(9112) == "enum-membership-operands"
  assert corpus.source_context_class(1) == null
}

test test_historical_shape_totals_preserve_the_713_site_partition {
  assert (corpus.EXPECTED_DIAGNOSTIC_SOURCE_SHAPES |> map .sites |> sum) == 713
  assert (corpus.EXPECTED_DIAGNOSTIC_SOURCE_SHAPES |> map .groups |> sum) == 388
}

test test_diagnostic_source_shape_priority_is_reproducible {
  let cases = [
    ["pure f() { for x in xs { yield x } }", "both", "coupled-parameter-return"],
    ["pure f() { if x == null { return Some(y) } }", "", "mixed-strong-cues"],
    ["pure f() { if x == null { return x } }", "", "optional-row-join"],
    ["pure f() { for x in xs { yield x } }", "", "iteration-collection"],
    ["pure f() { {name: value} }", "", "record-variant-construction"],
    ["pure f() { match x { _ => y } }", "", "variant-match"],
    ["pure f() { helper() }", "", "typed-call-method"],
    ["pure f() { x + y }", "", "operator-member-index"],
    ["pure f() { print f\"{x}\" }", "", "format-interpolation"],
    ["var values = []", "local", "empty-collection-initializer"],
    ["var enabled = true", "local", "other-typed-initializer"],
  ]
  for case in cases {
    let kinds: Set[Str] = if case[1] == "both" {
      set.from(["parameter-type", "return-type"])
    } else if case[1] == "local" {
      set.from(["local-type"])
    } else {
      set.empty()
    }
    let candidate = site(owner: case[0].split("(", maxsplit: 1)[0])
    assert corpus.historical_source_shape(candidate, bytes.from_text(case[0]), kinds)? == case[2], case[0]
  }
}

# Python's shape cues used lookbehind and lookahead, which XSH regexes lack.
# These owners pin each translated cue to the shape Python gave it.
test test_source_shape_cues_keep_the_python_lookaround_meaning {
  let cases = [
    ["pure f() { a - b }", "operator-member-index"],
    ["pure f() { -1 }", "operator-member-index"],
    ["pure f() { x.y }", "operator-member-index"],
    ["pure f() { x?.y }", "operator-member-index"],
    ["pure f() { a.b(1) }", "typed-call-method"],
    ["pure f() { x.y (1) }", "typed-call-method"],
    ["var x = a.b", "operator-member-index"],
    ["var x = [ ]", "operator-member-index"],
  ]
  for case in cases {
    let candidate = site(owner: case[0].split("(", maxsplit: 1)[0])
    let local: Set[Str] = set.from(["local-type"])
    let kinds: Set[Str] = if case[0].starts_with("var ") { local } else { set.empty() }
    assert corpus.historical_source_shape(candidate, bytes.from_text(case[0]), kinds)? == case[1], case[0]
  }

  for owner in ["pure f() { total += 1 }", "pure f() { _x(1) }", "pure f() { a >= b }", "pure f() { 9x(1) }"] {
    let candidate = site(owner: "pure f")
    fails_with(
      corpus.historical_source_shape(candidate, bytes.from_text(owner), set.empty()),
      "has no source-shape cue",
    )
  }
}

test test_effect_spelling_candidates_are_not_resolved_edges { |ctx|
  let found = corpus.effect_spelling_candidate_components(corpus.load_corpus(repository(ctx)?)?)?
  assert found.labels.len() == 202
  assert found.pairs.len() == 42
  var expected: Map[Int, Int] = {}
  expected[1] = 157
  expected[2] = 4
  expected[3] = 1
  expected[9] = 1
  expected[25] = 1
  assert found.sizes == expected
  let labels = found.labels.values()
  assert (labels |> where . == "lint-only-outgoing-spellings-unavailable" |> count()) == 119
  assert (labels |> where . == "source-fact-no-spelling-candidate" |> count()) == 38
  var components: Map[Int] = {}
  for label in labels |> where .starts_with("lexical-candidate-component:") {
    components[label] = (components.get(label) ?? 0) + 1
  }

  let sizes = components.values() |> sort
  assert sizes == [2, 2, 2, 2, 3, 9, 25]
}

test test_reduced_span_tracks_prior_accepted_deletions {
  let original = b"pure f(a: Int, b: Str)"
  let removed = corpus.Span(start: 8, end: 13)
  let start = original.find(b"Str") ?? 0
  let retained = {
    ...site(kind: "parameter-type", owner: "pure f parameter b", reason: corpus.PROC_PARAMETER_REASON),
    span: corpus.Span(start:, end: start + 3),
    owner_span: corpus.Span(start: 0, end: original.len()),
  }
  let reduced = corpus.erase_spans(original, [removed])?
  var spans: Map[Str, List[corpus.Span]] = {}
  spans["xsh\tcore/f.xsh"] = [removed]
  let mapped = corpus.reduced_site_bytes(retained, original, reduced, spans)?
  assert reduced[mapped.start..mapped.end] == b"Str"
}

test test_overlapping_source_edits_fail_closed {
  fails_with(
    corpus.erase_spans(b"abcdef", [corpus.Span(start: 1, end: 4), corpus.Span(start: 3, end: 5)]),
    "source edit spans overlap",
  )
}

test test_source_paths_reject_traversal_and_symlinks { |ctx|
  let view_root = fp"{test.temp_dir(ctx, name: "frozen-witness-path")?}/view"
  fp"{view_root}/xsh/core".mkdir()
  fp"{view_root}/xsh/core/f.xsh".write("pure f() {}\n")
  assert corpus.safe_source_file(view_root.display(), "xsh", "core/f.xsh")? == f"{view_root}/xsh/core/f.xsh"
  fails_with(corpus.safe_source_file(view_root.display(), "xsh", "../outside.xsh"), "not project-relative")
  fp"{view_root}/xsh/linked".symlink(to: fp"{view_root}/xsh/core")
  fails_with(corpus.safe_source_file(view_root.display(), "xsh", "linked/f.xsh"), "contains a symlink")
}

test test_lockstep_source_view_mutation_breaks_both_baseline_digests { |ctx|
  let scratch = test.temp_dir(ctx, name: "frozen-witness-digest")?
  var expected: Map[view_digest.ViewDigest] = {}
  for name in ["original", "reduced-1040"] {
    let root = fp"{scratch}/{name}"
    fp"{root}/xsh".mkdir()
    fp"{root}/laputa".mkdir()
    fp"{root}/xsh/core.xsh".write("pure f() {}\n")
    fp"{root}/laputa/plan.xsh".write("pure plan() {}\n")
    expected[name] = corpus.source_view_digest(root.display())?
    corpus.verify_view_digest(root.display(), expected[name])
  }

  for name in ["original", "reduced-1040"] {
    fp"{scratch}/{name}/xsh/core.xsh".write("pure changed() {}\n")
  }

  for name in ["original", "reduced-1040"] {
    fails_with(corpus.verify_view_digest(fp"{scratch}/{name}".display(), expected[name]), "does not match")
  }
}

test test_view_digest_hashes_names_modes_and_content_in_walk_order { |ctx|
  let root = fp"{test.temp_dir(ctx, name: "view-digest")?}/view"
  fp"{root}/a/b".mkdir()
  fp"{root}/a-b".write("x")
  fp"{root}/a/b/f".write("y")
  fp"{root}/a/link".symlink(to: p"b/f")
  fp"{root}/a/b/f".chmod(420)
  fp"{root}/a-b".chmod(420)
  for directory in [root, fp"{root}/a", fp"{root}/a/b"] {
    directory.chmod(493)
  }

  # Each directory's sorted names, then its subdirectories in order: the
  # bytes Python's walk hashed.
  let pieces = [
    b"a\0493\0",
    b"a-b\0420\0",
    b"x".sha256().base64().base64_decode()?,
    b"a/b\0493\0",
    b"a/link\0511\0b/f",
    b"a/b/f\0420\0",
    b"y".sha256().base64().base64_decode()?,
  ]
  let found = view_digest.view_digest(root)?
  assert found == view_digest.ViewDigest(name: "view", count: 5, digest: bytes.concat(pieces).sha256().hex())
  assert view_digest.view_digest(fp"{root}/missing")?.count == 0
  assert view_digest.root_name(p"a/..") == ".."
  assert view_digest.root_name(p"a/b/") == "b"
}

test test_compare_tree_names_each_difference_in_path_order { |ctx|
  let scratch = test.temp_dir(ctx, name: "compare-tree")?
  for side in ["left", "right"] {
    fp"{scratch}/{side}/a/b".mkdir()
    fp"{scratch}/{side}/a-b".mkdir()
    fp"{scratch}/{side}/same".write("same")
  }

  fp"{scratch}/left/a/b/f".write("x")
  fp"{scratch}/right/a/b/f".write("y")
  fp"{scratch}/left/a-b/size".write("z")
  fp"{scratch}/right/a-b/size".write("zz")
  for side in ["left", "right"] { fp"{scratch}/{side}/a-b/size".chmod(0o644) }
  fp"{scratch}/left/only".write("q")
  fp"{scratch}/right/extra".mkdir()
  fp"{scratch}/left/link".symlink(to: p"t1")
  fp"{scratch}/right/link".symlink(to: p"t2")
  fp"{scratch}/left/mode".write("m")
  fp"{scratch}/right/mode".write("m", mode: 493)
  fp"{scratch}/left/mode".chmod(420)
  let found = compare_tree.differences(fp"{scratch}/left", fp"{scratch}/right")?
  assert found == [
    "file contents differ: a/b/f",
    "path metadata differs: a-b/size",
    "extra path in right tree: extra",
    "path metadata differs: link",
    "path metadata differs: mode",
    "missing path in right tree: only",
  ], found.join("\n")
  assert compare_tree.differences(fp"{scratch}/left", fp"{scratch}/left")? == []
  let entries = compare_tree.entries(fp"{scratch}/left")?
  assert entries["link"] == compare_tree.TreeEntry(kind: "symlink", mode: 0, size: 0, target: "t1", format: 0)
  assert entries["a-b/size"] == compare_tree.TreeEntry(kind: "file", mode: 420, size: 1, target: "", format: 0)
}

test test_compare_tree_command_reports_on_standard_error { |ctx|
  let root = repository(ctx)?
  let scratch = test.temp_dir(ctx, name: "compare-tree-command")?
  fp"{scratch}/left".mkdir()
  fp"{scratch}/right".mkdir()
  fp"{scratch}/left/f".write("x")
  let script = fp"{root}/dev/performance/corpus/compare_tree.xsh"
  let differ = run.capture --text $ctx.xsh_bin $script -- $scratch/left $scratch/right
  assert differ.status.exit_code()? == 1
  assert differ.stdout == ""
  assert differ.stderr == "missing path in right tree: f\n", differ.stderr
  let same = run.capture --text $ctx.xsh_bin $script -- $scratch/left $scratch/left
  assert same.status.ok and same.stderr == "", same.stderr
  let usage = run.capture --text $ctx.xsh_bin $script -- $scratch/left
  assert usage.status.exit_code()? == 1
  assert usage.stderr == "usage: compare_tree.xsh LEFT RIGHT\n", usage.stderr
}
