use gate_source

type Observation = {stdout: Str, stderr: Str, status: Int}

const identity = ["-c", "user.name=Test", "-c", "user.email=test@example.invalid"]

# Runs the observer as the gates run it: a separate process in the checkout.
proc observe(
  ctx: TestContext,
  repo: Path,
  args: List[Str],
  overlay: Map[Str] = {},
) [fs, process, env, error] -> Result[Observation, Error] {
  let observer = fp"{ctx.file.parent().parent()}/gate_source.xsh".resolve()?
  let result = cd (repo) { env (overlay) { run.capture --text $ctx.xsh_bin $observer -- @args }? }?
  {stdout: result.stdout, stderr: result.stderr, status: result.status.shell_code()?}
}

# The digest of `repo`, which the observer must accept.
proc snapshot(ctx: TestContext, repo: Path, overlay: Map[Str] = {}) [fs, process, env, error] -> Result[Str, Error] {
  let observed = observe(ctx, repo, [], overlay:)?
  assert observed.status == 0, observed.stderr
  assert observed.stdout.trim().byte_len() == 64, observed.stdout
  observed.stdout
}

# Asserts that the observer refuses `repo` and names `reason`.
proc refused(
  ctx: TestContext,
  repo: Path,
  reason: Str,
  args: List[Str] = [],
  overlay: Map[Str] = {},
) [fs, process, env, error] {
  let observed = observe(ctx, repo, args, overlay:)?
  assert observed.status == 2, f"status {observed.status}: {observed.stdout}"
  assert observed.stderr.starts_with("source inspection failed: "), observed.stderr
  assert reason in observed.stderr, observed.stderr
}

proc git(repo: Path, args: List[Str]) [process, error] {
  run git -C $repo @args
}

proc git_output(repo: Path, args: List[Str]) [process, error] -> Result[Bytes, Error] {
  run.bytes git -C $repo @args
}

proc repository(ctx: TestContext, name: Str) [fs, process, error] -> Result[Path, Error] {
  let repo = fp"{test.temp_dir(ctx, name:)?}/repo"
  run git init -q $repo
  repo
}

# A repository with one committed file named `tracked`.
proc committed(ctx: TestContext, name: Str) [fs, process, error] -> Result[Path, Error] {
  let repo = repository(ctx, name)?
  fp"{repo}/tracked".write("original\n")
  git(repo, ["add", "tracked"])
  git(repo, [@identity, "commit", "-qm", "fixture"])
  repo
}

# Replaces the index entry for `tracked` with three conflict stages.
proc set_stages(repo: Path, stages: List[Str]) [fs, process, error] {
  let records = fp"{repo}/.git/records"
  let entries = [f"100644 {stages[index]} {index + 1}\ttracked\n" for index in range(stages.len())]
  records.write("0 0000000000000000000000000000000000000000\ttracked\n" + entries.join(""))
  let status = process.run(
    process.command_argv("git", ["git", "-C", repo, "update-index", "--index-info"], stdin: records),
  )?
  assert status.exited_with(0)
}

pure debug_record(flags: Str) -> Bytes {
  bytes.from_text(f"file\0  ctime: 0:0\n  mtime: 0:0\n  dev: 0\tino: 0\n  uid: 0\tgid: 0\n  size: 0\tflags: {flags}\n")
}

test test_tracked_link_observes_changes_to_an_ignored_intermediate_link { |ctx|
  let repo = repository(ctx, "intermediate-link")?
  fp"{repo}/.gitignore".write("alias\n")
  fp"{repo}/first".write("first\n")
  fp"{repo}/second".write("second\n")
  fp"{repo}/alias".symlink(to: p"first")
  fp"{repo}/link".symlink(to: p"alias")
  git(repo, ["add", ".gitignore", "first", "second", "link"])
  let before = snapshot(ctx, repo)?
  assert before == snapshot(ctx, repo)?, "the digest is deterministic"
  fp"{repo}/alias".remove()
  fp"{repo}/alias".symlink(to: p"second")
  assert snapshot(ctx, repo)? != before
}

test test_a_symlink_to_a_special_file_cannot_be_observed { |ctx|
  let repo = repository(ctx, "special-target")?
  fp"{repo}/.gitignore".write("pipe\n")
  fs.mkfifo(fp"{repo}/pipe", 0o600)
  fp"{repo}/link".symlink(to: p"pipe")
  git(repo, ["add", ".gitignore", "link"])
  refused(ctx, repo, "unsupported symlink target")
}

