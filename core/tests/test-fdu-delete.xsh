use core.lib.fdu_delete as delete
use core.lib.fdu_model as model

# The identifier of the entry of `tree` at the root-relative path `relative`.
pure at(tree: FsTree, relative: Str) -> Int {
  var current = model.ROOT
  for part in relative.split("/") {
    current = [row.id for row in tree.nodes(tree.children(current, by: "name")) if row.name == bytes.from_text(part)][0]
  }
  current
}

# A root with dir/a and dir/b, 10 and 1 bytes long, and top, 5 bytes long.
proc fixture(ctx: TestContext, name: Str) [fs, error] -> Result[Path, Error] {
  let root = fp"{test.temp_dir(ctx, name:)?}/root"
  root.mkdir()
  fp"{root}/dir".mkdir()
  fp"{root}/dir/a".write("0123456789")
  fp"{root}/dir/b".write("b")
  fp"{root}/top".write("12345")
  Ok(root)
}

test test_fdu_plan_covers_a_directory_and_everything_in_it { |ctx|
  let tree = fs.scan(fixture(ctx, "fdu-plan")?)?
  let decision = delete.decide(tree, [at(tree, "top"), at(tree, "dir")], false)
  assert decision.rejected.is_empty()
  guard let plan = decision.plan else { assert false, "no plan"; return }
  assert plan.roots == 2 and plan.entries == 4 and plan.skipped == 0
  assert plan.apparent == 16
}

test test_fdu_plan_leaves_out_what_the_scan_did_not_read { |ctx|
  let root = fixture(ctx, "fdu-plan-partial")?
  fp"{root}/dir/sub".mkdir()
  fp"{root}/dir/sub/keep".write("kept")
  let tree = fs.scan(root, exclude: [p"dir/sub/keep"])?
  let partial = delete.decide(tree, [at(tree, "dir")], false)
  guard let plan = partial.plan else { assert false, "no plan"; return }
  assert plan.roots == 1 and plan.entries == 2 and plan.skipped == 1
  let both = delete.decide(tree, [at(tree, "dir/sub"), at(tree, "top")], false)
  guard let rest = both.plan else { assert false, "no plan"; return }
  assert rest.roots == 1 and rest.entries == 1 and rest.skipped == 1
  let nothing = delete.decide(tree, [at(tree, "dir/sub")], false)
  assert nothing.plan == null
  assert nothing.rejected.len() == 1 and nothing.rejected[0].node == at(tree, "dir/sub")
  assert nothing.rejected[0].reason == "scan is incomplete"
}

test test_fdu_deletion_removes_the_marks_and_updates_the_totals { |ctx|
  let root = fixture(ctx, "fdu-delete")?
  let tree = fs.scan(root)?
  let dir = at(tree, "dir")
  let after = fs.remove_scanned(tree, [dir])?
  assert after.removed == 3 and after.failed == 0 and after.skipped == 0 and after.failure == null
  assert !fp"{root}/dir".exists()? and fp"{root}/top".exists()?
  let top = model.node(after.tree, model.ROOT)
  assert top.apparent == 5 and top.descendants == 1 and top.state == .Complete
  assert model.node(after.tree, dir).state == .Removed
  assert after.tree.children(model.ROOT, by: "name") == [at(tree, "top")]
  assert after.tree.summary().entries == 1
  assert model.node(tree, model.ROOT).descendants == 4
}

test test_fdu_deletion_keeps_the_parent_of_an_excluded_path { |ctx|
  let root = fixture(ctx, "fdu-delete-excluded")?
  fp"{root}/dir/keep".write("kept")
  let tree = fs.scan(root, exclude: [p"dir/keep"])?
  let after = fs.remove_scanned(tree, [at(tree, "dir")])?
  assert after.removed == 2 and after.failed == 0
  assert !fp"{root}/dir/a".exists()? and !fp"{root}/dir/b".exists()?
  assert fp"{root}/dir/keep".exists()?
}

test test_fdu_deletion_keeps_a_directory_that_gained_an_entry_until_a_rescan { |ctx|
  let root = fixture(ctx, "fdu-delete-late")?
  let tree = fs.scan(root)?
  let dir = at(tree, "dir")
  fp"{root}/dir/late".write("late")
  let after = fs.remove_scanned(tree, [dir])?
  assert after.removed == 2 and after.failed == 1
  let failure = after.failure ?? ""
  assert failure.starts_with(f"{root}/dir: "), failure
  assert [node.state for node in model.nodes(after.tree, [dir, model.ROOT])] == [model.Stale, model.Stale]
  assert fp"{root}/dir/late".exists()? and fp"{root}/top".exists()?
  let again = delete.decide(after.tree, [at(tree, "top")], false)
  assert again.plan == null
  assert again.rejected[0].reason == "root totals are stale; rescan first"
}

test test_fdu_never_deletes_the_root_or_in_a_read_only_session { |ctx|
  let tree = fs.scan(fixture(ctx, "fdu-refuse")?)?
  let refused = delete.decide(tree, [at(tree, "dir")], true)
  assert refused.plan == null
  assert refused.rejected.len() == 1 and refused.rejected[0].node == null
  assert refused.rejected[0].reason == "This session is read only; deletion is disabled."
  let root = delete.decide(tree, [model.ROOT], false)
  assert root.plan == null and root.rejected[0].reason == "the scan root is protected"
}

test test_fdu_help_states_the_scan_and_deletion_rules { |ctx|
  test.expect(
    ctx,
    fp"{ctx.core_dir}/fdu.xsh".read_text()?,
    status: 0,
    args: ["--help"],
    stdout: [
      "The scan never follows symbolic links and does not cross mount boundaries.\n",
      "An excluded PATH is relative to the scanned root and names one exact entry.\n",
      "Deletion is permanent and per entry: a directory is removed only when every\nentry in it was removed. A replacement made after the scan may be deleted.\n--read-only disables deletion. Without a terminal, fdu prints the summary.\n",
    ],
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "fdu",
  )?
}