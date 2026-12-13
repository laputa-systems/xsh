test fs_root_anchors_at_a_search_only_directory { |ctx|
  if unix.id()?.euid == 0 { test.skip("root bypasses directory permission checks") }
  let dir = test.temp_dir(ctx, name: "search-only-anchor")?
  let file = fp"{dir}/file"
  file.write("data")
  file.chmod(0o644)
  dir.chmod(0o111)
  defer dir.chmod(0o700)

  let root = fs.open_root(dir)?
  assert root.read_text(p"file")? == "data"
  assert root.stat(p"file")?.size == 4
  let listing = root.children(p".")?
  assert listing.state == "permission_denied"
  assert listing.error_kind == "permission_denied"
  assert listing.children == []
}

test fs_root_traverses_a_search_only_directory { |ctx|
  if unix.id()?.euid == 0 { test.skip("root bypasses directory permission checks") }
  let base = test.temp_dir(ctx, name: "search-only-parent")?
  let dir = fp"{base}/search"
  let file = fp"{dir}/file"
  dir.mkdir()
  file.write("data")
  file.chmod(0o644)
  dir.chmod(0o111)
  defer dir.chmod(0o700)

  let root = fs.open_root(base)?
  assert root.stat(p"search/file")?.size == 4
  assert root.read_chunks(p"search/file")?.collect() == [b"data"]
  let nested = root.open_root(p"search")?
  assert nested.read_text(p"file")? == "data"
  let listing = root.children(p"search")?
  assert listing.state == "permission_denied"
  assert listing.error_kind == "permission_denied"
  assert listing.children == []
}