test test_a_directory_symlink_rejects_unobserved_contents { |ctx|
  let repo = repository(ctx, "linked-directory")?
  fp"{repo}/.gitignore".write("tree/hidden\n")
  fp"{repo}/tree".mkdir()
  fp"{repo}/tree/visible".write("observed\n")
  fp"{repo}/link".symlink(to: p"tree")
  git(repo, ["add", "."])
  let before = snapshot(ctx, repo)?
  fp"{repo}/tree/empty".mkdir()
  assert snapshot(ctx, repo)? != before
  fp"{repo}/tree/hidden".write("unobserved\n")
  refused(ctx, repo, "unobserved symlink target")
}

test test_a_symlink_to_an_ignored_file_cannot_be_observed { |ctx|
  let repo = repository(ctx, "ignored-target")?
  fp"{repo}/.gitignore".write("ignored\n")
  fp"{repo}/ignored".write("unobserved\n")
  fp"{repo}/link".symlink(to: p"ignored")
  git(repo, ["add", ".gitignore", "link"])
  refused(ctx, repo, "unobserved symlink target")
  fp"{repo}/ignored".remove()
  let _ = snapshot(ctx, repo)?
  fp"{repo}/ignored".write("tracked\n")
  git(repo, ["add", "-f", "ignored"])
  let _ = snapshot(ctx, repo)?
}

test test_links_that_leave_the_repository_or_name_nothing { |ctx|
  let repo = repository(ctx, "link-escapes")?
  fp"{repo}/kept".write("kept\n")
  fp"{repo}/dangling".symlink(to: p"missing")
  fp"{repo}/loop".symlink(to: p"loop")
  git(repo, ["add", "."])
  let before = snapshot(ctx, repo)?
  fp"{repo}/dangling".remove()
  fp"{repo}/dangling".symlink(to: p"absent")
  assert snapshot(ctx, repo)? != before
  fp"{repo}/escape".symlink(to: p"../outside")
  refused(ctx, repo, "source symlink escapes the repository")
}

test test_only_persistent_index_flags_reach_the_digest {
  let baseline = gate_source.index_flag_records(debug_record("0"))?
  assert gate_source.index_flag_records(debug_record("200000"))? == baseline
  for flags in ["8000", "20000000", "40004000"] {
    assert gate_source.index_flag_records(debug_record(flags))? != baseline, flags
  }

  match gate_source.index_flag_records(debug_record("80000000")) {
    Ok(_) => assert false, "an unsupported flag was accepted"
    Err(cause) => assert "unsupported persistent" in cause.message, cause.message
  }

  for malformed in [
    b"file\0",
    b"file\0  ctime: 0:0\n",
    bytes.concat([debug_record("0"), b"next"]),
    bytes.concat([b"\0", debug_record("0")[4..]]),
  ] {
    match gate_source.index_flag_records(malformed) {
      Ok(_) => assert false, "malformed index debug output was accepted"
      Err(cause) => assert "Git index" in cause.message, cause.message
    }
  }
}

test test_an_index_stat_refresh_is_not_a_source_change_but_index_semantics_are { |ctx|
  let repo = committed(ctx, "index-semantics")?
  let tracked = fp"{repo}/tracked"
  fs.set_times(tracked, mtime_ns: fs.stat(tracked)?.mtime_ns + 2000000000)
  let before = snapshot(ctx, repo)?
  let _ = run.text git -C $repo status --short
  assert snapshot(ctx, repo)? == before
  for flag in ["assume-unchanged", "skip-worktree"] {
    git(repo, ["update-index", f"--{flag}", "tracked"])
    assert snapshot(ctx, repo)? != before, flag
    git(repo, ["update-index", f"--no-{flag}", "tracked"])
  }

  fp"{repo}/new\nfile".write("new\n")
  let untracked = snapshot(ctx, repo)?
  git(repo, ["add", "-N", "new\nfile"])
  assert snapshot(ctx, repo)? != untracked
  git(repo, ["reset", "-q", "HEAD", "--", "new\nfile"])
  fp"{repo}/new\nfile".remove()
  tracked.write("staged change\n")
  git(repo, ["add", "tracked"])
  tracked.write("original\n")
  assert snapshot(ctx, repo)? != before
}

# The Python reference refreshed the index between the two flag reads of one
# observation. What makes that safe is that every value read twice ignores the
# refresh, which this checks directly.
test test_a_stat_refresh_leaves_every_rechecked_value_unchanged { |ctx|
  let repo = committed(ctx, "refresh-recheck")?
  let tracked = fp"{repo}/tracked"
  fs.set_times(tracked, mtime_ns: fs.stat(tracked)?.mtime_ns + 2000000000)
  let flags = gate_source.index_flag_records(git_output(repo, ["ls-files", "--debug", "-z", "--"])?)?
  let stage = git_output(repo, ["ls-files", "--stage", "-z", "--"])?
  let observed = gate_source.capture(repo)?
  let index = fp"{repo}/.git/index"
  let index_before = fs.stat(index)?
  let _ = run.text git -C $repo status --short
  assert fs.stat(index)?.mtime_ns != index_before.mtime_ns or fs.stat(index)?.ino != index_before.ino, "the refresh rewrote the index"
  assert gate_source.index_flag_records(git_output(repo, ["ls-files", "--debug", "-z", "--"])?)? == flags
  assert git_output(repo, ["ls-files", "--stage", "-z", "--"])? == stage
  assert gate_source.capture(repo)? == observed
}

