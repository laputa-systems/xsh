use stdlib.git

const IDENTITY = ["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false"]
const ABSENT = "0000000000000000000000000000000000000000"

proc initialized(root: Path, format = "sha1") [fs, process, error] {
  root.mkdir()
  run git -C $root init -q -b main f"--object-format={format}"
  Ok()
}

proc committed(root: Path, message: Str) [process, error] -> Result[Str, Error] {
  run git -C $root add -A
  run git -C $root @IDENTITY commit -q --allow-empty -m $message
  Ok((run.text git -C $root rev-parse HEAD).trim())
}

proc blob(root: Path, content: Bytes) [process, error] -> Result[Str, Error] {
  Ok((run.text git -C $root hash-object -w --stdin < $content).trim())
}

proc tree_of(root: Path, rows: List[Bytes]) [process, error] -> Result[Str, Error] {
  let listing = bytes.concat([bytes.concat([entry, b"\0"]) for entry in rows])
  Ok((run.text git -C $root mktree -z < $listing).trim())
}

pure row(mode: Str, kind: Str, id: Str, name: Bytes) -> Bytes {
  bytes.concat([bytes.from_text(f"{mode} {kind} {id}\t"), name])
}

test test_git_trees_keep_every_name_and_kind_in_both_object_formats { |ctx|
  for format in ["sha1", "sha256"] {
    let root = ctx.temp_root / format
    initialized(root, format)
    let first = blob(root, b"first\n")?
    let second = blob(root, b"\0\xff\n\n")?
    let empty = blob(root, b"")?
    let link = blob(root, b"a b")?
    let commit = committed(root, "base")?
    let id = tree_of(
      root,
      [
        row("100644", "blob", first, b"a b"),
        row("100755", "blob", second, b"line\nbreak\ttab"),
        row("100644", "blob", empty, b"empty"),
        row("120000", "blob", link, b"link"),
        row("160000", "commit", commit, b"module"),
        row("100644", "blob", first, b"caf\xe9"),
      ],
    )?

    let found = git.tree(root, id)?
    assert found.undecodable == [b"caf\xe9"]
    assert found.entries == [
      git.TreeEntry(path: "a b", object_id: first, kind: .Blob, executable: false),
      git.TreeEntry(path: "empty", object_id: empty, kind: .Blob, executable: false),
      git.TreeEntry(path: "line\nbreak\ttab", object_id: second, kind: .Blob, executable: true),
      git.TreeEntry(path: "link", object_id: link, kind: .Symlink, executable: false),
      git.TreeEntry(path: "module", object_id: commit, kind: .Gitlink, executable: false),
    ]

    let contents = git.read_blobs(root, [second, first, empty, first])?
    assert contents == {[first]: b"first\n", [second]: b"\0\xff\n\n", [empty]: b""}
    assert git.blob_sizes(root, [first, second, empty])? == {[first]: 6, [second]: 4, [empty]: 0}

    run git -C $root read-tree $id
    let listed = git.files(root)?
    assert listed.undecodable == [b"caf\xe9"]
    assert listed.paths == ["a b", "empty", "line\nbreak\ttab", "link", "module"]
    assert git.files(root, ["--", "e*"])? == git.Names(paths: ["empty"], undecodable: [])
  }
}

test test_git_objects_are_named_by_full_ids_and_have_the_expected_kind { |ctx|
  let root = ctx.temp_root / "repository"
  initialized(root)
  let commit = committed(root, "base")?
  for wrong in ["HEAD", "--help", commit[..12], commit + "\n"] {
    assert git.read_blobs(root, [wrong]) is Err(git.GitError.InvalidObject {..})
    assert git.blob_sizes(root, [wrong]) is Err(git.GitError.InvalidObject {..})
    assert git.fetch_blobs(root, [wrong]) is Err(git.GitError.InvalidObject {..})
    assert git.tree(root, wrong) is Err(git.GitError.InvalidObject {..})
  }

  assert git.read_blobs(root, [commit]) is Err(git.GitError.Malformed {..})
  assert git.blob_sizes(root, [commit]) is Err(git.GitError.Malformed {..})
  assert git.tree(root, ABSENT) is Err(git.GitError.Failed {..})
  if let Err(git.GitError.Missing {object}) = git.read_blobs(root, [ABSENT]) {
    assert object == ABSENT
  } else {
    fail "an absent object was read"
  }

  assert git.blob_sizes(root, [ABSENT])?.is_empty()
  assert git.read_blobs(root, [])?.is_empty()
  assert git.fetch_blobs(root, [])?
  assert ! git.fetch_blobs(root, [ABSENT])?
}

