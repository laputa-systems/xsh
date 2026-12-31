const REPO = "laputa-systems/xsh"
const SHA = "0123456789abcdef0123456789abcdef01234567"
const TEST = ".github/workflows/ci.yml"
const LINT = ".github/workflows/lint.yml"
type Repo = {full_name: Str}
type Row = {
  path: Str, head_sha: Str, head_branch: Str, event: Str, repository: Repo,
  head_repository: Repo?, run_number: Int, run_attempt: Int, status: Str, conclusion: Str?,
}
type Capture = {status: Status, stdout: Str, stderr: Str}
type Summary = {name: Str, status: Str, conclusion: Str}

pure row(path: Str, sha = SHA, branch = "master", event = "push", repo = REPO, head = REPO,
  number = 1, attempt = 1, status = "completed", conclusion: Str? = "success") -> Row {
  {path, head_sha: sha, head_branch: branch, event, repository: {full_name: repo},
    head_repository: {full_name: head}, run_number: number, run_attempt: attempt, status, conclusion}
}

# The first lookup answers "rows", and every later one "later" if that is given.
proc gate(ctx: TestContext, rows: List[Row], event = "workflow_run", summaries: List[Summary] = [], query_error = false,
  later: List[Row]? = null, attempts = 1) -> Result[Capture] {
  let root = test.temp_dir(ctx, name: "release-ci")?
  let fixture = fp"{root}/runs.json"
  let next = fp"{root}/later.json"
  let manual = fp"{root}/summaries.json"
  fixture.write(json.encode({total_count: rows.len(), workflow_runs: rows})?)
  let after = later ?? rows
  next.write(json.encode({total_count: after.len(), workflow_runs: after})?)
  manual.write(json.encode(summaries)?)
  fp"{root}/gh".write(r"""#!/bin/sh
case "$*" in
  "api --method GET repos/laputa-systems/xsh/actions/runs -f head_sha=0123456789abcdef0123456789abcdef01234567 -f branch=master -f event=push -f per_page=100")
    if [ "$QUERY_ERROR" = yes ]; then echo "fixture API failure" >&2; exit 69; fi
    cat "$RUNS_FIXTURE"
    cp "$NEXT_FIXTURE" "$RUNS_FIXTURE" ;;
  "run list --repo laputa-systems/xsh --commit 0123456789abcdef0123456789abcdef01234567 --limit 100 --json name,status,conclusion")
    cat "$MANUAL_FIXTURE" ;;
  *) echo "unexpected gh request: $*" >&2; exit 70 ;;
esac
""", mode: 0o755)
  let path = e"PATH"?
  let root_path = root.display()
  let script = fp"{fs.cwd()?}/dev/release_ci.xsh"
  env ({
    PATH: f"{root_path}:{path}",
    RUNS_FIXTURE: fixture.display(),
    NEXT_FIXTURE: next.display(),
    MANUAL_FIXTURE: manual.display(),
    QUERY_ERROR: if query_error { "yes" } else { "no" },
  }) {
    let result = run.capture --text $ctx.xsh_bin $script -- $REPO $SHA master $event Release $attempts 0
    {status: result.status, stdout: result.stdout, stderr: result.stderr}
  }
}

proc expect_waiting(output: Capture) {
  assert ! output.status.ok and output.stdout == ""
  assert "waiting for required CI" in output.stderr and "Lint" in output.stderr, output.stderr
}

test test_automatic_release_waits_for_lint_of_the_same_commit { |ctx|
  let running = [row(TEST), row(LINT, status: "in_progress", conclusion: null)]
  for early in [[row(TEST)], running] {
    expect_waiting(gate(ctx, early)?)
    expect_waiting(gate(ctx, early, attempts: 3)?)
    let green = gate(ctx, early, later: [row(TEST), row(LINT)], attempts: 2)?
    assert green.status.ok and green.stdout == "green\n", green.stderr
    let red = gate(ctx, early, later: [row(TEST), row(LINT, conclusion: "failure")], attempts: 3)?
    assert ! red.status.ok and "Lint did not pass" in red.stderr, red.stderr
  }

  let ready = gate(ctx, [row(LINT), row(TEST)])?
  assert ready.status.ok and ready.stdout == "green\n", ready.stderr
}

test test_automatic_release_requires_latest_canonical_push_runs_at_the_exact_sha { |ctx|
  let test_run = row(TEST)
  for wrong in [
    row(LINT, sha: "1111111111111111111111111111111111111111"),
    row(LINT, branch: "work"),
    row(LINT, event: "pull_request"),
    row(LINT, repo: "other/xsh"),
    row(LINT, head: "other/xsh"),
    row(".github/workflows/other.yml"),
  ] {
    expect_waiting(gate(ctx, [test_run, wrong])?)
  }

  let lint = row(LINT, number: 9)
  for newer in [
    row(LINT, number: 10, status: "in_progress", conclusion: null),
    row(LINT, number: 9, attempt: 2, status: "queued", conclusion: null),
  ] {
    expect_waiting(gate(ctx, [test_run, newer, lint])?)
  }
  for result in ["failure", "skipped", "neutral"] {
    let output = gate(ctx, [test_run, row(LINT, number: 10, conclusion: result), lint])?
    assert ! output.status.ok and output.stdout == ""
    assert "Lint did not pass" in output.stderr, output.stderr
  }

  let failed = gate(ctx, [test_run, lint], query_error: true)?
  assert ! failed.status.ok and failed.stdout == ""
  assert "cannot query exact Test and Lint: fixture API failure" in failed.stderr, failed.stderr
}

test test_manual_release_keeps_its_other_checks_and_requires_the_exact_pair { |ctx|
  let test_run = row(TEST)
  let summaries = [
    {name: "Test", status: "completed", conclusion: "success"},
    {name: "Lint", status: "completed", conclusion: "success"},
    {name: "Release", status: "queued", conclusion: "pending"},
    {name: "Release Darwin", status: "queued", conclusion: "pending"},
  ]
  let early = gate(ctx, [test_run], event: "workflow_dispatch", summaries:, later: [test_run, row(LINT)], attempts: 2)?
  assert ! early.status.ok and early.stdout == ""
  assert "waiting for required CI" in early.stderr, early.stderr

  let exact = [test_run, row(LINT)]
  let green = gate(ctx, exact, event: "workflow_dispatch", summaries:)?
  assert green.status.ok and green.stdout == "green\n", green.stderr
  let failing = [@summaries, {name: "Other required CI", status: "completed", conclusion: "failure"}]
  let red = gate(ctx, exact, event: "workflow_dispatch", summaries: failing)?
  assert ! red.status.ok and red.stdout == ""
  assert "red or incomplete CI: Other required CI" in red.stderr, red.stderr
}
