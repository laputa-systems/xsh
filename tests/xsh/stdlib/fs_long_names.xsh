const LONGEST = 255

proc long_name(length: Int) -> Str {
  var name = ""
  for _ in range(length) { name = name + "a" }
  name
}

test test_write_atomic_replaces_a_destination_whose_name_is_255_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "long-name-write-atomic")?
  for length in [243, 244, LONGEST] {
    let dest = fp"{root}/{long_name(length)}"
    dest.write_atomic("first")
    dest.write_atomic("second")
    assert dest.read_text()? == "second"
  }
  assert (fs.children(root)? |> count()) == 3
}

test test_temp_sibling_names_a_destination_whose_name_is_255_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "long-name-temp-sibling")?
  let dest = fp"{root}/{long_name(LONGEST)}"
  let sibling = fs.temp_sibling(dest)?
  assert sibling.name().byte_len() <= LONGEST
  assert sibling.name().starts_with(".aaaa")
  assert sibling.name().ends_with(".tmp")
  atomically replace dest as partial {
    partial.write("body")
  }
  assert dest.read_text()? == "body"
}

test test_rooted_write_atomic_replaces_a_destination_whose_name_is_255_bytes { |ctx|
  let dir = test.temp_dir(ctx, name: "long-name-rooted")?
  let root = fs.open_root(dir)?
  let name = fp"{long_name(LONGEST)}".require(RelPath)?
  root.write_atomic(name, b"first")
  root.write_atomic(name, b"second")
  assert root.read_text(name)? == "second"
}

test test_install_replaces_a_destination_whose_name_is_255_bytes { |ctx|
  let root = test.temp_dir(ctx, name: "long-name-install")?
  let source = fp"{root}/source"
  source.write("payload")
  let dest = fp"{root}/{long_name(LONGEST)}"
  fs.install(source, dest, 0o644)
  assert dest.read_text()? == "payload"
  fs.install(source, dest, 0o644, overwrite: true)
  assert dest.read_text()? == "payload"
}