test test_git_reads_a_partial_clone_without_fetching_until_asked { |ctx|
  let source = ctx.temp_root / "source"
  initialized(source)
  run git -C $source config uploadpack.allowFilter true
  run git -C $source config uploadpack.allowAnySHA1InWant true
  (source / "file").write("content")
  let commit = committed(source, "base")?
  let root = ctx.temp_root / "partial"
  run git clone -q --filter=blob:none --no-checkout f"file://{source}" $root

  assert git.commit_id(root, "refs/remotes/origin/HEAD")? == commit
  let id = git.tree(root, commit)?.entries[0].object_id
  assert git.blob_sizes(root, [id])?.is_empty()
  assert git.read_blobs(root, [id]) is Err(git.GitError.Missing {..})
  let refs = git.text(root, ["for-each-ref"])?
  assert git.fetch_blobs(root, [id])?
  assert git.read_blobs(root, [id])? == {[id]: b"content"}
  assert git.text(root, ["for-each-ref"])? == refs
}

test test_git_ancestry_and_revisions_tell_no_from_failure { |ctx|
  let root = ctx.temp_root / "repository"
  initialized(root)
  let base = committed(root, "base")?
  let next = committed(root, "next")?
  run git -C $root checkout -q --orphan other
  let other = committed(root, "other")?
  assert git.is_ancestor(root, base, next)?
  assert git.is_ancestor(root, base, base)?
  assert ! git.is_ancestor(root, next, base)?
  assert ! git.is_ancestor(root, base, other)?
  assert git.is_ancestor(root, ABSENT, base) is Err(git.GitError.Failed {..})
  assert git.commit_id(root, "main")? == next
  assert git.commit_id(root, "--all") is Err(git.GitError.Failed {..})
  assert git.commit_id(root, "HEAD^{tree}") is Err(git.GitError.Failed {..})
  let broken = ctx.temp_root / "broken"
  broken.mkdir()
  (broken / ".git").write("gitdir: absent\n")
  assert git.commit_id(broken, "HEAD") is Err(git.GitError.Failed {..})
}

test test_git_lists_worktrees_with_their_state { |ctx|
  let root = ctx.temp_root.resolve()? / "main"
  initialized(root)
  let head = committed(root, "base")?
  let linked = ctx.temp_root.resolve()? / "linked\ntree"
  let loose = ctx.temp_root.resolve()? / "loose"
  run git -C $root worktree add -q -b topic/one $linked
  run git -C $root worktree add -q --detach $loose
  run git -C $root worktree lock --reason "in use" $loose
  let expected = [
    git.Worktree(
      path: root,
      head:,
      branch: "refs/heads/main",
      detached: false,
      bare: false,
      locked: null,
      prunable: null,
    ),
    git.Worktree(
      path: linked,
      head:,
      branch: "refs/heads/topic/one",
      detached: false,
      bare: false,
      locked: null,
      prunable: null,
    ),
    git.Worktree(path: loose, head:, branch: null, detached: true, bare: false, locked: "in use", prunable: null),
  ]
  let listed = git.worktrees(root)?
  assert listed[0] == expected[0]
  assert listed.len() == 3 and expected[1] in listed and expected[2] in listed
  assert git.commit_id(loose, "HEAD")? == head
  linked.remove()
  assert [tree.path for tree in git.worktrees(root)? if tree.prunable != null] == [linked]

  let bare = ctx.temp_root.resolve()? / "bare.git"
  run git clone -q --bare $root $bare
  assert git.worktrees(bare)? == [
    git.Worktree(path: bare, head: null, branch: null, detached: false, bare: true, locked: null, prunable: null),
  ]
  assert git.tree(bare, head)? == git.Tree(entries: [], undecodable: [])
}

