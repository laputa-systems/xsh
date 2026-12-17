proc git_text(root: Path, words: List[Str]) [process, error] -> Result[Str, Error] {
  (run.text git -C $root @words).trim()
}

proc commit(root: Path, filename: Str, content: Str, message: Str) [fs, process, error] -> Result[Str, Error] {
  fp"{root}/{filename}".write(content)
  run git -C $root add $filename
  run git -C $root commit -qm $message
  git_text(root, ["rev-parse", "HEAD"])
}

test test_batch_rebases_skips_conflicts_and_exclusions_without_pushing { |ctx|
  let root = test.temp_dir(ctx, name: "pr-batch")?
  let remote = fp"{root}/remote.git"
  let repo = fp"{root}/repo"
  let tools = fp"{root}/tools"
  tools.mkdir()
  run git init --bare -q $remote
  run git init -q $repo
  run git -C $repo config user.name Tester
  run git -C $repo config user.email "tester@example.test"
  let original = commit(repo, "conflict", "original\n", "original")?
  let base = commit(repo, "conflict", "base\n", "base")?
  run git -C $repo worktree add -q --detach fp"{root}/first" $original
  let first = commit(fp"{root}/first", "first", "first\n", "first")?
  run git -C $repo update-ref refs/fixture/first $first
  run git -C $repo worktree add -q --detach fp"{root}/conflicting" $original
  let conflicting = fp"{root}/conflicting"
  let second = commit(conflicting, "conflict", "other\n", "conflicting")?
  run git -C $repo update-ref refs/fixture/conflict $second
  run git -C $repo worktree add -q --detach fp"{root}/excluded" $original
  let excluded = commit(fp"{root}/excluded", "excluded", "excluded\n", "excluded")?
  run git -C $repo update-ref refs/fixture/excluded $excluded
  run git -C $repo worktree add -q --detach fp"{root}/fourth" $original
  let fourth = commit(fp"{root}/fourth", "fourth", "fourth\n", "fourth")?
  run git -C $repo update-ref refs/fixture/fourth $fourth
  run git -C $remote fetch -q $repo refs/heads/*:refs/heads/* refs/fixture/first:refs/pull/1/head refs/fixture/conflict:refs/pull/2/head refs/fixture/excluded:refs/pull/3/head refs/fixture/fourth:refs/pull/4/head
  run git -C $repo remote add origin $remote
  fp"{tools}/gh".write("""#!/bin/sh
printf '%s\\n' '[{"number":4,"headRefName":"fourth","headRepositoryOwner":{"id":"id","login":"owner"},"isDraft":false,"labels":[]},{"number":2,"headRefName":"conflict","headRepositoryOwner":{"id":"id","login":"owner"},"isDraft":false,"labels":[]},{"number":3,"headRefName":"excluded","headRepositoryOwner":{"id":"id","login":"owner"},"isDraft":false,"labels":[]},{"number":1,"headRefName":"first","headRepositoryOwner":{"id":"id","login":"owner"},"isDraft":false,"labels":[]},{"number":5,"headRefName":"draft","headRepositoryOwner":{"login":"owner"},"isDraft":true,"labels":[]},{"number":6,"headRefName":"held","headRepositoryOwner":{"login":"owner"},"isDraft":false,"labels":[{"name":"do-not-merge"}]},{"number":7,"headRefName":"custom","headRepositoryOwner":{"login":"owner"},"isDraft":false,"labels":[{"name":"hold"}]},{"number":8,"headRefName":"excluded-again","headRepositoryOwner":{"login":"owner"},"isDraft":false,"labels":[]}]'
""", mode: 0o755)
  let git = process.which("git")?
  let calls = fp"{root}/calls"
  fp"{tools}/git".write(f"""#!/bin/sh
if [ "$3" = push ]; then
  printf 'git %s\\n' "$*" >> "$CALLS"
  exit 0
fi
exec "{git}" "$@"
""", mode: 0o755)
  let previous_path = env.get("PATH")?
  let script = fp"{fs.cwd()?}/dev/pr_batch.xsh"
  let result = cd (repo) { env ({PATH: f"{tools}:{previous_path}", CALLS: calls.display()}) {
    run.capture --text $ctx.xsh_bin $script -- --base $base --exclude 3 8 --skip-label hold
  }? }?
  assert result.status.ok, result.stderr
  assert "1\tincluded" in result.stdout
  assert "2\tskipped\tconflict" in result.stdout
  assert "3\tskipped\texcluded" in result.stdout
  assert "4\tincluded" in result.stdout
  assert "5\tskipped\tdraft" in result.stdout
  assert "6\tskipped\tlabel" in result.stdout
  assert "7\tskipped\tlabel" in result.stdout
  assert "8\tskipped\texcluded" in result.stdout
  let branch = result.stdout.split("branch: ")[1].trim()
  let subject = git_text(repo, ["log", "-1", "--format=%s", branch])?
  assert subject == "Merge pull request #4 from owner/fourth"
  let parents = git_text(repo, ["rev-list", "--parents", "-n", "1", branch])?.split(" ")
  assert parents.len() == 3
  let rebased_parent = git_text(repo, ["rev-parse", f"{parents[2]}^"])?
  assert rebased_parent == parents[1]
  assert git_text(repo, ["log", "-1", "--format=%s", parents[1]])? == "Merge pull request #1 from owner/first"
  let first_parents = git_text(repo, ["rev-list", "--parents", "-n", "1", parents[1]])?.split(" ")
  assert first_parents.len() == 3
  assert first_parents[1] == base
  assert git_text(repo, ["rev-parse", f"{first_parents[2]}^"])? == base
  let remote_heads = git_text(remote, ["for-each-ref", "--format=%(refname)", "refs/heads/integrate/"])?
  assert remote_heads == ""
  assert ! calls.exists()?
  fp"{tools}/gh".write("""#!/bin/sh
printf 'gh %s\\n' "$*" >> "$CALLS"
if [ "$1" = pr ]; then
  printf '%s\\n' '[{"number":1,"headRefName":"first","headRepositoryOwner":{"login":"owner"},"isDraft":false,"labels":[]},{"number":4,"headRefName":"fourth","headRepositoryOwner":{"login":"owner"},"isDraft":false,"labels":[]}]'
fi
""", mode: 0o755)
  let pushed = cd (repo) { env ({PATH: f"{tools}:{previous_path}", CALLS: calls.display()}) {
    run.capture --text $ctx.xsh_bin $script -- --base $base --push 1
  }? }?
  assert pushed.status.ok, pushed.stderr
  assert "1\tincluded" in pushed.stdout
  assert "4\tincluded" not in pushed.stdout
  let pushed_branch = pushed.stdout.split("branch: ")[1].trim()
  let observed = calls.read_text()?
  assert f"refs/heads/{pushed_branch}:refs/heads/{pushed_branch}" in observed
  assert f"gh workflow run ci.yml --ref {pushed_branch}" in observed
  assert f"gh workflow run lint.yml --ref {pushed_branch}" in observed
}
