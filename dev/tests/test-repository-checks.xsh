use checks.applets
use checks.exclusions
use checks.inventory
use checks.origins

proc owner(util: Str, sources: List[inventory.TestSource]) [error] -> Result[Str?, Error] {
  inventory.native_tests(util, null, sources)
}

test test_inventory_command_invocation_beats_unrelated_module_mentions {
  let sources = [
    inventory.TestSource(name: "test-df.xsh", text: """
      let mounts = fs.mounts()?
      for mount in mounts {
        assert mount.mounted_on == mount.mounted_on
      }
      assert "mount" in "mount"
      """),
    inventory.TestSource(name: "test-storage.xsh", text: """let mounted = run_storage(ctx, "mount", ["/owned"], log)"""),
  ]
  assert owner("mount", sources)? == "core/tests/test-storage.xsh"
}

test test_inventory_invocation_ties_remain_sorted_deterministically {
  let call = """let result = run_storage(ctx, "mount", [], log)"""
  let sources = [inventory.TestSource(name: "test-alpha.xsh", text: call), inventory.TestSource(name: "test-zeta.xsh", text: call)]
  assert owner("mount", sources)? == "core/tests/test-alpha.xsh"
}

test test_inventory_family_helper_arguments_are_recognized_as_invocations {
  let source = """
    for family in [{encode: "gzip", decode: "gunzip"}] {
      let result = invoke(ctx, family.encode, [])
    }
    """
  assert inventory.invokes_native_command("gzip", source)?
  assert ! inventory.invokes_native_command("gzip", "let encode = \"gzip\"")?
}

test test_inventory_loop_variables_carry_the_listed_command {
  let source = """
    for name in ["swapon", "swapoff"] {
      run_storage(ctx, name, [], log)
    }
    """
  assert inventory.invokes_native_command("swapoff", source)?
  assert ! inventory.invokes_native_command("mkswap", source)?
}

test test_inventory_mention_fallback_remains_deterministic {
  let sources = [
    inventory.TestSource(name: "test-alpha.xsh", text: """let words = "mount mount\""""),
    inventory.TestSource(name: "test-zeta.xsh", text: """let words = "mount mount mount\""""),
  ]
  assert owner("mount", sources)? == "core/tests/test-zeta.xsh"
}

test test_inventory_mentions_need_word_boundaries {
  assert inventory.word_mentions("mount", "mount umount mount-point remount mount_x mount.") == 2
  assert inventory.word_mentions("aa", "aaa aa") == 1
  assert inventory.word_mentions("mkfs.fat", "mkfs.fat mkfs.fat2 (mkfs.fat)") == 2
}

test test_inventory_named_test_files_win {
  let sources = [inventory.TestSource(name: "test-storage.xsh", text: """run_storage(ctx, "mount", [], log)"""), inventory.TestSource(name: "test-umount.xsh", text: "")]
  assert inventory.native_tests("umount", "core/umount.xsh", sources)? == "core/tests/test-umount.xsh"
  assert inventory.native_tests("eject", "core/umount.xsh", sources)? == "core/tests/test-umount.xsh"
  assert inventory.native_tests("halt", null, sources)? == null
}

const rstest_source = """
  #[test]
  fn test_plain() {}

  #[rstest]
  #[case::single_quote("'1'")]
  #[case("2")]
  #[case::only_tab("\\t")]
  fn test_cases(#[case] input: &str) {}
  """

test test_exclusion_ids_name_upstream_tests_and_rstest_cases {
  assert exclusions.test_id_exists("test_plain", rstest_source)?
  assert exclusions.test_id_exists("tests::test_plain", rstest_source)?
  assert ! exclusions.test_id_exists("test_gone", rstest_source)?
  assert exclusions.test_id_exists("test_cases::case_1_single_quote", rstest_source)?
  assert exclusions.test_id_exists("test_cases::case_3_only_tab", rstest_source)?
  assert ! exclusions.test_id_exists("test_cases::case_3_single_quote", rstest_source)?
  assert ! exclusions.test_id_exists("test_cases::case_4_only_tab", rstest_source)?
  assert ! exclusions.test_id_exists("test_plain::case_1_single_quote", rstest_source)?
}

proc exclusion_problems(text: Str) [fs, error] -> Result[List[Str], Error] {
  let entries = json.decode(text)?.require(List[Any])?
  exclusions.exclusion_problems(entries)?.problems
}

test test_exclusions_are_exact_categorized_and_explained {
  let reason = "asserts the uutils version line"
  assert exclusion_problems(f"""[{{"id": "test_cat::test_version", "utility": "cat", "category": "help-text", "reason": "{reason}"}}]""")?.is_empty()
  let problems = exclusion_problems(f"""[
    {{"id": "test_cat", "utility": "cat", "category": "help-text", "reason": "{reason}"}},
    {{"utility": "cat"}},
    {{"id": "test_cat::test_a", "utility": "ls", "category": "help-text", "reason": "{reason}"}},
    {{"id": "test_cat::test_a", "utility": "cat", "category": "help", "reason": "short"}}
  ]""")?
  assert problems == [
    "test_cat: not an exact `test_<util>::function` ID (module-wide exclusions are rejected)",
    "<missing id>: not an exact `test_<util>::function` ID (module-wide exclusions are rejected)",
    "test_cat::test_a: utility must be 'cat', found 'ls'",
    "test_cat::test_a: listed twice",
    f"test_cat::test_a: category 'help' is not one of {exclusions.CATEGORIES.keys().join(", ")}",
    "test_cat::test_a: needs a reason that explains the exclusion",
  ]
}

