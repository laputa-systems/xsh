use core.lib.fdu_model as model
use core.lib.fdu_scan as scan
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
  let tree = scan.tree(root)?
  assert model.children(tree, tree.root).len() == 2
  assert tree.nodes[tree.root].state == .Complete
  assert tree.nodes[tree.root].descendants == 3
}

test test_fdu_scan_preserves_root_path_bytes_and_explicit_name { |ctx|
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
  let tree = scan.tree(root)?
  assert tree.nodes[tree.root].name == root.bytes()
  let named = scan.tree(root, name: b"custom")?
  assert named.nodes[named.root].name == b"custom"
}

test test_fdu_indexed_scan_with_exclusions_omits_excluded_paths { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-exclusions")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/keep".mkdir()
  fp"{root}/omit".mkdir()
  fp"{root}/keep/file.txt".write("kept")
  fp"{root}/omit/file.txt".write("omitted")
  let tree = scan.tree(root, excludes: [p"omit"])?
  let names = [tree.nodes[id].name.utf8() ?? "" for id in model.children(tree, tree.root)]
  assert "keep" in names
  assert "omit" not in names
  assert tree.nodes[tree.root].state == .Incomplete
}

test test_fdu_displays_incomplete_directory_from_scan_record { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-incomplete")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/sub".mkdir()
  fp"{root}/sub/keep".write("kept")
  fp"{root}/sub/omit".write("omitted")
  let tree = scan.tree(root, excludes: [p"sub/omit"])?
  let rows = ui.visible_rows(tree, tree.root, "", ui.Name, ui.Apparent)
  assert tree.nodes[rows[0]].state == .Incomplete
  let view: ui.View = ui.View(
    tree:,
    current: tree.root,
    rows:,
    browser: browser.reconcile(browser.initial(), rows),
    filter: "",
    size_mode: ui.Apparent,
    sort_mode: ui.Name,
    dialog: ui.None,
    message: null,
    read_only: false,
    pending: null,
    indexed: tree.nodes.len() - 1,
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

# A child xsh program whose text names `root` wherever it says ROOT, so a
# probe can run in another namespace or as another user.
proc program(ctx: TestContext, name: Str, source: Str, root: Path) [fs, error] -> Path {
  test.temp_file(ctx, name:, contents: bytes.from_text(source.replace("ROOT", with: root.display())))?
}

# Runs `args` with xsh's module path set and returns its status and output.
proc run_argv(ctx: TestContext, args: List[Str]) [fs, process, error] -> Result[Ran] {
  let root = test.temp_dir(ctx, name: "fdu-probe")?
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let vars = {LC_ALL: "C", XSH_MODULE_PATH: f"{ctx.core_dir}:{ctx.core_dir.parent()}"}
  let plan = process.command_argv(ctx.xsh_bin, [ctx.xsh_bin.display()].extend(args), root, vars, b"", out, err, timeout: 20s)
  let status = process.run(plan)?
  Ok({status: status.shell_code()?, stdout: out.read_text()?, stderr: err.read_text()?})
}

# The node of `tree` at the root-relative path `relative`, or null.
pure node_at(tree: model.Tree, relative: Str) -> Int? {
  var current = tree.root
  for part in relative.split("/") {
    let found = [id for id in model.children(tree, current) if tree.nodes[id].name == bytes.from_text(part)]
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
  let tree = scan.tree(root)?
  let a = tree.nodes[node_at(tree, "a.txt") ?? -1]
  assert a.kind == .File
  assert a.own_apparent == 6 and a.apparent == 6
  assert a.allocated >= 0
  assert a.nlink == 2
  assert a.modified != null
  let sub = tree.nodes[node_at(tree, "sub") ?? -1]
  assert sub.kind == .Directory
  assert sub.apparent == sub.own_apparent + 4
  assert sub.modified != null
  let b = tree.nodes[node_at(tree, "b.txt") ?? -1]
  let top = tree.nodes[tree.root]
  assert top.apparent == top.own_apparent + a.apparent + b.apparent + sub.apparent
  assert top.allocated == top.own_allocated + a.allocated + b.allocated + sub.allocated
}

test test_fdu_scan_never_follows_symlinks { |ctx|
  let temp = test.temp_dir(ctx, name: "fdu-symlink")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{temp}/outside".mkdir()
  fp"{temp}/outside/large.bin".write(bytes.concat([b"x" for _ in range(5000)]))
  fp"{root}/link".symlink(to: fp"{temp}/outside")
  fp"{root}/small".write("ab")
  let tree = scan.tree(root)?
  let link = node_at(tree, "link") ?? -1
  assert tree.nodes[link].kind == .Symlink
  assert model.children(tree, link).is_empty()
  assert node_at(tree, "link/large.bin") == null
  assert tree.nodes[tree.root].apparent < 5000
  assert tree.nodes[tree.root].state == .Complete
  assert ui.visible_rows(tree, tree.root, "", ui.Name, ui.Apparent) == [link, node_at(tree, "small") ?? -1]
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
  let tree = scan.tree(root, excludes: [p"omit"])?
  assert node_at(tree, "omit") == null
  assert node_at(tree, "keep/omit/file.txt") != null
  assert tree.nodes[node_at(tree, "keep") ?? -1].state == .Complete
}

test test_fdu_rows_sort_by_size_name_and_date_and_filter_by_name {
  var tree = model.empty()
  let root = model.append(tree, null, b"root", p"/root", model.Root, 0, 0, null, 1, model.Pending)
  tree = root.tree
  let alpha = model.append(tree, root.id, b"alpha", p"/root/alpha", model.File, 20, 4096, 300, 1, model.Complete)
  tree = model.settle(alpha.tree, alpha.id, model.Complete)
  let beta = model.append(tree, root.id, b"Beta", p"/root/Beta", model.File, 30, 0, 100, 1, model.Complete)
  tree = model.settle(beta.tree, beta.id, model.Complete)
  let gamma = model.append(tree, root.id, b"gamma", p"/root/gamma", model.File, 10, 8192, 200, 1, model.Complete)
  tree = model.settle(gamma.tree, gamma.id, model.Complete)
  tree = model.settle(tree, root.id, model.Complete)
  assert ui.visible_rows(tree, root.id, "", ui.Size, ui.Apparent) == [beta.id, alpha.id, gamma.id]
  assert ui.visible_rows(tree, root.id, "", ui.Size, ui.Allocated) == [gamma.id, alpha.id, beta.id]
  assert ui.visible_rows(tree, root.id, "", ui.Name, ui.Apparent) == [beta.id, alpha.id, gamma.id]
  assert ui.visible_rows(tree, root.id, "", ui.Date, ui.Apparent) == [alpha.id, gamma.id, beta.id]
  assert ui.visible_rows(tree, root.id, "a", ui.Name, ui.Apparent) == [beta.id, alpha.id, gamma.id]
  assert ui.visible_rows(tree, root.id, "BET", ui.Name, ui.Apparent) == [beta.id]
  assert ui.visible_rows(tree, root.id, "mm", ui.Size, ui.Apparent) == [gamma.id]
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
use core.lib.fdu_scan as scan
pure word(state: model.State) -> Str {
  if state == .Complete { "Complete" } else if state == .Incomplete { "Incomplete" } else if state == .Mount { "Mount" } else if state == .Alias { "Alias" } else { "Other" }
}
let tree = scan.tree(p"ROOT")?
for id in model.children(tree, tree.root) {
  let node = tree.nodes[id]
  print f"{node.name.utf8() ?? ""} {word(node.state)} {node.error ?? "-"} {model.children(tree, id).len()}"
}
print f"root {word(tree.nodes[tree.root].state)}"
""", root)
  # Root reads every directory, so as root the probe runs in a user
  # namespace without a mapping, where root's files are only other-readable.
  var args = [probe.display()]
  if user.current()?.uid == 0 {
    guard system.uname()?.sysname == "Linux" else { test.skip("a root caller needs a Linux user namespace"); return }
    args = [fp"{ctx.core_dir}/unshare.xsh".display(), "-U", ctx.xsh_bin.display()].extend(args)
  }
  let ran = run_argv(ctx, args)?
  if ran.status != 0 and "unshare failed" in ran.stderr { test.skip("the kernel refuses unprivileged user namespaces"); return }
  assert ran.status == 0, ran.stderr
  let lines = ran.stdout.lines()
  assert lines[0].starts_with("locked Incomplete "), ran.stdout
  assert "Permission denied" in lines[0], ran.stdout
  assert lines[0].ends_with(" 0"), ran.stdout
  assert lines[1] == "open.txt Complete - 0", ran.stdout
  assert lines[2] == "root Incomplete", ran.stdout
}

test test_fdu_scan_excludes_mount_boundaries_and_directory_aliases { |ctx|
  guard system.uname()?.sysname == "Linux" else { test.skip("the probe mounts in a Linux mount namespace"); return }
  let temp = test.temp_dir(ctx, name: "fdu-mounts")?
  let root = fp"{temp}/root"
  root.mkdir()
  fp"{root}/sub".mkdir()
  fp"{root}/loop".mkdir()
  fp"{root}/file.txt".write("data")
  let probe = program(ctx, "mounts.xsh", """use core.lib.fdu_model as model
use core.lib.fdu_scan as scan
pure word(state: model.State) -> Str {
  if state == .Complete { "Complete" } else if state == .Incomplete { "Incomplete" } else if state == .Mount { "Mount" } else if state == .Alias { "Alias" } else { "Other" }
}
linux.mount(b"none", p"ROOT/sub", fstype: "tmpfs")?
p"ROOT/sub/inside.txt".write("inside")
linux.mount(b"ROOT", p"ROOT/loop", options: ["bind"])?
let tree = scan.tree(p"ROOT")?
for id in model.children(tree, tree.root) {
  print f"{tree.nodes[id].name.utf8() ?? ""} {word(tree.nodes[id].state)} {model.children(tree, id).len()}"
}
""", root)
  let ran = run_argv(ctx, [fp"{ctx.core_dir}/unshare.xsh".display(), "-r", "-m", ctx.xsh_bin.display(), probe.display()])?
  if ran.status == 1 and ran.stderr.trim() == "unshare: write failed /proc/self/setgroups: Permission denied" {
    test.skip("the kernel refuses a private mount namespace")
    return
  }
  if ran.status != 0 and ("unshare failed" in ran.stderr or "Operation not permitted" in ran.stderr) {
    test.skip("the kernel refuses a private mount namespace")
    return
  }
  assert ran.status == 0, ran.stderr
  assert ran.stdout == "file.txt Complete 0\nloop Alias 0\nsub Mount 0\n", ran.stdout
}
