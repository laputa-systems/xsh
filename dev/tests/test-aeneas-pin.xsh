const PIN_READER = p"dev/verify/aeneas/pinned-revision.xsh"
const LAKE_MANIFEST = p"dev/verify/aeneas/lean/lake-manifest.json"

test test_aeneas_pin_reads_the_committed_manifest { |ctx|
  let out = run.capture --text $ctx.xsh_bin $PIN_READER -- $LAKE_MANIFEST
  assert out.status.exited_with(0), out.stderr
  assert out.stderr.is_empty()
  let pin = out.stdout.trim()
  assert out.stdout == f"{pin}\n" and pin.byte_len() == 40
  assert f"\"rev\": \"{pin}\"" in LAKE_MANIFEST.read_text()?
}

test test_aeneas_pin_selects_by_package_name { |ctx|
  let file = fp"{test.temp_dir(ctx, name: "lake pin")?}/lake manifest.json"
  file.write("""{"packages":[{"name":"xsh"},{"name":"other","rev":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"},{"name":"aeneas","rev":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}]}""")
  let out = run.capture --text $ctx.xsh_bin $PIN_READER -- $file
  assert out.status.exited_with(0), out.stderr
  assert out.stdout == "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n"
  assert out.stderr.is_empty()
}

test test_aeneas_pin_rejects_invalid_manifests_without_a_pin { |ctx|
  let file = fp"{test.temp_dir(ctx, name: "bad-pin")?}/lake-manifest.json"
  for row in [
    {manifest: """{"packages":[]}""", error: "expected exactly one aeneas package"},
    {manifest: """{"packages":[{"name":"aeneas","rev":"a"},{"name":"aeneas","rev":"b"}]}""", error: "expected exactly one aeneas package"},
    {manifest: """{"packages":[""", error: "CodecError.Syntax"},
    {manifest: """{"packages":[{"name":"aeneas","rev":1}]}""", error: "expected Str"},
    {manifest: """{"packages":[{"name":"aeneas","rev":"g000000000000000000000000000000000000000"}]}""", error: "not a full lowercase Git SHA-1"},
  ] {
    file.write(row.manifest)
    let out = run.capture --text $ctx.xsh_bin $PIN_READER -- $file
    assert out.status.exited_with(3), out.stderr
    assert out.stdout.is_empty()
    assert row.error in out.stderr, out.stderr
  }
}