test test_discard_buckets_ratchet_against_their_baseline {
  let source = """
    const options = {
      ignored_flags: {form: "-a -b", default: false},
    }
    """
  let found = applets.discard_buckets([applets.Applet(name: "cat.xsh", text: source)])
  let expected: Map[Str] = {"cat.xsh:ignored": "-a -b"}
  assert found == expected
  assert applets.bucket_problems(found, found).is_empty()
  assert applets.bucket_problems(found, {}) == ["new discard bucket cat.xsh:ignored accepts `-a -b`: implement or reject these options"]
  assert applets.bucket_problems(found, {"cat.xsh:ignored": "-a"}) == ["cat.xsh:ignored gained discarded options ['-b']"]
  assert applets.bucket_problems({}, found) == [f"cat.xsh:ignored is gone; remove it from {applets.IGNORED_OPTIONS_BASELINE} in this change"]
}

test test_kernel_reads_ratchet_against_their_baseline {
  let found = applets.kernel_literals([applets.Applet(name: "cat.xsh", text: "p\"/proc/self\"\np\"/sys/class\"\n"), applets.Applet(name: "ls.xsh", text: "")])
  let expected: Map[Int] = {"core/cat.xsh": 2}
  assert found == expected
  assert applets.kernel_problems(found, found).is_empty()
  assert applets.kernel_problems(found, {"core/cat.xsh": 1}) == ["core/cat.xsh: direct kernel reads grew from 1 to 2"]
  assert applets.kernel_problems({}, found) == ["core/cat.xsh: no direct kernel reads remain; remove it from kernel-reads-baseline.json"]
}

# A repository with one frozen uutils test, `test_basename::test_file`.
proc origin_repository(ctx: TestContext) [fs, error] -> Result[Path, Error] {
  let root = test.temp_dir(ctx, name: "origins")?
  for directory in ["core", "core/tests", "core/tests/origins", "tests", "tests/xsh"] { fp"{root}/{directory}".mkdir() }
  fp"{root}/{origins.FREEZE}".write("""{"uutils": {"basename": ["test_basename::test_file"]}}""")
  root
}

proc origin_failure(root: Path) [fs, error] -> Result[Str, Error] {
  match origins.check(root) {
    Ok(_) => "accepted"
    Err(error) => error.message
  }
}

test test_origin_must_immediately_precede_a_test_declaration { |ctx|
  let root = origin_repository(ctx)?
  fp"{root}/core/tests/test-basename.xsh".write("# origin: uutils test_basename::test_file\n\ntest test_basename_file { |ctx|\n}\n")
  assert "not immediately above a test declaration" in origin_failure(root)?
}

test test_duplicate_origin_claims_fail_strict_mode { |ctx|
  let root = origin_repository(ctx)?
  let claim = "# origin: uutils test_basename::test_file\n"
  fp"{root}/core/tests/test-basename.xsh".write(f"{claim}test test_basename_file_a {{ |ctx|\n}}\n{claim}test test_basename_file_b {{ |ctx|\n}}\n")
  assert "claimed twice" in origin_failure(root)?
}

test test_exception_key_must_name_a_frozen_test { |ctx|
  let root = origin_repository(ctx)?
  fp"{root}/{origins.EXCEPTIONS}".write("""{"uutils test_basename::test_file": "retained boundary", "uutils typo": "stale"}""")
  assert "exception keys name no frozen test" in origin_failure(root)?
}

test test_exception_reason_must_not_be_empty { |ctx|
  let root = origin_repository(ctx)?
  fp"{root}/{origins.EXCEPTIONS}".write("""{"uutils test_basename::test_file": "  \\t"}""")
  assert "exception entries need a non-empty reason" in origin_failure(root)?
}

test test_nonempty_reason_keeps_a_retained_boundary_exception_valid { |ctx|
  let root = origin_repository(ctx)?
  fp"{root}/{origins.EXCEPTIONS}".write("""{"uutils test_basename::test_file": "requires a PTY"}""")
  let summary = origins.check(root)?
  assert summary == "uutils: 1/1 frozen tests have a native test or a reason"
}

test test_unmapped_tests_fail_only_strict_mode { |ctx|
  let root = origin_repository(ctx)?
  assert "1 frozen tests are unmapped (first: uutils test_basename::test_file)" in origin_failure(root)?
  let reported = origins.report(root)?
  assert reported.failed
  let scoped = origins.report(root, scope: origins.Scope(util: "cat"))?
  assert ! scoped.failed and scoped.lines.is_empty()
}
