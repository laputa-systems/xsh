use core.lib.fdu_model as model
use core.lib.fdu_ui as ui
use core.lib.tui_browser as browser
use core.lib.tui_colors as colors
use core.lib.tui_surface as surface

test test_fdu_indexed_scan_reports_tree_entries_and_root_listed { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-indexed")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/sub".mkdir()
  fp"{root}/sub/file.txt".write("sample")
  fp"{root}/top.bin".write("top")
  let tree = fs.scan(root)?
  assert tree.children(model.ROOT, by: "name").len() == 2
  assert model.node(tree, model.ROOT).state == .Complete
  assert model.node(tree, model.ROOT).descendants == 3
}

test test_fdu_scan_preserves_root_path_bytes { |ctx|
  let utf8_probe_dir = test.temp_dir(ctx, name: "utf8-probe")?
  let utf8_probe = bytes.concat([utf8_probe_dir.bytes(), b"/probe-\xff"]) as Path
  if let Err(failure) = utf8_probe.write(b"") {
    assert (failure.errno ?? 0) in [84, 92], failure.message
    test.skip("the filesystem refuses file names that are not valid UTF-8")
    return
  }
  let temp = test.temp_dir(ctx, name: "fdu-root-bytes")?
  let root = bytes.concat([temp.bytes(), b"/root-\xff"]) as Path
  root.mkdir()
  let tree = fs.scan(root)?
  assert model.node(tree, model.ROOT).name == root.bytes()
}

test test_fdu_indexed_scan_with_exclusions_omits_excluded_paths { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-exclusions")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/keep".mkdir()
  fp"{root}/omit".mkdir()
  fp"{root}/keep/file.txt".write("kept")
  fp"{root}/omit/file.txt".write("omitted")
  let tree = fs.scan(root, exclude: [p"omit"])?
  let names = [node.name.utf8() ?? "" for node in tree.nodes(tree.children(model.ROOT, by: "name"))]
  assert "keep" in names
  assert "omit" not in names
  assert model.node(tree, model.ROOT).state == .Incomplete
}

test test_fdu_displays_incomplete_directory_from_scan_record { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-incomplete")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/sub".mkdir()
  fp"{root}/sub/keep".write("kept")
  fp"{root}/sub/omit".write("omitted")
  let tree = fs.scan(root, exclude: [p"sub/omit"])?
  let rows = ui.visible_rows(tree, model.ROOT, "", ui.Name, ui.Apparent)
  assert model.node(tree, rows[0]).state == .Incomplete
  let view: ui.View = ui.View(
    tree:,
    root_name: b"root",
    current: model.ROOT,
    rows:,
    browser: browser.reconcile(browser.initial(), rows),
    filter: "",
    size_mode: ui.Apparent,
    sort_mode: ui.Name,
    dialog: ui.None,
    message: null,
    read_only: false,
    pending: null,
    indexed: tree.summary().entries,
    scan_errors: 0,
    colors: colors.default_ls_colors(),
  )
  let rendered = ui.render(view, 120, 30, 0)?
  let display = surface.cell_plain(rendered.screen)
  let sub_lines = [line for line in display.split("\n") if "sub/" in line]
  assert sub_lines.len() == 1, display
  assert "!" in sub_lines[0] and "~" in sub_lines[0], sub_lines[0]
}


type Ran = {status: Int, stdout: Str, stderr: Str}

# A child xsh program whose text names `root` wherever it says TREE, so a
# probe can run in another namespace or as another user.
proc program(ctx: TestContext, name: Str, source: Str, root: Path) [fs, error] -> Path {
  test.temp_file(ctx, name:, contents: bytes.from_text(source.replace("TREE", with: root.display())))?
}

