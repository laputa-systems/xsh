use core.lib.fdu_delete as delete
use core.lib.fdu_model as model
use core.lib.fdu_scan as scan
use support.fdu_tree as fixture

const DIRECTORY = 1
const FILE = 2
const SECOND = 3
const EXTRA = 4

# /root/dir with a file of 10 bytes and an empty one, in the given states.
pure entries(
  top: model.State = model.Complete,
  directory: model.State = model.Complete,
  file: model.State = model.Complete,
  second: model.State = model.Complete,
) -> List[fixture.Entry] {
  [
    fixture.entry(null, b"root", model.Root, state: top),
    fixture.entry(0, b"dir", model.Directory, state: directory),
    fixture.entry(DIRECTORY, b"file", model.File, apparent: 10, allocated: 512, state: file),
    fixture.entry(DIRECTORY, b"second", model.File, state: second),
  ]
}

test test_fdu_browser_plan_emits_directory_descendants_before_their_parent {
  let result = delete.browser_plan(fixture.tree_of(entries()), [DIRECTORY])
  assert result.ok
  assert result.plan.targets == [FILE, SECOND, DIRECTORY]
  assert result.plan.skipped.is_empty()
  assert result.plan.apparent == 10
}

test test_fdu_browser_plan_follows_nested_directories_and_the_order_of_the_marks {
  let tree = fixture.tree_of([
    fixture.entry(null, b"root", model.Root),
    fixture.entry(0, b"a", model.Directory),
    fixture.entry(0, b"b", model.File),
    fixture.entry(1, b"empty", model.Directory),
    fixture.entry(1, b"deep", model.Directory),
    fixture.entry(4, b"deeper", model.Directory),
    fixture.entry(5, b"file", model.File),
    fixture.entry(1, b"last", model.File),
  ])
  let result = delete.browser_plan(tree, [2, 1])
  assert result.ok
  assert result.plan.targets == [2, 3, 6, 5, 4, 7, 1]
  assert result.plan.roots == [2, 1]
}

test test_fdu_browser_scan_errors_inside_a_directory_skip_only_that_entry {
  let tree = fixture.tree_of(entries(top: model.Incomplete, directory: model.Incomplete, file: model.Incomplete))
  let result = delete.browser_plan(tree, [DIRECTORY])
  assert result.ok
  assert result.plan.targets == [SECOND]
  assert result.plan.roots == [DIRECTORY]
  assert result.plan.disposition[DIRECTORY] == .Enter
  assert result.plan.skipped.len() == 1
  assert result.plan.skipped[0].node == FILE
  assert result.plan.skipped[0].reason == "scan is incomplete"
}

test test_fdu_browser_directory_with_nothing_deletable_is_one_skipped_entry {
  let states = entries(directory: model.Incomplete, file: model.Incomplete, second: model.Incomplete)
  let tree = fixture.tree_of([@states, fixture.entry(0, b"top", model.File, apparent: 5, allocated: 512)])
  let result = delete.browser_plan(tree, [DIRECTORY, EXTRA])
  assert result.ok
  assert result.plan.targets == [EXTRA]
  assert result.plan.roots == [EXTRA]
  assert result.plan.skipped.len() == 1
  assert result.plan.skipped[0].node == DIRECTORY
}

test test_fdu_browser_selection_with_nothing_deletable_is_rejected_with_each_reason {
  let result = delete.browser_plan(fixture.tree_of(entries(directory: model.Mount, file: model.Incomplete)), [DIRECTORY])
  assert ! result.ok
  assert result.rejected.len() == 1
  assert result.rejected[0].node == DIRECTORY
  assert result.rejected[0].reason == "mount boundary is protected"
}

test test_fdu_browser_incomplete_root_scan_still_plans_complete_entries {
  let result = delete.browser_plan(fixture.tree_of(entries(top: model.Incomplete)), [FILE])
  assert result.ok
  assert result.plan.targets == [FILE]
}

test test_fdu_browser_running_scan_plans_finished_subtrees_and_skips_directories_still_scanning {
  let scanning = fixture.entry(0, b"scanning", model.Directory, state: model.Pending)
  let tree = fixture.tree_of([@entries(top: model.Pending), scanning])
  let result = delete.browser_plan(tree, [DIRECTORY, EXTRA])
  assert result.ok
  assert result.plan.targets == [FILE, SECOND, DIRECTORY]
  assert result.plan.disposition[EXTRA] == .Retain
  assert result.plan.skipped.len() == 1
  assert result.plan.skipped[0].node == EXTRA
  assert result.plan.skipped[0].reason == "scan is still in progress"
}

test test_fdu_browser_excluded_entries_are_skipped_and_never_entered {
  for reason in [model.Mount, model.Alias] {
    let nested = fixture.entry(DIRECTORY, b"nested", model.Directory, state: reason)
    let tree = fixture.tree_of([@entries(directory: model.Incomplete), nested])
    let result = delete.browser_plan(tree, [DIRECTORY])
    assert result.ok
    assert result.plan.targets == [FILE, SECOND]
    assert result.plan.disposition[EXTRA] == .Retain
    assert result.plan.disposition[DIRECTORY] == .Enter
    assert result.plan.skipped.len() == 1
    assert result.plan.skipped[0].node == EXTRA
  }
}

test test_fdu_deletion_leaves_the_totals_of_what_remains {
  let tree = fixture.tree_of([@entries(), fixture.entry(0, b"top", model.File, apparent: 5, allocated: 512)])
  let after = model.after_deletion(tree, [FILE, SECOND, DIRECTORY], [])
  let root = after.nodes[after.root]
  assert root.apparent == 5 and root.allocated == 512 and root.descendants == 1
  assert root.state == .Complete
  assert [after.nodes[id].state for id in [DIRECTORY, FILE, SECOND]] == [model.Tombstone, model.Tombstone, model.Tombstone]
  let failed = model.after_deletion(tree, [FILE], [SECOND, DIRECTORY])
  assert failed.nodes[DIRECTORY].state == .Stale and failed.nodes[failed.root].state == .Stale
  assert failed.nodes[EXTRA].state == .Complete
  assert failed.nodes[DIRECTORY].descendants == 1 and failed.nodes[failed.root].apparent == 5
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
  assert result.plan.targets.to_set() == [child_named(tree, dir, b"a"), child_named(tree, dir, b"b")].to_set()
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
  let tree = fixture.tree_of(entries())
  let refused = delete.session_plan(tree, [DIRECTORY], true)
  assert ! refused.ok
  assert refused.plan.targets.is_empty()
  assert refused.rejected.len() == 1 and refused.rejected[0].node == null
  assert refused.rejected[0].reason == "This session is read only; deletion is disabled."
  assert delete.READ_ONLY_REASON == refused.rejected[0].reason
  let allowed = delete.session_plan(tree, [DIRECTORY], false)
  assert allowed == delete.browser_plan(tree, [DIRECTORY])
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
      "Deletion is permanent and per entry: a directory is removed only when every\nentry in it was removed. A replacement made after the scan may be deleted.\n--read-only disables deletion. Without a terminal, fdu prints the summary.\n",
    ],
    env: {XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"},
    name: "fdu",
  )?
}