test test_git_ignores_variables_that_name_another_repository { |ctx|
  let root = ctx.temp_root / "mine"
  let hostile = ctx.temp_root / "hostile"
  initialized(root)
  initialized(hostile)
  (root / "mine").write("mine")
  (hostile / "hostile").write("hostile")
  let mine = committed(root, "mine")?
  let _ = committed(hostile, "hostile")?
  let aimed = {
    GIT_DIR: f"{hostile}/.git",
    GIT_WORK_TREE: f"{hostile}",
    GIT_COMMON_DIR: f"{hostile}/.git",
    GIT_INDEX_FILE: f"{hostile}/.git/index",
    GIT_OBJECT_DIRECTORY: f"{hostile}/.git/objects",
    GIT_ALTERNATE_OBJECT_DIRECTORIES: f"{hostile}/.git/objects",
    GIT_NAMESPACE: "hostile",
  }
  env (aimed) {
    assert (run.text git rev-parse HEAD).trim() != mine
    assert git.commit_id(root, "HEAD")? == mine
    assert git.text(root, ["rev-parse", "HEAD"])?.trim() == mine
    assert git.files(root)?.paths == ["mine"]
    assert [entry.path for entry in git.tree(root, mine)?.entries] == ["mine"]
  }?
}

test test_git_output_passes_input_and_chosen_variables_and_reports_failure { |ctx|
  let root = ctx.temp_root / "repository"
  initialized(root)
  (root / "file").write("content")
  let _ = committed(root, "base")?
  let index = ctx.temp_root / "scratch-index"
  let _ = git.output(root, ["read-tree", "--empty"], variables: [f"GIT_INDEX_FILE={index}"])?
  assert index.exists()?
  assert git.files(root)?.paths == ["file"]
  let id = git.text(root, ["hash-object", "--stdin"], input: b"content")?.trim()
  assert git.text(root, ["cat-file", "blob", id])? == "content"
  assert git.output(root, ["cat-file", "blob", blob(root, b"\xff")?])? == b"\xff"
  assert git.text(root, ["cat-file", "blob", blob(root, b"\xff")?]) is Err(_)
  if let Err(git.GitError.Failed {code, message}) = git.output(root, ["rev-parse", "--verify", "absent"]) {
    assert code == 128
    assert message.starts_with("git rev-parse --verify failed: fatal:")
  } else {
    fail "a failing command was accepted"
  }
}

test test_git_refuses_answers_that_cannot_be_right { |ctx|
  let bin = ctx.temp_root / "bin"
  bin.mkdir()
  let answer = ctx.temp_root / "answer"
  (bin / "git").write(f"#!/bin/sh\ncat '{answer}'\n", mode: 0o755)
  let id = "0123456789012345678901234567890123456789"
  let blob_rows = [
    b"",
    b"incomplete",
    b"0123456789012345678901234567890123456789 blob -1\n",
    b"0123456789012345678901234567890123456789 blob 4\nabc\n",
    b"0123456789012345678901234567890123456789 blob 3\nabcX",
    b"0123456789012345678901234567890123456789 blob 0\n\nmore",
    b"0123456789012345678901234567890123456789 blob 9223372036854775807\n\n",
    b"1123456789012345678901234567890123456789 blob 0\n\n",
  ]
  let size_rows = [
    b"",
    b"0123456789012345678901234567890123456789 blob 1",
    b"0123456789012345678901234567890123456789 blob -1\n",
    b"0123456789012345678901234567890123456789 tree 1\n",
  ]
  let tree_rows = [
    b"100644 blob 0123456789012345678901234567890123456789\tcut",
    b"broken\0",
    b"100644 blob\tpath\0",
    b"100644 blob ABC\tpath\0",
    b"100600 blob 0123456789012345678901234567890123456789\tpath\0",
  ]
  env ({PATH: f"{bin}:{env.get("PATH")?}"}) {
    for data in blob_rows {
      answer.write(data)
      assert git.read_blobs(ctx.temp_root, [id]) is Err(git.GitError.Malformed {..})
    }

    for data in size_rows {
      answer.write(data)
      assert git.blob_sizes(ctx.temp_root, [id]) is Err(git.GitError.Malformed {..})
    }

    for data in tree_rows {
      answer.write(data)
      assert git.tree(ctx.temp_root, id) is Err(git.GitError.Malformed {..})
    }

    for data in [b"HEAD x\0\0", b"worktree /a\0HEAD x\0"] {
      answer.write(data)
      assert git.worktrees(ctx.temp_root) is Err(git.GitError.Malformed {..})
    }

    answer.write("ABC\n")
    assert git.commit_id(ctx.temp_root, "HEAD") is Err(git.GitError.Malformed {..})
  }?
}

