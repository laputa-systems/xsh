pure named(tree: FsTree, name: Str) -> Int? {
  let wanted = bytes.from_text(name)
  for node in tree.nodes(range(tree.summary().entries + 1).collect()) {
    return node.id when node.name == wanted
  }
  null
}

proc sample(root: Path) [fs, error] {
  fp"{root}/docs/old".mkdir()
  fp"{root}/docs/a.txt".write("12345")
  fp"{root}/docs/old/b.txt".write("123")
  fp"{root}/Zed".write("1234567")
  fp"{root}/link".symlink(to: p"/missing")
}

test test_fs_scan_totals_every_subtree { |ctx|
  let root = test.temp_dir(ctx, name: "tree-totals")?
  sample(root)?
  let tree = fs.scan(root)?
  assert tree.summary() == {aliases: 0, entries: 6, mounts: 0, unread: 0}
  let docs = tree.nodes([named(tree, "docs") ?? -1])[0]
  assert docs.kind == "dir" and docs.state == "complete" and docs.error == null
  assert docs.apparent >= 8 and docs.descendants == 3
  let nested = named(tree, "b.txt") ?? -1
  let above = tree.ancestors(nested)
  assert above.len() == 3 and above[1] == docs.id and above[2] == 0
  assert tree.nodes([0])[0].parent == null
}

test test_fs_tree_children_sorts_and_filters { |ctx|
  let root = test.temp_dir(ctx, name: "tree-children")?
  sample(root)?
  let tree = fs.scan(root)?
  let names = [node.name.utf8()? for node in tree.nodes(tree.children(0, "name"))]
  assert names == ["Zed", "docs", "link"]
  assert tree.children(0, "name", filter: "ze") == [named(tree, "Zed") ?? -1]
  assert tree.children(named(tree, "Zed") ?? -1, "name") == []
}

test test_fs_remove_scanned_returns_a_tree_without_what_it_removed { |ctx|
  let root = test.temp_dir(ctx, name: "tree-remove")?
  sample(root)?
  let tree = fs.scan(root)?
  let docs = named(tree, "docs") ?? -1
  let removal = tree.removal([docs])
  assert removal.entries == 4 and removal.skipped == []
  let done = fs.remove_scanned(tree, [docs])?
  assert done.removed == 4 and done.failed == 0 and done.skipped == 0 and done.failure == null
  assert !fp"{root}/docs".exists()?
  assert done.tree.summary().entries == 2
  assert done.tree.nodes([docs])[0].state == "removed"
  assert tree.summary().entries == 6
  assert tree.nodes([docs])[0].state == "complete"
}

test test_fs_remove_scanned_keeps_a_directory_that_gained_an_entry { |ctx|
  let root = test.temp_dir(ctx, name: "tree-gained")?
  sample(root)?
  let tree = fs.scan(root)?
  fp"{root}/docs/new.txt".write("later")
  let docs = named(tree, "docs") ?? -1
  let done = fs.remove_scanned(tree, [docs])?
  assert done.removed == 3 and done.failed == 1 and done.failure != null
  assert fp"{root}/docs/new.txt".exists()?
  assert done.tree.nodes([0])[0].state == "stale"
}

test test_fs_remove_scanned_keeps_a_directory_swapped_for_another { |ctx|
  let root = test.temp_dir(ctx, name: "tree-swapped")?
  sample(root)?
  let tree = fs.scan(root)?
  fp"{root}/docs".rename(to: fp"{root}/moved")
  fp"{root}/docs".mkdir()
  fp"{root}/docs/keep.txt".write("other")
  let done = fs.remove_scanned(tree, [named(tree, "docs") ?? -1])?
  assert done.removed == 0 and done.failed > 0
  assert fp"{root}/docs/keep.txt".exists()?
  assert fp"{root}/moved/old/b.txt".exists()?
}

test test_fs_scan_reports_a_missing_root { |ctx|
  let root = test.temp_dir(ctx, name: "tree-missing")?
  assert fs.scan(fp"{root}/missing") is Err(is NotFound)
}
