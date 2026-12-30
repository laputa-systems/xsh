const VALID = "\"complete\":true,\"completeness\":{\"mode\":\"attribution\",\"dropped\":0,\"overhead_ns_per_hook\":1}"

type Comparison = {format: Str, outcome: Str, reasons: List[Str]}

pure document(metadata: Str, sites: Str) -> Str {
  "{\"format\":\"xsht-profile/1\",\"execution_status\":0," + metadata + ",\"sites\":[" + sites + "]}"
}

proc site(name: Str, offset: Int, elapsed: Int) [error] -> Result[Str] {
  json.encode({
    kind: "pure",
    name,
    file: "a.xsh",
    definition_span: {start: offset},
    calls: 1,
    inclusive_ns: elapsed,
    exclusive_ns: elapsed,
  })
}

proc sampling_site(name: Str, offset: Int, elapsed: Int, samples: Int) [error] -> Result[Str] {
  json.encode({
    kind: "pure",
    name,
    file: "a.xsh",
    definition_span: {start: offset},
    calls: 1,
    inclusive_ns: elapsed,
    exclusive_ns: elapsed,
    samples,
    inclusive_samples: samples,
  })
}

proc compare(
  ctx: TestContext,
  before: Str,
  after: Str,
  name: Str,
  code: Int,
  outcome: Str,
) [fs, process, error] -> Result[Str] {
  let root = test.temp_dir(ctx, name:)?
  let base = fp"{root}/base.json"
  let new = fp"{root}/new.json"
  let report = fp"{root}/comparison.json"
  base.write(before)
  new.write(after)
  let output = run.capture --text xsht profile --compare $base $new --json $report
  assert output.status.exited_with(code), output.stdout + output.stderr
  let observed = json.decode(report.read_text()?)?.require(Comparison)?
  assert observed.format == "xsht-profile-comparison/1"
  assert observed.outcome == outcome
  if outcome == "inconclusive" {
    assert ! observed.reasons.is_empty()
  }

  Ok(output.stdout)
}

test test_profile_compare_regression_and_self { |ctx|
  let base = p"crates/xsht/tests/fixtures/profile/compare-base.json"
  let new = p"crates/xsht/tests/fixtures/profile/compare-new.json"
  let result = run.capture --text xsht profile --compare $base $new --threshold 10
  assert result.status.exited_with(1), result.stdout + result.stderr
  let regressions = [line for line in result.stdout.split("\n") if "REGRESSED" in line]
  assert regressions == ["+1000 +1000 +0 changed compare.xsh matched REGRESSED"]
  for row in [
    "+0 +0 +0 stable compare.xsh matched",
    "+90 +90 +0 below_threshold compare.xsh matched",
    "+20 +20 +0 at_calibration_floor compare.xsh matched",
  ] {
    assert row in result.stdout.split("\n")
  }

  let text = base.read_text()?
  assert "REGRESSED" not in compare(ctx, text, text, "self", 0, "clean")?
}

test test_profile_compare_rejects_unusable_collection_metadata { |ctx|
  let row = site("f", 10, 1000)?
  let valid = document(VALID, row)
  for metadata in [
    "\"complete\":false,\"completeness\":{\"mode\":\"attribution\",\"dropped\":0,\"overhead_ns_per_hook\":1}",
    "\"complete\":true,\"completeness\":{\"mode\":\"attribution\",\"dropped\":1,\"overhead_ns_per_hook\":1}",
    "\"complete\":true,\"completeness\":{\"mode\":\"attribution\",\"dropped\":0,\"omitted_path_calls\":1,\"overhead_ns_per_hook\":1}",
    "\"complete\":true,\"completeness\":{\"mode\":\"sampled\",\"dropped\":0,\"overhead_ns_per_hook\":1}",
    "\"completeness\":{\"overhead_ns_per_hook\":1}",
  ] {
    assert "inconclusive" in compare(ctx, valid, document(metadata, row), "bad-metadata", 3, "inconclusive")?
  }

  let unsupported = valid.replace("attribution", with: "sampled")
  let _ = compare(ctx, unsupported, unsupported, "unsupported", 3, "inconclusive")?
  let different = valid.replace("\"execution_status\":0", with: "\"execution_status\":1")
  assert "workload exit statuses differ" in compare(ctx, valid, different, "status", 3, "inconclusive")?
  let missing = valid.replace("\"execution_status\":0,", with: "")
  let _ = compare(ctx, valid, missing, "no-status", 3, "inconclusive")?
  let no_sites = "{\"format\":\"xsht-profile/1\",\"execution_status\":0,\"complete\":true,\"completeness\":{\"mode\":\"attribution\",\"dropped\":0,\"overhead_ns_per_hook\":1}}"
  assert "inconclusive" in compare(ctx, valid, no_sites, "no-sites", 3, "inconclusive")?
}

test test_profile_compare_matches_unique_shifted_definitions { |ctx|
  let before = site("f", 10, 1000)? |> document(VALID, _)
  let after = site("f", 90, 2000)? |> document(VALID, _)
  assert "f a.xsh matched REGRESSED" in compare(ctx, before, after, "shifted", 1, "regressed")?
}