test test_git_untrusted_gets_only_a_chosen_environment_and_limits { |ctx|
  let bin = ctx.temp_root / "bin"
  bin.mkdir()
  (bin / "git").write(
    r"""#!/bin/sh
printf '%s\n' "$@" >&2
env
ulimit -v
cat
exit ${CODE:-0}
""",
    mode: 0o755,
  )
  env ({PATH: f"{bin}:{env.get("PATH")?}", SECRET: "leaked", GIT_DIR: "/elsewhere", GIT_CONFIG_GLOBAL: "/mine"}) {
    let seen = git.untrusted(ctx.temp_root, ["status"], variables: ["TMPDIR=/scratch=1"], input: b"asked")?.utf8()?.lines()
    for expected in [
      "TMPDIR=/scratch=1",
      "GIT_ALLOC_LIMIT=128m",
      "GIT_CONFIG_GLOBAL=/dev/null",
      "GIT_CONFIG_NOSYSTEM=1",
      "GIT_NO_LAZY_FETCH=1",
      "asked",
    ] {
      assert expected in seen, f"{expected} is not in {seen.join(" ")}"
    }
    assert [line for line in seen if line.starts_with("SECRET=") or line.starts_with("GIT_DIR=")].is_empty()
    if system.uname()?.sysname == "Linux" { assert "4194304" in seen }

    let named = git.untrusted(ctx.temp_root, ["status"], variables: ["GIT_CONFIG_GLOBAL=/chosen"])?.utf8()?.lines()
    assert "GIT_CONFIG_GLOBAL=/chosen" in named
    if let Err(git.GitError.Failed {code, message}) = git.untrusted(ctx.temp_root, ["status"], variables: ["CODE=7"]) {
      assert code == 7 and "core.fsmonitor=false" in message, message
    } else {
      fail "a failing command was accepted"
    }
    assert git.untrusted(ctx.temp_root, ["status"], variables: ["CODE"]) is Err(git.GitError.Malformed {..})

    (bin / "git").write("#!/bin/sh\nhead -c 67108864 /dev/zero\n", mode: 0o755)
    assert git.untrusted(ctx.temp_root, ["status"])?.len() == 64MiB
    (bin / "git").write("#!/bin/sh\nhead -c 67108865 /dev/zero\n", mode: 0o755)
    assert git.untrusted(ctx.temp_root, ["status"]) is Err(ProcessError.CaptureLimit {..})
    (bin / "git").write("#!/bin/sh\nexec sleep 60\n", mode: 0o755)
    assert git.untrusted(ctx.temp_root, ["status"], timeout: 100ms) is Err(ProcessError.Timeout {..})
  }?
}

test test_git_untrusted_reads_a_repository_without_its_monitor { |ctx|
  let root = ctx.temp_root / "repository"
  initialized(root)
  (root / "file").write("content")
  let base = committed(root, "base")?
  let monitor = ctx.temp_root / "monitor"
  let ran = ctx.temp_root / "ran"
  monitor.write(f"#!/bin/sh\ntouch '{ran}'\n", mode: 0o755)
  run git -C $root config core.fsmonitor $monitor
  assert git.untrusted(root, ["rev-parse", "HEAD"])? == bytes.from_text(base + "\n")
  assert git.untrusted(root, ["status", "--porcelain"])? == b""
  assert ! ran.exists()?
  assert git.untrusted(root, ["cat-file", "--batch-check=%(objecttype)"], input: bytes.from_text(base + "\n"))? == b"commit\n"
}