test test_unmerged_index_stages_reach_the_digest { |ctx|
  let repo = repository(ctx, "unmerged")?
  fp"{repo}/tracked".write("worktree\n")
  let contents = ["base", "ours", "theirs", "other"]
  let blobs = collect {
    for index in range(contents.len()) {
      let file = fp"{repo}/.git/blob-{index}"
      file.write(contents[index])
      yield (run.text git -C $repo hash-object -w $file).trim()
    }
  }
  set_stages(repo, [blobs[0], blobs[1], blobs[2]])
  let before = snapshot(ctx, repo)?
  set_stages(repo, [blobs[0], blobs[3], blobs[2]])
  assert snapshot(ctx, repo)? != before
}

test test_an_inherited_index_cannot_hide_a_tracked_ignored_file { |ctx|
  let repo = repository(ctx, "inherited-index")?
  fp"{repo}/.gitignore".write("tracked\n")
  fp"{repo}/tracked".write("original\n")
  git(repo, ["add", "-f", "tracked"])
  let index = fp"{repo.parent()}/empty-index"
  env ({GIT_INDEX_FILE: index.display()}) { run git -C $repo read-tree --empty }
  let overlay: Map[Str] = {GIT_INDEX_FILE: index.display()}
  let before = snapshot(ctx, repo, overlay:)?
  fp"{repo}/tracked".write("changed\n")
  assert snapshot(ctx, repo, overlay:)? != before
}

test test_git_overrides_do_not_change_discovery_or_revisions { |ctx|
  let repo = repository(ctx, "git-overrides")?
  fp"{repo}/.gitignore".write("ignored\n")
  fp"{repo}/tracked".write("original\n")
  git(repo, ["add", "."])
  git(repo, [@identity, "commit", "-qm", "fixture"])
  fp"{repo}/tracked".write("changed\n")
  fp"{repo}/untracked".write("new\n")
  fp"{repo}/ignored".write("ignored\n")
  let polluted: Map[Str] = {
    GIT_DIR: fp"{repo.parent()}/missing".display(),
    GIT_INDEX_FILE: fp"{repo.parent()}/missing-index".display(),
    GIT_CONFIG_COUNT: "1",
    GIT_CONFIG_KEY_0: "core.excludesFile",
    GIT_CONFIG_VALUE_0: fp"{repo}/tracked".display(),
  }
  for mode in ["--changed", "--commit", "--tree"] {
    let expected = observe(ctx, repo, [mode])?
    assert expected.status == 0, expected.stderr
    assert observe(ctx, repo, [mode], overlay: polluted)?.stdout == expected.stdout, mode
    if mode == "--changed" {
      assert set.from(expected.stdout.split("\0")[..-1]) == set.from(["tracked", "untracked"]), expected.stdout
    }
  }

  let head = (run.text git -C $repo rev-parse HEAD).trim()
  env (polluted) {
    assert gate_source.object_id(repo, "HEAD")? == head
    assert set.from(gate_source.changed_paths(repo)?.utf8()?.split("\0")[..-1]) == set.from(["tracked", "untracked"])
  }?
}

test test_changed_paths_reject_hidden_index_entries { |ctx|
  let repo = committed(ctx, "hidden-entries")?
  fp"{repo}/tracked".write("changed\n")
  let overlay: Map[Str] = {GIT_INDEX_FILE: fp"{repo.parent()}/foreign-index".display()}
  let changed = observe(ctx, repo, ["--changed"], overlay:)?
  assert changed.status == 0 and changed.stdout == "tracked\0", changed.stderr
  for flag in ["assume-unchanged", "skip-worktree"] {
    git(repo, ["update-index", f"--{flag}", "tracked"])
    refused(ctx, repo, flag, args: ["--changed"], overlay:)
    let rejected = observe(ctx, repo, ["--changed"], overlay:)?
    assert "'tracked'" in rejected.stderr, rejected.stderr
    assert rejected.stdout == "", rejected.stdout
    match gate_source.changed_paths(repo) {
      Ok(_) => assert false, f"{flag} was not refused in process"
      Err(cause) => assert flag in cause.message, cause.message
    }

    git(repo, ["update-index", f"--no-{flag}", "tracked"])
  }
}

