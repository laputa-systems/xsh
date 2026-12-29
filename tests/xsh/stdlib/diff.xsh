test test_diff_unified { |ctx|
  let root = test.temp_dir(ctx, name: "diff")?
  let original = fp"{root}/original.txt"
  let modified = fp"{root}/modified.txt"

  original.write("""alpha
beta
""")

  modified.write("""alpha
BETA
gamma
""")

  let d = diff.unified(original, modified, context: 1)?
  assert d.files == 1
  assert d.hunks == 1
  assert d.text == [
    "--- original.txt",
    "+++ modified.txt",
    "@@ -1,2 +1,3 @@",
    " alpha",
    "-beta",
    "+BETA",
    "+gamma",
    "",
  ].join("\n"), d.text
}

test test_diff_unified_equal_files_have_no_patch_text { |ctx|
  let root = test.temp_dir(ctx, name: "diff-equal")?
  let original = fp"{root}/original.txt"
  let copy = fp"{root}/copy.txt"
  for contents in ["", "same\n", "same without a newline"] {
    original.write(contents)
    copy.write(contents)
    for modified in [original, copy] {
      let d = diff.unified(original, modified)?
      assert d.files == 0
      assert d.hunks == 0
      assert d.text == "", d.text
    }
  }
}

test test_diff_unified_keeps_invalid_context_and_missing_input_errors { |ctx|
  let root = test.temp_dir(ctx, name: "diff-errors")?
  let present = fp"{root}/present.txt"
  let missing = fp"{root}/missing.txt"
  present.write("present\n")
  test.error_kind(diff.unified(present, present, context: -1), "diff")
  test.error_kind(diff.unified(missing, present), "diff-read")
  test.error_kind(diff.unified(present, missing), "diff-read")
}
