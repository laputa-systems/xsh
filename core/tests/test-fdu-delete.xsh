use core.lib.fdu_delete as delete
use core.lib.fdu_model as model
use core.lib.fdu_scan as scan

type Fixture = {tree: model.Tree, directory: Int, file: Int, second: Int}

pure fixture() -> Fixture {
  var tree = model.empty()
  let root = model.append(tree, null, b"root", p"/root", model.Root, 0, 0, null, 1, model.Pending)
  tree = root.tree
  let directory = model.append(tree, root.id, b"dir", p"/root/dir", model.Directory, 0, 0, null, 2, model.Pending)
  tree = directory.tree
  let file = model.append(tree, directory.id, b"file", p"/root/dir/file", model.File, 10, 512, null, 1, model.Complete)
  tree = file.tree
  tree = model.settle(tree, file.id, model.Complete)
  let second = model.append(tree, directory.id, b"second", p"/root/dir/second", model.File, 0, 0, null, 1, model.Complete)
  tree = second.tree
  tree = model.settle(tree, second.id, model.Complete)
  tree = model.settle(tree, directory.id, model.Complete)
  tree = model.settle(tree, root.id, model.Complete)
  {tree: tree, directory: directory.id, file: file.id, second: second.id}
}

test test_fdu_browser_plan_emits_directory_descendants_before_their_parent {
  let built = fixture()
  let result = delete.browser_plan(built.tree, [built.directory])
  assert result.ok
  assert result.plan.targets == [built.file, built.second, built.directory]
  assert result.plan.skipped.is_empty()
  assert result.plan.apparent == 10
}

test test_fdu_browser_scan_errors_inside_a_directory_skip_only_that_entry {
  let built = fixture()
  var tree = model.set_state(built.tree, built.file, model.Incomplete)
  tree = model.set_state(tree, built.directory, model.Incomplete)
  tree = model.set_state(tree, tree.root, model.Incomplete)
  let result = delete.browser_plan(tree, [built.directory])
  assert result.ok
  assert result.plan.targets == [built.second]
  assert result.plan.roots == [built.directory]
  assert result.plan.disposition[built.directory] == .Enter
  assert result.plan.skipped.len() == 1
  assert result.plan.skipped[0].node == built.file
  assert result.plan.skipped[0].reason == "scan is incomplete"
}

test test_fdu_browser_directory_with_nothing_deletable_is_one_skipped_entry {
  let built = fixture()
  var tree = model.set_state(built.tree, built.file, model.Incomplete)
  tree = model.set_state(tree, built.second, model.Incomplete)
  tree = model.set_state(tree, built.directory, model.Incomplete)
  let top = model.append(tree, tree.root, b"top", p"/root/top", model.File, 5, 512, null, 1, model.Complete)
  tree = top.tree
  tree = model.settle(tree, top.id, model.Complete)
  let result = delete.browser_plan(tree, [built.directory, top.id])
  assert result.ok
  assert result.plan.targets == [top.id]
  assert result.plan.roots == [top.id]
  assert result.plan.skipped.len() == 1
  assert result.plan.skipped[0].node == built.directory
}

test test_fdu_browser_selection_with_nothing_deletable_is_rejected_with_each_reason {
  let built = fixture()
  var tree = model.set_state(built.tree, built.file, model.Incomplete)
  tree = model.set_state(tree, built.directory, model.Mount)
  let result = delete.browser_plan(tree, [built.directory])
  assert ! result.ok
  assert result.rejected.len() == 1
  assert result.rejected[0].node == built.directory
  assert result.rejected[0].reason == "mount boundary is protected"
}

test test_fdu_browser_incomplete_root_scan_still_plans_complete_entries {
  let built = fixture()
  let tree = model.set_state(built.tree, built.tree.root, model.Incomplete)
  let result = delete.browser_plan(tree, [built.file])
  assert result.ok
  assert result.plan.targets == [built.file]
}