test test_a_replace_ref_cannot_hide_staged_changes_or_change_the_head_tree { |ctx|
  let repo = committed(ctx, "replace-ref")?
  let head = (run.text git -C $repo rev-parse HEAD).trim()
  let head_tree = run.text git -C $repo rev-parse "HEAD^{tree}"
  fp"{repo}/tracked".write("staged\n")
  git(repo, ["add", "tracked"])
  let staged_tree = (run.text git -C $repo write-tree).trim()
  let replacement = (run.text git -C $repo @identity commit-tree $staged_tree -m replacement).trim()
  git(repo, ["replace", head, replacement])
  assert observe(ctx, repo, ["--changed"])?.stdout == "tracked\0"
  assert observe(ctx, repo, ["--tree"])?.stdout == head_tree
  assert gate_source.object_id(repo, "HEAD^{tree}")? == head_tree.trim()
}

test test_the_common_dir_is_the_linked_worktrees_under_git_overrides { |ctx|
  let repo = committed(ctx, "common-dir")?
  let linked = fp"{repo.parent()}/linked"
  git(repo, ["worktree", "add", "-q", "--detach", linked.display()])
  let overlay: Map[Str] = {
    GIT_DIR: fp"{repo.parent()}/foreign".display(),
    GIT_COMMON_DIR: fp"{repo.parent()}/other".display(),
  }
  let expected = fp"{repo}/.git".resolve()?
  assert observe(ctx, linked, ["--common-dir"], overlay:)?.stdout == f"{expected}\n"
  env (overlay) { assert gate_source.common_dir(linked)? == expected }?
}

test test_a_branch_advanced_in_another_worktree_does_not_change_the_digest { |ctx|
  let repo = fp"{test.temp_dir(ctx, name: "other-worktree")?}/repo"
  let linked = fp"{repo.parent()}/linked"
  run git init -q -b main $repo
  fp"{repo}/tracked".write("original\n")
  git(repo, ["add", "tracked"])
  git(repo, [@identity, "commit", "-qm", "fixture"])
  git(repo, ["-c", "branch.autoSetupMerge=always", "worktree", "add", "-q", "-b", "lane", linked.display(), "main"])
  let before = snapshot(ctx, linked)?
  fp"{repo}/other".write("other\n")
  git(repo, ["add", "other"])
  git(repo, [@identity, "commit", "-qm", "advance"])
  assert snapshot(ctx, linked)? == before
  fp"{linked}/tracked".write("edited\n")
  assert snapshot(ctx, linked)? != before
}

test test_submodule_changes_reach_the_digest { |ctx|
  let root = test.temp_dir(ctx, name: "submodule")?
  let child = fp"{root}/child"
  let parent = fp"{root}/parent"
  run git init -q $child
  run git init -q $parent
  fp"{child}/input".write("original\n")
  git(child, ["add", "input"])
  git(child, [@identity, "commit", "-qm", "fixture"])
  git(parent, ["-c", "protocol.file.allow=always", "submodule", "add", "-q", child.display(), "nested"])
  let before = snapshot(ctx, parent)?
  fp"{parent}/nested/input".write("changed\n")
  assert snapshot(ctx, parent)? != before
  fp"{parent}/nested/input".write("original\n")
  fp"{parent}/nested/untracked".write("new\n")
  assert snapshot(ctx, parent)? != before
  fp"{parent}/nested".rename(to: fp"{root}/parked")
  refused(ctx, parent, "source submodule is unavailable")
  fp"{parent}/replacement".mkdir()
  fp"{parent}/nested".symlink(to: p"replacement")
  # Newer Git refuses a symlinked submodule path inside `git status`, before
  # the observer checks the entry; either way the source is refused.
  let observed = observe(ctx, parent, [])?
  assert observed.status == 2, f"status {observed.status}: {observed.stdout}"
  let reason = observed.stderr
  assert "source submodule is not a directory" in reason or "not to be a symbolic link" in reason, reason
}

test test_the_observer_refuses_what_it_cannot_observe { |ctx|
  let repo = committed(ctx, "refusals")?
  refused(ctx, repo, "unsupported source inspection mode", args: ["--unknown"])
  refused(ctx, repo.parent(), "source inspection failed")
  let nested = fp"{repo}/nested"
  nested.mkdir()
  refused(ctx, nested, "source repository root is unavailable")
  let opaque = fp"{repo}/{b"opaque-\xff" as Path}"
  if opaque.write("") is Ok {
    refused(ctx, repo, "Git returned a path that is not UTF-8")
    opaque.remove()
  } else {
    assert system.uname()?.sysname == "Darwin", "only APFS rejects a non-UTF-8 filename"
  }
  # Git lists no untracked FIFO, but it lists the tracked path a FIFO replaced.
  fp"{repo}/tracked".remove()
  fs.mkfifo(fp"{repo}/tracked", 0o600)
  refused(ctx, repo, "unsupported source entry")
}