test test_profile_compare_reports_ambiguous_and_unmatched_work { |ctx|
  let before = document(VALID, site("f", 10, 500)? + "," + site("f", 20, 500)?)
  let _ = compare(ctx, before, before, "unchanged", 0, "clean")?
  let after = document(VALID, site("f", 20, 500)? + "," + site("f", 30, 500)?)
  assert "ambiguous" in compare(ctx, before, after, "ambiguous", 3, "inconclusive")?
  let _ = document(VALID, site("same", 1, 900)? + "," + site("removed", 2, 100)?) |> compare(
    ctx,
    _,
    document(VALID, site("same", 1, 900)?),
    "material",
    3,
    "inconclusive",
  )?
  let light = document(VALID, site("same", 1, 901)? + "," + site("removed", 2, 99)?)
  let remaining = site("same", 1, 901)? |> document(VALID, _)
  assert "removed" in compare(ctx, light, remaining, "immaterial", 0, "clean")?
  let _ = document(VALID, "") |> compare(ctx, _, remaining, "empty", 3, "inconclusive")?
  let removed = site("old", 10, 1000)? |> document(VALID, _)
  let text = document(VALID, site("new", 10, 1000)?) |> compare(ctx, removed, _, "changed", 3, "inconclusive")?
  assert "added" in text and "removed" in text
}

test test_profile_compare_keeps_cross_clock_matching_descriptive { |ctx|
  let base = site("assign", 10, 4000)? |> document(VALID, _)
  let row = sampling_site("version/assign.xsh.assign", 10, 5000, 5)?
  let new = "{\"format\":\"xsht-profile/1\",\"execution_status\":0,\"complete\":true,\"completeness\":{\"mode\":\"sampling\",\"dropped\":0,\"omitted_path_calls\":0,\"overhead_ns_per_hook\":0},\"sites\":[" + row + "]}"
  let text = compare(ctx, base, new, "cross-mode", 3, "inconclusive")?
  assert "version/assign.xsh.assign a.xsh matched" in text
  assert "REGRESSED" not in text
  assert "new profile has no native sampling receipt" in text
  assert "profile collection clocks or sample rates differ" in text
}

test test_profile_compare_matches_qualified_same_clock_sampling_by_location { |ctx|
  let sample_metadata = "\"complete\":true,\"completeness\":{\"mode\":\"sampling\",\"dropped\":0,\"omitted_path_calls\":0,\"overhead_ns_per_hook\":0},\"execution\":{\"rate_hz\":100,\"samples\":4,\"dropped\":0,\"sample_clock\":\"elapsed-wall-clock\",\"sample_accounting\":{\"direct_leaf_samples\":4,\"frame_fallback_samples\":0,\"unattributed_samples\":0,\"unresolved_frame_samples\":0}}"
  let synthetic_provenance = "\"provenance\":{\"source_bundle_kind\":\"embedded-source-map\",\"source_bundle_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"runtime_source_revision\":null,\"runtime_binary_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"linux_executable_verified\":true,\"native\":{\"clean_checkout_revision\":null,\"translator_sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"package_members\":[{\"name\":\"compiled.rs\",\"bytes\":1,\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"},{\"name\":\"image\",\"bytes\":1,\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"},{\"name\":\"sources\",\"bytes\":1,\"sha256\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"}]}}"
  let metadata = sample_metadata + "," + synthetic_provenance
  let before = sampling_site("assign", 10, 40000000, 4)? |> document(metadata, _)
  let after_metadata = metadata.replace("\"samples\":4", with: "\"samples\":5").replace("\"direct_leaf_samples\":4", with: "\"direct_leaf_samples\":5")
  let after = sampling_site("version/assign.xsh.assign", 10, 50000000, 5)? |> document(after_metadata, _)
  let text = compare(ctx, before, after, "same-clock", 1, "regressed")?
  assert "version/assign.xsh.assign a.xsh matched REGRESSED" in text
  let unchanged = compare(ctx, before, before, "same-clock-self", 0, "clean")?
  assert "REGRESSED" not in unchanged
  let incompatible = after_metadata.replace("\"rate_hz\":100", with: "\"rate_hz\":200")
  let mismatched = sampling_site("version/assign.xsh.assign", 10, 25000000, 5)? |> document(incompatible, _)
  let descriptive = compare(ctx, before, mismatched, "different-rate", 3, "inconclusive")?
  assert "profile collection clocks or sample rates differ" in descriptive

  let corrupt_metadata = after_metadata.replace("\"direct_leaf_samples\":5", with: "\"direct_leaf_samples\":4")
  let corrupt = sampling_site("version/assign.xsh.assign", 10, 50000000, 5)? |> document(corrupt_metadata, _)
  let invalid = compare(ctx, before, corrupt, "inconsistent-accounting", 3, "inconclusive")?
  assert "new profile has missing or inconsistent sample accounting" in invalid
}