test test_fdu_browser_running_scan_plans_finished_subtrees_and_skips_directories_still_scanning {
  let built = fixture()
  let scanning = model.append(built.tree, built.tree.root, b"scanning", p"/root/scanning", model.Directory, 0, 0, null, 2, model.Pending)
  var tree = model.set_state(scanning.tree, built.tree.root, model.Pending)
  let result = delete.browser_plan(tree, [built.directory, scanning.id])
  assert result.ok
  assert result.plan.targets == [built.file, built.second, built.directory]
  assert result.plan.disposition[scanning.id] == .Retain
  assert result.plan.skipped.len() == 1
  assert result.plan.skipped[0].node == scanning.id
  assert result.plan.skipped[0].reason == "scan is still in progress"
}

test test_fdu_browser_excluded_entries_are_skipped_and_never_entered {
  for reason in [model.Mount, model.Alias] {
    let built = fixture()
    let nested = model.append(built.tree, built.directory, b"nested", p"/root/dir/nested", model.Directory, 0, 0, null, 2, reason)
    let tree = nested.tree
    let result = delete.browser_plan(tree, [built.directory])
    assert result.ok
    assert result.plan.targets == [built.file, built.second]
    assert result.plan.disposition[nested.id] == .Retain
    assert result.plan.disposition[built.directory] == .Enter
    assert result.plan.skipped.len() == 1
    assert result.plan.skipped[0].node == nested.id
  }
}

# The child of `parent` named `name` in `tree`.
pure child_named(tree: model.Tree, parent: Int, name: Bytes) -> Int {
  [id for id in model.children(tree, parent) if tree.nodes[id].name == name][0]
}

test test_fdu_execute_removes_each_target_and_keeps_the_parent_of_an_excluded_path { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-execute-excluded")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/dir".mkdir()
  fp"{root}/dir/a".write("a")
  fp"{root}/dir/b".write("b")
  fp"{root}/dir/keep".write("kept")
  let tree = scan.tree(root, excludes: [p"dir/keep"])?
  let dir = child_named(tree, tree.root, b"dir")
  let result = delete.browser_plan(tree, [dir])
  assert result.ok
  assert result.plan.targets == [child_named(tree, dir, b"a"), child_named(tree, dir, b"b")]
  assert result.plan.disposition[dir] == .Enter
  let executed = delete.execute(tree, result.plan)?
  assert executed.report.deleted == 2 and executed.report.failed == 0
  assert ! fp"{root}/dir/a".exists()? and ! fp"{root}/dir/b".exists()?
  assert fp"{root}/dir/keep".exists()?
  assert fp"{root}/dir".exists()?
}

test test_fdu_execute_keeps_a_directory_that_gained_a_child_and_marks_it_stale { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-execute-late")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/dir".mkdir()
  fp"{root}/dir/a".write("a")
  fp"{root}/other".write("other")
  let tree = scan.tree(root)?
  let dir = child_named(tree, tree.root, b"dir")
  let result = delete.browser_plan(tree, [dir])
  assert result.ok
  assert result.plan.targets == [child_named(tree, dir, b"a"), dir]
  fp"{root}/dir/late".write("late")
  let executed = delete.execute(tree, result.plan)?
  assert executed.report.deleted == 1 and executed.report.failed == 1
  assert executed.report.messages.len() == 1
  assert executed.report.messages[0].starts_with(f"{root}/dir: "), executed.report.messages[0]
  assert executed.tree.nodes[dir].state == .Stale
  assert ! fp"{root}/dir/a".exists()?
  assert fp"{root}/dir/late".exists()?
  assert fp"{root}/other".exists()?
}

test test_fdu_read_only_session_never_plans {
  let built = fixture()
  let refused = delete.session_plan(built.tree, [built.directory], true)
  assert ! refused.ok
  assert refused.plan.targets.is_empty()
  assert refused.rejected.len() == 1 and refused.rejected[0].node == null
  assert refused.rejected[0].reason == "This session is read only; deletion is disabled."
  assert delete.READ_ONLY_REASON == refused.rejected[0].reason
  let allowed = delete.session_plan(built.tree, [built.directory], false)
  assert allowed == delete.browser_plan(built.tree, [built.directory])
  assert allowed.ok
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
      "Deletion is permanent and per entry: a directory is removed only when every\nentry in it was removed. --read-only disables deletion.\n",
    ],
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "fdu",
  )?
}