# Runs `args` with xsh's module path set and returns its status and output.
proc run_argv(
  ctx: TestContext,
  args: List[Str],
  namespaces: List[Str] = [],
  mapped = false,
) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "fdu-probe")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let vars = {LC_ALL: "C", XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"}
  let plan = process.command_argv(
    ctx.xsh_bin,
    [ctx.xsh_bin.display()].extend(args),
    root,
    vars,
    b"",
    out,
    err,
    timeout: 20s,
  )
  let status = if namespaces.is_empty() {
    process.run(plan)?
  } else {
    let propagation = if "mnt" in namespaces { "private" } else { "unchanged" }
    linux.run_in_namespaces(plan, unshare: namespaces, map_root_user: mapped, propagation:)?
  }
  Ok({status: status.shell_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

# Namespace setup errors currently retain the failing step as a Spawn
# message, not an errno. Never interpret a launched child's diagnostics as
# a namespace setup refusal.
pure fixture_namespace_refused(outcome: Result[Ran], mapped: Bool) -> Bool {
  if let Err(failure) = outcome {
    return failure is ProcessError.Spawn
      and (failure.message in ["unshare failed: Operation not permitted", "unshare failed: Permission denied"]
        or (mapped and failure.message == "write failed /proc/self/setgroups: Permission denied"))
  }

  false
}

# The node of `tree` at the root-relative path `relative`, or null.
pure node_at(tree: FsTree, relative: Str) -> Int? {
  var current = model.ROOT
  for part in relative.split("/") {
    let found = [row.id for row in tree.nodes(tree.children(current, by: "name")) if row.name == bytes.from_text(part)]
    return null when found.is_empty()
    current = found[0]
  }
  current
}

test test_fdu_scan_records_sizes_times_and_link_counts { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-sizes")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/sub".mkdir()
  fp"{root}/a.txt".write("sample")
  fp"{root}/sub/c.txt".write("four")
  let linked = run.status ln ${fp"{root}/a.txt"} ${fp"{root}/b.txt"}
  assert linked.exited_with(0)
  let tree = fs.scan(root)?
  let a = model.node(tree, node_at(tree, "a.txt") ?? -1)
  assert a.kind == .File
  assert a.apparent == 6
  assert a.allocated >= 0
  assert a.nlink == 2
  assert a.modified != null
  let sub = model.node(tree, node_at(tree, "sub") ?? -1)
  assert sub.kind == .Directory
  assert sub.apparent == 4
  assert sub.modified != null
  let b = model.node(tree, node_at(tree, "b.txt") ?? -1)
  let top = model.node(tree, model.ROOT)
  assert top.apparent == a.apparent + b.apparent + sub.apparent
  assert top.allocated == a.allocated + b.allocated + sub.allocated
}

test test_fdu_scan_never_follows_symlinks { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-symlink")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{temp}/outside".mkdir()
  fp"{temp}/outside/large.bin".write(bytes.concat([b"x" for _ in range(5000)]))
  fp"{root}/link".symlink(to: fp"{temp}/outside")
  fp"{root}/small".write("ab")
  let tree = fs.scan(root)?
  let link = node_at(tree, "link") ?? -1
  assert model.node(tree, link).kind == .Symlink
  assert tree.children(link, by: "name").is_empty()
  assert node_at(tree, "link/large.bin") == null
  assert model.node(tree, model.ROOT).apparent < 5000
  assert model.node(tree, model.ROOT).state == .Complete
  assert ui.visible_rows(tree, model.ROOT, "", ui.Name, ui.Apparent) == [link, node_at(tree, "small") ?? -1]
}

test test_fdu_exclusions_name_exact_root_relative_paths { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-exact-exclusions")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/omit".mkdir()
  fp"{root}/keep".mkdir()
  fp"{root}/keep/omit".mkdir()
  fp"{root}/omit/file.txt".write("omitted")
  fp"{root}/keep/omit/file.txt".write("kept")
  let tree = fs.scan(root, exclude: [p"omit"])?
  assert node_at(tree, "omit") == null
  assert node_at(tree, "keep/omit/file.txt") != null
  assert model.node(tree, node_at(tree, "keep") ?? -1).state == .Complete
}

test test_fdu_rows_sort_by_size_name_and_date_and_filter_by_name { |ctx|
  let root = fp"{test.temp_dir(ctx, name: "fdu-rows")?}/root"
  root.mkdir()
  fp"{root}/alpha".write(bytes.concat([b"x" for _ in range(200000)]))
  fp"{root}/Beta".write(bytes.concat([b"x" for _ in range(400000)]))
  fp"{root}/gamma".write("g")
  fs.set_times(fp"{root}/alpha", mtime_sec: 300)
  fs.set_times(fp"{root}/Beta", mtime_sec: 100)
  fs.set_times(fp"{root}/gamma", mtime_sec: 200)
  let tree = fs.scan(root)?
  let alpha = node_at(tree, "alpha") ?? -1
  let beta = node_at(tree, "Beta") ?? -1
  let gamma = node_at(tree, "gamma") ?? -1
  assert ui.visible_rows(tree, model.ROOT, "", ui.Size, ui.Apparent) == [beta, alpha, gamma]
  assert ui.visible_rows(tree, model.ROOT, "", ui.Size, ui.Allocated) == [beta, alpha, gamma]
  assert ui.visible_rows(tree, model.ROOT, "", ui.Date, ui.Apparent) == [alpha, gamma, beta]
  assert ui.visible_rows(tree, model.ROOT, "a", ui.Name, ui.Apparent) == [beta, alpha, gamma]
  assert ui.visible_rows(tree, model.ROOT, "BET", ui.Name, ui.Apparent) == [beta]
  assert ui.visible_rows(tree, model.ROOT, "mm", ui.Size, ui.Apparent) == [gamma]
}

test test_fdu_scan_unreadable_directory_is_incomplete_with_its_error { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-unreadable")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/locked".mkdir()
  fp"{root}/locked/file.txt".write("hidden")
  fp"{root}/open.txt".write("seen")
  fp"{root}/locked".chmod(0o000)
  defer fp"{root}/locked".chmod(0o755)
  let probe = program(ctx, "unreadable.xsh", """use core.lib.fdu_model as model
pure word(state: model.State) -> Str {
  if state == .Complete { "Complete" } else if state == .Incomplete { "Incomplete" } else if state == .Mount { "Mount" } else if state == .Alias { "Alias" } else { "Other" }
}
let tree = fs.scan(p"TREE")?
for node in model.nodes(tree, tree.children(model.ROOT, by: "name")) {
  print f"{node.name.utf8() ?? ""} {word(node.state)} {node.error ?? "-"} {tree.children(node.id, by: "name").len()}"
}
print f"root {word(model.node(tree, model.ROOT).state)}"
""", root)
  # Root reads every directory, so as root the probe runs in a user
  # namespace without a mapping, where root's files are only other-readable.
  let root_user = user.current()?.uid == 0
  let launched = if root_user {
    guard system.uname()?.sysname == "Linux" else {
      test.skip("a root caller needs a Linux user namespace")
      return
    }
    run_argv(ctx, [probe.display()], namespaces: ["user"])
  } else {
    run_argv(ctx, [probe.display()])
  }
  if root_user and fixture_namespace_refused(launched, false) {
    test.skip("the kernel refuses unprivileged user namespaces")
    return
  }

  let ran = launched?
  assert ran.status == 0, ran.stderr
  let lines = [@ran.stdout.lines()] |> sort
  assert lines[0].starts_with("locked Incomplete "), ran.stdout
  assert "Permission denied" in lines[0], ran.stdout
  assert lines[0].ends_with(" 0"), ran.stdout
  assert lines[1] == "open.txt Complete - 0", ran.stdout
  assert lines[2] == "root Incomplete", ran.stdout
}

test test_fdu_namespace_skip_requires_typed_setup_refusal { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("namespace setup requires Linux"); return }
  let root = test.temp_dir(ctx, name: "fdu-namespace-receipt")?
  let child = program(ctx, "unrelated.xsh", "eprint args[0]\nexit 1\n", root)
  let invalid = run_argv(ctx, [child.display()], namespaces: ["bogus"])
  test.error_kind(invalid, "invalid-argument")
  assert ! fixture_namespace_refused(invalid, true)
  let unrelated: Result[Ran] = Err(error.failure("unshare failed: Operation not permitted"))
  assert ! fixture_namespace_refused(unrelated, true)

  # The same text and status in a child failure formerly triggered the skip.
  # Exercise both actual namespace operations under two wrapper wordings.
  for row in [
    {namespaces: [], mapped: false},
    {namespaces: ["user"], mapped: false},
    {namespaces: ["mnt", "user"], mapped: true},
  ] {
    for message in ["unshare: unshare failed: Operation not permitted", "unshare failed: provider wrapper refused"] {
      let launched = run_argv(ctx, [child.display(), message], ...row)
      if let Err(failure) = launched {
        assert ! row.namespaces.is_empty()
        assert fixture_namespace_refused(launched, row.mapped), failure.message
        test.skip("the kernel refuses the namespace for the classifier fixture")
        return
      }
      let ran = launched?
      assert ran.status == 1 and ran.stdout == "", ran.stderr
      assert ran.stderr == message + "\n", ran.stderr
      assert ! fixture_namespace_refused(launched, row.mapped)
    }
  }
}

pure fixture_mount_refused(ran: Ran) -> Bool {
  ran.status == 90 and ran.stdout == "fdu mount refused\n" and ran.stderr == ""
}

test test_fdu_mount_skip_requires_typed_child_receipt { |ctx|
  let root = test.temp_dir(ctx, name: "fdu-mount-receipt")?
  let unrelated = program(ctx, "unrelated.xsh", "proc fail() -> Result[Unit] { Err(error.failure(\"Operation not permitted\")) }\nfail()?\n", root)
  let failed = run_argv(ctx, [unrelated.display()])?
  assert failed.status == 3 and "Operation not permitted" in failed.stderr, failed.stderr
  assert ! fixture_mount_refused(failed)
  let status_only = program(ctx, "status.xsh", "exit 90\n", root)
  assert ! fixture_mount_refused(run_argv(ctx, [status_only.display()])?)
  let marker_only = program(ctx, "marker.xsh", "print \"fdu mount refused\"\n", root)
  assert ! fixture_mount_refused(run_argv(ctx, [marker_only.display()])?)
}

test test_fdu_scan_excludes_mounted_filesystems_and_bind_mounts { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("the probe mounts in a Linux mount namespace"); return }
  let temp = test.temp_dir(ctx, name: "fdu-mounts")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/sub".mkdir()
  fp"{root}/loop".mkdir()
  fp"{root}/file.txt".write("data")
  let probe = program(ctx, "mounts.xsh", """use core.lib.fdu_model as model
pure word(state: model.State) -> Str {
  if state == .Complete { "Complete" } else if state == .Incomplete { "Incomplete" } else if state == .Mount { "Mount" } else if state == .Alias { "Alias" } else { "Other" }
}
proc mount_or_refuse(mounted: Result[Unit]) -> Result[Unit] {
  if let Err(failure) = mounted {
    if failure.errno == 1 {
      print "fdu mount refused"
      exit 90
    }
    return Err(failure)
  }
  Ok()
}
mount_or_refuse(linux.mount(b"none", p"TREE/sub", fstype: "tmpfs"))?
p"TREE/sub/inside.txt".write("inside")
mount_or_refuse(linux.mount(b"TREE", p"TREE/loop", options: ["bind"]))?
let tree = fs.scan(p"TREE")?
for node in model.nodes(tree, tree.children(model.ROOT, by: "name")) {
  print f"{node.name.utf8() ?? ""} {word(node.state)} {tree.children(node.id, by: "name").len()}"
}
""", root)
  let launched = run_argv(ctx, [probe.display()], namespaces: ["mnt", "user"], mapped: true)
  if fixture_namespace_refused(launched, true) {
    test.skip("the kernel refuses a private mount namespace")
    return
  }

  let ran = launched?
  # The child emits this receipt only for an actual EPERM on a fixture mount.
  # Errors from fs.scan or another operation must fail, even with the same text.
  if fixture_mount_refused(ran) {
    test.skip("the kernel refuses a private mount namespace")
    return
  }
  assert ran.status == 0, ran.stderr
  assert (ran.stdout.lines() |> sort) == ["file.txt Complete 0", "loop Mount 0", "sub Mount 0"], ran.stdout
}

test test_fdu_prints_one_line_per_child_directory_without_a_terminal { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-summary")?
  let root = fp"{temp}/root"
  root.mkdir()
  for name in ["small", "large", "say \"hi\""] {
    fp"{root}/{name}".mkdir()
  }
  fp"{root}/small/a".write("ab")
  fp"{root}/large/b".write(bytes.concat([b"x" for _ in range(1536)]))
  fp"{root}/loose".write("ignored")
  let fdu = fp"{ctx.core_dir}/fdu.xsh".display()
  let ran = run_argv(ctx, [fdu, "--apparent", root.display()])?
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "1.5K\t\"large\"\n2B\t\"small\"\n0B\t\"say \\\"hi\\\"\"\n", ran.stdout
  let both = run_argv(ctx, [fdu, "--summary", "--interactive", root.display()])?
  assert both.status == 2
  assert "cannot be used together" in both.stderr, both.stderr
  let browser = run_argv(ctx, [fdu, "--interactive", root.display()])?
  assert browser.status == 1
  assert "requires terminal input and output" in browser.stderr, browser.stderr
}