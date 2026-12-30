use ci_changes as changes

const REPO = "o/r"
const WORKFLOW = ".github/workflows/ci.yml"
const OTHER_WORKFLOW = ".github/workflows/lint.yml"
const T1 = "2026-12-19T01:00:00Z"
const T2 = "2026-12-19T02:00:00Z"
const T3 = "2026-12-19T03:00:00Z"
const BEFORE = "1111111111111111111111111111111111111111"
type Capture = {status: Status, stdout: Str, stderr: Str}
## A push that a fake run lookup answers for, and what the run lookup returned for the tip it replaced.
type Refusal = {label: Str, before: Str, rows: List[changes.RunRow], tip: Str}
## A merge commit of a branch into main, checked out, with the commit it replaced.
type Checkout = {root: Path, merge: Str, base: Str, head: Str}

proc real_table() [fs, error] -> Result[changes.Table] {
  changes.parse_table(fp"{fs.cwd()?}/dev/ci-changed-paths.txt".read_text()?)
}

# The groups the real table gives a change of exactly these paths, as lines.
proc lines(paths: List[Str]) [fs, error] -> Result[List[Str]] {
  Ok(changes.report(real_table()?, paths))
}

proc expect_test(paths: List[Str], want: Bool) [fs, error] {
  let got = lines(paths)?
  assert got == [f"test={want}"], f"{paths.join(" ")}: {got.join(" ")}"
}

test test_prose_and_tickets_run_nothing {
  for paths in [
    ["work/tickets/XSH-1.json"],
    ["docs/roadmap.md"],
    ["docs/rfc/XSH-1-idea.md"],
    ["docs/reviews/2026-12-01-review.md"],
    ["docs/measurements/perf.md"],
    ["docs/design/notes.md"],
    ["work/tickets/XSH-1.json", "docs/roadmap.md", "docs/rfc/XSH-1-idea.md"],
    [],
  ] {
    expect_test(paths, false)
  }
}

test test_test_inputs_and_unnamed_paths_run_everything {
  for paths in [
    ["src/lib.rs"],
    ["crates/xsht/src/cli.rs"],
    ["core/tests/test-ls.xsh"],
    ["formal/Xsh/Syntax/Grammar/Productions.lean"],
    ["formal/corpus/typing.json"],
    ["tests/xsh/xsht-help.xsh"],
    ["Cargo.lock"],
    ["Cargo.toml"],
    ["rust-toolchain.toml"],
    ["Makefile"],
    ["Dockerfile.test"],
    ["xsht-config.ini"],
    [".cargo/config.toml"],
    ["AGENTS.md"],
    ["README.md"],
    ["xsh-lean.md"],
    ["docs/SPEC.md"],
    ["docs/TESTING.md"],
    ["docs/SPEC-INTERACTIVE.md"],
    ["docs/DESIGN.md"],
    ["docs/user-tour.md"],
    ["docs/user-tour.html"],
    ["docs/getting-started.md"],
    ["docs/templates/SPEC.md"],
    ["docs/snippets/spec/01-fragment.xsh"],
    ["docs/snippets/tour/project/xsht-config.ini"],
    ["docs/rfc/new-tool.xsh"],
    ["docs/measurements/perf.json"],
    ["docs/new-page.md"],
    ["examples/streams.xsh"],
    ["showcase/tokei.xsh"],
    ["bench/stdlib-port/README.md"],
    ["brand-new-file.xyz"],
    ["tests/fixtures/sp ace/a b.txt"],
  ] {
    expect_test(paths, true)
  }
}

test test_the_workflows_the_table_and_the_filter_run_everything {
  for paths in [
    [".github/workflows/ci.yml"],
    [".github/workflows/lint.yml"],
    [".github/workflows/release.yml"],
    [".github/tools.lock.json"],
    [".github/forge.env"],
    ["dev/ci-changed-paths.txt"],
    ["dev/ci_changes.xsh"],
    ["dev/tests/test-ci-changes.xsh"],
    ["dev/ci_reuse.xsh"],
    ["dev/ci-timings.json"],
    ["dev/bootstrap/xsh-runtime.lock"],
  ] {
    expect_test(paths, true)
  }
}

test test_prose_with_one_source_file_runs_everything {
  expect_test(["work/tickets/XSH-1.json", "docs/roadmap.md", "src/lib.rs"], true)
}

test test_every_document_a_script_or_test_names_is_not_skipped {
  # The dev scripts and the checks below name these documents, so no rule may skip them.
  let table = real_table()?
  for path in ["docs/SPEC.md", "docs/TESTING.md", "docs/SPEC-INTERACTIVE.md", "docs/DESIGN.md", "docs/user-tour.md", "docs/getting-started.md", "docs/agent-context.md", "AGENTS.md", "README.md", "xsh-lean.md", "formal/README.md", "formal/SPEC-PLAN.md"] {
    assert changes.groups_of(table, path) == ["test"], path
  }
}

test test_a_pattern_matches_runs_of_characters_across_directories {
  assert changes.glob_matches("TODO.md", "TODO.md")
  assert ! changes.glob_matches("TODO.md", "docs/TODO.md")
  assert changes.glob_matches("docs/rfc/*.md", "docs/rfc/a.md")
  assert changes.glob_matches("docs/rfc/*.md", "docs/rfc/sub/a.md")
  assert ! changes.glob_matches("docs/rfc/*.md", "docs/rfc/a.mdx")
  assert ! changes.glob_matches("docs/rfc/*.md", "docs/rfcs/a.md")
  assert ! changes.glob_matches("docs/rfc/*.md", "docs/rfc/.md.x")
  assert changes.glob_matches("*", "")
  assert changes.glob_matches("*", "any/path")
  assert changes.glob_matches("a*b*c", "abc")
  assert changes.glob_matches("a*b*c", "aXbYc")
  assert changes.glob_matches("a*b*c", "abbc")
  assert ! changes.glob_matches("a*b*c", "ab")
  assert ! changes.glob_matches("a*b*c", "acb")
  assert ! changes.glob_matches("ab*ba", "aba")
  assert changes.glob_matches("ab*ba", "abba")
  assert changes.glob_matches(".github/**", ".github/workflows/ci.yml")
  assert ! changes.glob_matches(".github/**", "xgithub/a")
  assert changes.glob_matches("*/Cargo.toml", "crates/a/Cargo.toml")
  assert changes.glob_matches("a.b", "a.b")
  assert ! changes.glob_matches("a.b", "aXb")
}

const TWO = """
  @groups app site
  app/* app   # a comment
  site/* site
  notes/keep.md app,site
  notes/* -
  """

pure two(paths: List[Str]) -> Result[List[Str]] {
  Ok(changes.report(changes.parse_table(TWO)?, paths))
}

test test_groups_apply_by_list_and_the_first_match_wins {
  assert two(["app/a"])? == ["app=true", "site=false"]
  assert two(["site/a"])? == ["app=false", "site=true"]
  assert two(["notes/other.md"])? == ["app=false", "site=false"]
  assert two(["notes/keep.md"])? == ["app=true", "site=true"]
  assert two(["app/a", "site/b"])? == ["app=true", "site=true"]
  assert two(["other"])? == ["app=true", "site=true"]
  assert two([])? == ["app=false", "site=false"]
}

test test_a_malformed_table_is_rejected_with_its_line {
  assert changes.parse_table("") is Err(_)
  assert changes.parse_table("# only a comment\n") is Err(_)
  assert changes.parse_table("x/* a\n") is Err(_)
  assert changes.parse_table("@groups a\nx/* b\n") is Err(_)
  assert changes.parse_table("@groups a\nx/* a extra\n") is Err(_)
  assert changes.parse_table("@groups a\nx/*\n") is Err(_)
  assert changes.parse_table("@groups\nx/* a\n") is Err(_)
  assert changes.parse_table("@groups a\n@groups b\n") is Err(_)
  assert changes.parse_table("@groups a\nx/?.md a\n") is Err(_)
  assert changes.parse_table("@groups a\nx/[ab].md a\n") is Err(_)
  assert changes.parse_table("@groups a\nx/* a,b\n") is Err(_)
  assert changes.parse_table("@groups a b\nx/* a,b\ny/* *\nz/* -\n") is Ok(_)
}

test test_the_events_and_refs_a_run_can_be_diffed_from {
  let merged = changes.event_of("pull_request")
  let push = changes.event_of("push")
  let branch = changes.ref_kind("refs/heads/master")
  let tag = changes.ref_kind("refs/tags/v1")
  assert changes.plan(merged, branch, "", true, BEFORE) == .BaseOfMerge
  assert changes.plan(merged, changes.ref_kind("refs/pull/7/merge"), "", true, BEFORE) == .BaseOfMerge
  assert changes.plan(merged, branch, "", false, BEFORE) == changes.RunAll(.NotAMergeCommit)
  assert changes.plan(push, branch, BEFORE, false, BEFORE) == changes.PushedOnto(BEFORE)
  assert changes.plan(push, changes.ref_kind("refs/heads/lane"), BEFORE, true, BEFORE) == changes.PushedOnto(BEFORE)
  assert changes.plan(push, tag, BEFORE, false, BEFORE) == changes.RunAll(.NotABranchUpdate("refs/tags/v1"))
  assert changes.plan(push, changes.ref_kind(""), BEFORE, false, BEFORE) == changes.RunAll(.NotABranchUpdate(""))
  assert changes.plan(push, branch, "", false, BEFORE) == changes.RunAll(.NotOnTheReplacedTip)
  assert changes.plan(push, branch, "2222222222222222222222222222222222222222", false, BEFORE) == changes.RunAll(.NotOnTheReplacedTip)
  assert changes.plan(push, branch, BEFORE, false, null) == changes.RunAll(.NoParent)
  for name in ["workflow_dispatch", "schedule", "workflow_call", ""] {
    assert changes.plan(changes.event_of(name), branch, BEFORE, true, BEFORE) == changes.RunAll(.NoBase(name))
  }
}

pure run_row(path = WORKFLOW, status = "completed", conclusion: Str? = "success", number = 1, attempt = 1) -> changes.RunRow {
  {path: path, status: status, conclusion: conclusion, run_number: number, run_attempt: attempt}
}

pure passed(rows: List[changes.RunRow]) -> Bool {
  changes.newest_passed([changes.run_of(row) for row in rows], WORKFLOW)
}

test test_only_the_newest_completed_success_of_this_workflow_counts {
  assert passed([run_row()])
  assert ! passed([])
  assert ! passed([run_row(conclusion: "failure")])
  assert ! passed([run_row(conclusion: "cancelled")])
  assert ! passed([run_row(conclusion: "skipped")])
  assert ! passed([run_row(status: "in_progress", conclusion: null)])
  assert ! passed([run_row(path: OTHER_WORKFLOW)])
  assert ! passed([run_row(number: 2, conclusion: "failure"), run_row(number: 1)])
  assert ! passed([run_row(number: 1), run_row(number: 2, conclusion: "failure")])
  assert passed([run_row(number: 2), run_row(number: 1, conclusion: "failure")])
  assert passed([run_row(number: 3, attempt: 2), run_row(number: 3, attempt: 1, conclusion: "failure")])
  assert ! passed([run_row(number: 3, attempt: 2, conclusion: "failure"), run_row(number: 3, attempt: 1)])
  assert passed([run_row(number: 3, attempt: 1, conclusion: "failure"), run_row(number: 3, attempt: 2)])
  assert passed([run_row(path: OTHER_WORKFLOW, number: 9, conclusion: "failure"), run_row(number: 1)])
}

pure verdicts(entries: List[Str], skipped_ok: Bool) -> Result[List[Str]] {
  Ok(changes.problems([changes.parse_job(entry)? for entry in entries], skipped_ok))
}

test test_a_check_passes_on_success_and_on_a_skip_only_when_the_filter_asked {
  assert verdicts(["changes=success", "build=success", "test=success"], false)? == []
  assert verdicts(["changes=success", "build=skipped", "test=skipped"], true)? == []
  assert verdicts(["changes=success", "build=skipped"], false)?.len() == 1
  assert verdicts(["build=failure"], true)?.len() == 1
  assert verdicts(["build=cancelled"], true)?.len() == 1
  assert verdicts(["build="], true)?.len() == 1
  assert verdicts(["build=timed_out"], true)?.len() == 1
  assert verdicts(["build=success", "test=failure"], true)?.len() == 1
  assert verdicts(["changes=failure", "build=skipped", "test=skipped"], true)?.len() == 1
  assert verdicts([], true)?.len() == 1
  for entry in ["", "build", "=success"] {
    assert changes.parse_job(entry) is Err(_), entry
  }
}

proc git(root: Path, ...arguments: List[Str]) -> Result[Str] {
  let result = run.capture --text git -C $root -c user.name=test -c "user.email=test@example.invalid" -c commit.gpgsign=false @arguments
  guard result.status.ok else { fail f"git {arguments.join(" ")}: {result.stderr}" }
  result.stdout.trim()
}

proc commit_files(root: Path, files: Map[Str]) {
  for {key: name, value: text} in files {
    let target = fp"{root}/{name}"
    target.parent().mkdir()
    target.write(text)
  }

  let _ = git(root, "add", "-A")?
  let _ = git(root, "commit", "-q", "-m", "change")?
}

proc base_repository(ctx: TestContext) -> Result[Path] {
  let root = test.temp_dir(ctx, name: "ci-changes-repo")?
  let _ = git(root, "init", "-q", "-b", "master")?
  commit_files(root, {"src/lib.rs": "fn main() {}\n", "work/tickets/XSH-1.json": "tickets\n", "docs/roadmap.md": "plan\n", "docs/SPEC.md": "spec\n", "dev/ci-changed-paths.txt": "table\n"})
  root
}

# Merges a branch that applies the files, as GitHub merges a pull request head into its base.
proc merge(root: Path, name: Str, files: Map[Str]) -> Result[Checkout] {
  let _ = git(root, "switch", "-q", "master")?
  let base = git(root, "rev-parse", "HEAD")?
  let _ = git(root, "switch", "-q", "-c", name)?
  commit_files(root, files)
  let head = git(root, "rev-parse", "HEAD")?
  let _ = git(root, "switch", "-q", "master")?
  let _ = git(root, "merge", "-q", "--no-ff", "-m", f"merge {name}", name)?
  {root: root, merge: git(root, "rev-parse", "HEAD")?, base: base, head: head}
}

## Runs the ci mode in the checkout against a fake gh that serves $FAKE_RUNS for the
## tip $FAKE_SHA and an empty list for any other commit, or fails when $FAKE_FAIL is set.
proc ci(ctx: TestContext, at: Checkout, event: Str, before = "", ref = "refs/heads/master", rows: List[changes.RunRow] = [], tip = "", fail_lookup = false) -> Result[Capture] {
  let fake = test.temp_dir(ctx, name: "ci-changes-gh")?
  let page: changes.RunPage = changes.RunPage(rows.len(), rows)
  fp"{fake}/runs.json".write(json.encode(page)?)
  fp"{fake}/gh".write(r"""#!/bin/sh
dir=$(dirname "$0")
[ -z "$FAKE_FAIL" ] || { echo "fixture API failure" >&2; exit 69; }
case "$*" in
  "api --method GET repos/o/r/actions/runs?head_sha=$FAKE_SHA&event=push&per_page=100") cat "$dir/runs.json" ;;
  "api --method GET repos/o/r/actions/runs?head_sha="*"&event=push&per_page=100") echo '{"total_count":0,"workflow_runs":[]}' ;;
  *) echo "unexpected gh request: $*" >&2; exit 70 ;;
esac
""", mode: 0o755)
  let path = e"PATH"?
  let script = fp"{fs.cwd()?}/dev/ci_changes.xsh"
  let table = fp"{fs.cwd()?}/dev/ci-changed-paths.txt"
  cd (at.root) {
    env ({
      PATH: f"{fake}:{path}", GITHUB_EVENT_NAME: event, GITHUB_REF: ref, CHANGES_BEFORE: before,
      FAKE_SHA: tip, FAKE_FAIL: if fail_lookup { "yes" } else { "" },
    }) {
      let result = run.capture --text $ctx.xsh_bin $script -- ci $table $REPO $WORKFLOW
      {status: result.status, stdout: result.stdout, stderr: result.stderr}
    }?
  }?
}

proc expect_ci(ctx: TestContext, label: Str, at: Checkout, want: Bool, event: Str, before = "", ref = "refs/heads/master", rows: List[changes.RunRow] = [], tip = "", fail_lookup = false) -> Result[Capture] {
  let got = ci(ctx, at, event, before:, ref:, rows:, tip:, fail_lookup:)?
  assert got.status.ok and got.stdout == f"test={want}\n", f"{label}: want test={want}, got {got.stdout} {got.stderr}"
  got
}

test test_a_pull_request_is_diffed_against_the_base_it_merges_into { |ctx|
  let root = base_repository(ctx)?
  let docs = merge(root, "docs", {"work/tickets/XSH-1.json": "more\n", "docs/roadmap.md": "more\n"})?
  let _ = expect_ci(ctx, "a docs-only pull request", docs, false, "pull_request")?
  let source = merge(root, "source", {"src/lib.rs": "fn main() { 1; }\n"})?
  let _ = expect_ci(ctx, "a source pull request", source, true, "pull_request")?
  let both = merge(root, "both", {"work/tickets/XSH-1.json": "again\n", "src/other.rs": "x\n"})?
  let _ = expect_ci(ctx, "prose with one source file", both, true, "pull_request")?
  let table = merge(root, "table", {"dev/ci-changed-paths.txt": "table 2\n"})?
  let _ = expect_ci(ctx, "an edit of the filter table", table, true, "pull_request")?
  let workflow = merge(root, "workflow", {".github/workflows/ci.yml": "name: Test\n"})?
  let _ = expect_ci(ctx, "a workflow edit", workflow, true, "pull_request")?
  let spec = merge(root, "spec", {"docs/SPEC.md": "spec 2\n"})?
  let _ = expect_ci(ctx, "an edit of a document that tests read", spec, true, "pull_request")?
}

test test_a_move_out_of_a_covered_path_counts { |ctx|
  let root = base_repository(ctx)?
  let _ = git(root, "switch", "-q", "-c", "move")?
  let _ = git(root, "mv", "src/lib.rs", "docs/roadmap-lib.md")?
  let _ = git(root, "commit", "-q", "-m", "move")?
  let _ = git(root, "switch", "-q", "master")?
  let _ = git(root, "merge", "-q", "--no-ff", "-m", "merge move", "move")?
  let at = Checkout(root:, merge: git(root, "rev-parse", "HEAD")?, base: git(root, "rev-parse", "HEAD^1")?, head: git(root, "rev-parse", "HEAD^2")?)
  let _ = expect_ci(ctx, "a source file renamed into the docs", at, true, "pull_request")?
}

test test_a_pull_request_counts_only_its_own_change_when_the_base_moved_on { |ctx|
  let root = base_repository(ctx)?
  let _ = git(root, "switch", "-q", "-c", "drifted")?
  commit_files(root, {"work/tickets/XSH-1.json": "branch\n"})
  let _ = git(root, "switch", "-q", "master")?
  commit_files(root, {"src/lib.rs": "fn main() { 2; }\n"})
  let _ = git(root, "merge", "-q", "--no-ff", "-m", "merge drifted", "drifted")?
  let at = Checkout(root:, merge: git(root, "rev-parse", "HEAD")?, base: git(root, "rev-parse", "HEAD^1")?, head: git(root, "rev-parse", "HEAD^2")?)
  let _ = expect_ci(ctx, "a docs branch cut before the base changed source", at, false, "pull_request")?
}

test test_a_push_onto_a_passing_tip_is_diffed_and_everything_else_runs_in_full { |ctx|
  let root = base_repository(ctx)?
  let docs = merge(root, "docs", {"work/tickets/XSH-1.json": "more\n"})?
  let passing = [run_row(number: 4)]
  let failed = [run_row(number: 4, conclusion: "failure")]
  let _ = expect_ci(ctx, "a push onto the tip it replaced", docs, false, "push", before: docs.base, rows: passing, tip: docs.base)?
  let _ = expect_ci(ctx, "a push to another branch", docs, false, "push", before: docs.base, ref: "refs/heads/lane", rows: passing, tip: docs.base)?

  let refusals: List[Refusal] = [
    {label: "no previous tip", before: "", rows: passing, tip: docs.base},
    {label: "a previous tip that is not its parent", before: docs.head, rows: passing, tip: docs.base},
    {label: "a force-push", before: "0000000000000000000000000000000000000000", rows: passing, tip: docs.base},
    {label: "a tip whose run failed", before: docs.base, rows: failed, tip: docs.base},
    {label: "a tip whose run is still going", before: docs.base, rows: [run_row(number: 4, status: "in_progress", conclusion: null)], tip: docs.base},
    {label: "a tip whose run was cancelled", before: docs.base, rows: [run_row(number: 4, conclusion: "cancelled")], tip: docs.base},
    {label: "a tip whose newest run failed after an older one passed", before: docs.base, rows: [run_row(number: 5, conclusion: "failure"), run_row(number: 4)], tip: docs.base},
    {label: "a tip with no run", before: docs.base, rows: [], tip: docs.base},
    {label: "a tip whose only passing run is another workflow", before: docs.base, rows: [run_row(path: OTHER_WORKFLOW, number: 4)], tip: docs.base},
    {label: "a run list for another commit", before: docs.base, rows: passing, tip: docs.head},
  ]
  for case in refusals {
    let _ = expect_ci(ctx, case.label, docs, true, "push", before: case.before, rows: case.rows, tip: case.tip)?
  }

  let _ = expect_ci(ctx, "a push of a tag", docs, true, "push", before: docs.base, ref: "refs/tags/release-1", rows: passing, tip: docs.base)?
  let _ = expect_ci(ctx, "a push with no ref", docs, true, "push", before: docs.base, ref: "", rows: passing, tip: docs.base)?
  let _ = expect_ci(ctx, "a manual dispatch", docs, true, "workflow_dispatch", before: docs.base, rows: passing, tip: docs.base)?
  let _ = expect_ci(ctx, "a scheduled run", docs, true, "schedule", before: docs.base, rows: passing, tip: docs.base)?
}

test test_a_failed_lookup_runs_everything_and_says_why { |ctx|
  let root = base_repository(ctx)?
  let docs = merge(root, "docs", {"work/tickets/XSH-1.json": "more\n"})?
  let found = expect_ci(ctx, "a failed run lookup", docs, true, "push", before: docs.base, fail_lookup: true)?
  assert "fixture API failure" in found.stderr, found.stderr
  let passing = [run_row(number: 4)]
  let skipped = expect_ci(ctx, "a passing tip", docs, false, "push", before: docs.base, rows: passing, tip: docs.base)?
  assert skipped.stderr == "", skipped.stderr
}

test test_a_source_push_runs_everything_with_or_without_a_passing_tip { |ctx|
  let root = base_repository(ctx)?
  let source = merge(root, "source", {"src/lib.rs": "fn main() { 3; }\n"})?
  let passing = [run_row(number: 4)]
  let _ = expect_ci(ctx, "a source push onto a passing tip", source, true, "push", before: source.base, rows: passing, tip: source.base)?
}

## A linear master: the base commit, then one commit per step. `shas` lists them oldest first.
type History = {root: Path, shas: List[Str]}

proc linear(ctx: TestContext, steps: List[Map[Str]]) -> Result[History] {
  let root = base_repository(ctx)?
  var shas = [git(root, "rev-parse", "HEAD")?]
  for files in steps {
    commit_files(root, files)
    shas += [git(root, "rev-parse", "HEAD")?]
  }

  {root: root, shas: shas}
}

pure prose(n: Int) -> Map[Str] {
  {"work/tickets/XSH-1.json": f"tickets {n}\n"}
}

pure code(n: Int) -> Map[Str] {
  {"src/lib.rs": f"// change {n}\n"}
}

pure tagged(tag: Str, at: Str?, draft = false) -> changes.ReleaseRow {
  {tagName: tag, isDraft: draft, publishedAt: at}
}

pure released(commit: Str, at: Str?, draft = false) -> changes.ReleaseRow {
  tagged(f"release-{commit}", at, draft)
}

## Runs the release mode at `sha` in the history's checkout against a fake gh that
## lists `rows` as the published releases, or fails when `fail_lookup` is set.
proc release(ctx: TestContext, at: History, sha: Str, rows: List[changes.ReleaseRow], event = "workflow_run", fail_lookup = false) -> Result[Capture] {
  let fake = test.temp_dir(ctx, name: "ci-changes-releases")?
  fp"{fake}/releases.json".write(json.encode(rows)?)
  fp"{fake}/gh".write(r"""#!/bin/sh
dir=$(dirname "$0")
[ -z "$FAKE_FAIL" ] || { echo "fixture API failure" >&2; exit 69; }
case "$*" in
  "release list --repo o/r --limit 100 --json tagName,isDraft,publishedAt") cat "$dir/releases.json" ;;
  *) echo "unexpected gh request: $*" >&2; exit 70 ;;
esac
""", mode: 0o755)
  let path = e"PATH"?
  let script = fp"{fs.cwd()?}/dev/ci_changes.xsh"
  let table = fp"{fs.cwd()?}/dev/ci-changed-paths.txt"
  cd (at.root) {
    env ({PATH: f"{fake}:{path}", FAKE_FAIL: if fail_lookup { "yes" } else { "" }}) {
      let result = run.capture --text $ctx.xsh_bin $script -- release $table $REPO $sha $event
      {status: result.status, stdout: result.stdout, stderr: result.stderr}
    }?
  }?
}

proc expect_skip(ctx: TestContext, label: Str, at: History, sha: Str, rows: List[changes.ReleaseRow], tag: Str) -> Result[Capture] {
  let got = release(ctx, at, sha, rows)?
  assert got.status.ok and got.stdout == f"skip {tag}\n" and got.stderr == "", f"{label}: want skip {tag}, got {got.stdout} {got.stderr}"
  got
}

proc expect_publish(ctx: TestContext, label: Str, at: History, sha: Str, rows: List[changes.ReleaseRow], event = "workflow_run", fail_lookup = false) -> Result[Capture] {
  let got = release(ctx, at, sha, rows, event:, fail_lookup:)?
  assert got.status.ok and got.stdout == "publish\n", f"{label}: want publish, got {got.stdout} {got.stderr}"
  assert got.stderr.starts_with("ci_changes: publishing: "), f"{label}: the reason is not given: {got.stderr}"
  got
}

test test_prose_since_the_last_release_is_not_published_again { |ctx|
  let at = linear(ctx, [code(1), prose(2), {"docs/roadmap.md": "plan 3\n"}, {"docs/rfc/a.md": "rfc\n"}])?
  let last = at.shas[1]
  let rows = [released(last, T1)]
  let _ = expect_skip(ctx, "prose after the release", at, at.shas[4], rows, f"release-{last}")?
  let _ = expect_skip(ctx, "the release commit itself", at, last, rows, f"release-{last}")?
}

test test_a_code_change_behind_a_prose_commit_is_still_published { |ctx|
  # The commit before the newest is code that no release covers: the release run for
  # it was superseded while this one waited, so the parent diff would be prose only.
  let at = linear(ctx, [code(1), prose(2), code(3), prose(4)])?
  let rows = [released(at.shas[1], T1)]
  let got = expect_publish(ctx, "code between the release and a prose commit", at, at.shas[4], rows)?
  assert "src/lib.rs" in got.stderr and f"release-{at.shas[1]}" in got.stderr, got.stderr
  let _ = expect_publish(ctx, "a code commit", at, at.shas[3], rows)?
}

test test_a_file_moved_out_of_a_covered_path_is_published { |ctx|
  let at = linear(ctx, [code(1)])?
  let rows = [released(at.shas[1], T1)]
  let _ = git(at.root, "mv", "src/lib.rs", "docs/roadmap-lib.md")?
  let _ = git(at.root, "commit", "-q", "-m", "move")?
  let sha = git(at.root, "rev-parse", "HEAD")?
  let _ = expect_publish(ctx, "a source file moved into the docs", at, sha, rows)?
}

test test_a_release_that_is_not_an_ancestor_is_published { |ctx|
  let at = linear(ctx, [prose(1)])?
  let _ = git(at.root, "switch", "-q", "-c", "side", at.shas[0])?
  commit_files(at.root, {"docs/design/side.md": "side\n"})
  let side = git(at.root, "rev-parse", "HEAD")?
  let _ = git(at.root, "switch", "-q", "master")?
  let got = expect_publish(ctx, "a release on another line of history", at, at.shas[1], [released(side, T1)])?
  assert "is not an ancestor" in got.stderr, got.stderr
  let unknown = "3333333333333333333333333333333333333333"
  let missing = expect_publish(ctx, "a release commit the checkout does not have", at, at.shas[1], [released(unknown, T1)])?
  assert "cannot compare" in missing.stderr, missing.stderr
}

test test_a_failed_lookup_is_published_and_says_why { |ctx|
  let at = linear(ctx, [prose(1)])?
  let rows = [released(at.shas[0], T1)]
  let _ = expect_skip(ctx, "the same prose change when the lookup works", at, at.shas[1], rows, f"release-{at.shas[0]}")?
  let got = expect_publish(ctx, "a failed release lookup", at, at.shas[1], rows, fail_lookup: true)?
  assert "fixture API failure" in got.stderr, got.stderr
  let unreadable = test.temp_dir(ctx, name: "ci-changes-garbage")?
  fp"{unreadable}/gh".write("#!/bin/sh\necho 'not json'\n", mode: 0o755)
  let path = e"PATH"?
  let script = fp"{fs.cwd()?}/dev/ci_changes.xsh"
  let table = fp"{fs.cwd()?}/dev/ci-changed-paths.txt"
  let sha = at.shas[1]
  cd (at.root) {
    env ({PATH: f"{unreadable}:{path}"}) {
      let garbled = run.capture --text $ctx.xsh_bin $script -- release $table $REPO $sha workflow_run
      assert garbled.status.ok and garbled.stdout == "publish\n", garbled.stderr
    }
  }?
}

test test_a_manual_dispatch_always_publishes { |ctx|
  let at = linear(ctx, [prose(1)])?
  let rows = [released(at.shas[0], T1)]
  let _ = expect_publish(ctx, "a dispatch of a prose-only change", at, at.shas[1], rows, event: "workflow_dispatch")?
  let _ = expect_publish(ctx, "a dispatch whose lookup would fail", at, at.shas[1], rows, event: "workflow_dispatch", fail_lookup: true)?
}

test test_no_published_release_is_published_not_skipped { |ctx|
  let at = linear(ctx, [prose(1)])?
  let cases: List[List[changes.ReleaseRow]] = [
    [],
    [released(at.shas[0], null, draft: true)],
    [tagged("v1.0.0", T1)],
    [tagged(f"release-{at.shas[0].byte_slice(0, 12)}", T1)],
  ]
  for rows in cases {
    let got = expect_publish(ctx, "no usable release", at, at.shas[1], rows)?
    assert "no published release" in got.stderr, got.stderr
  }
}

test test_the_newest_publication_is_the_one_compared_with { |ctx|
  let at = linear(ctx, [code(1), prose(2), code(3), prose(4)])?
  let old = released(at.shas[1], T1)
  let newer = released(at.shas[3], T2)
  let _ = expect_skip(ctx, "the newest release listed last", at, at.shas[4], [old, newer], f"release-{at.shas[3]}")?
  let _ = expect_skip(ctx, "the newest release listed first", at, at.shas[4], [newer, old], f"release-{at.shas[3]}")?
  let draft = released(at.shas[4], null, draft: true)
  let _ = expect_skip(ctx, "a draft of the commit itself is not a release", at, at.shas[4], [old, newer, draft], f"release-{at.shas[3]}")?
  let _ = expect_publish(ctx, "only the older release published", at, at.shas[4], [old])?
}

test test_the_decision_names_the_paths_that_keep_a_release_alive {
  let table = real_table()?
  let skipped = changes.decide(table, "release-a", ["work/tickets/XSH-1.json", "docs/rfc/x.md"])
  assert skipped == changes.Skip("release-a")
  assert changes.decide(table, "release-a", []) == changes.Skip("release-a")
  let kept = changes.decide(table, "release-a", ["work/tickets/XSH-1.json", "src/lib.rs", "docs/roadmap.md", "new.thing"])
  assert kept == changes.Publish(.Changed("release-a", ["src/lib.rs", "new.thing"]))
}

test test_the_newest_release_is_a_published_release_sha_tag {
  let sha = "0123456789abcdef0123456789abcdef01234567"
  let other = "89abcdef0123456789abcdef0123456789abcdef"
  assert changes.newest_release([]) == null
  assert changes.newest_release([released(sha, T1)]) == f"release-{sha}"
  assert changes.newest_release([released(sha, T1), released(other, T2)]) == f"release-{other}"
  assert changes.newest_release([released(other, T2), released(sha, T1)]) == f"release-{other}"
  assert changes.newest_release([released(other, T3, draft: true), released(sha, T1)]) == f"release-{sha}"
  assert changes.newest_release([released(sha, null)]) == null
  for tag in ["v1", "release-", f"release-{sha}0", f"release-{sha.byte_slice(1)}", f"release-{sha.upper()}", f"nightly-{sha}", f"portable-{sha}", f"xrelease-{sha}"] {
    assert changes.newest_release([tagged(tag, T3), released(sha, T1)]) == f"release-{sha}", tag
  }
  assert changes.release_commit(f"release-{sha}") == sha
}

test test_the_command_line_is_checked { |ctx|
  let script = fp"{fs.cwd()?}/dev/ci_changes.xsh"
  let table = fp"{fs.cwd()?}/dev/ci-changed-paths.txt"
  for arguments in [[], ["paths"], ["ci", "table", "o/r"], ["release", "table", "o/r", "sha"], ["release", "table", "o/r", "sha", "push", "extra"], ["aggregate"], ["other"]] {
    let result = run.capture --text $ctx.xsh_bin $script -- @arguments
    assert ! result.status.ok and result.stdout == "", f"{arguments.join(" ")}: {result.stderr}"
  }

  let missing = run.capture --text $ctx.xsh_bin $script -- paths /nonexistent/table.txt TODO.md
  assert ! missing.status.ok and missing.stdout == "", missing.stderr
  let printed = run.capture --text $ctx.xsh_bin $script -- paths $table work/tickets/XSH-1.json docs/roadmap.md
  assert printed.status.ok and printed.stdout == "test=false\n", printed.stderr
  let everything = run.capture --text $ctx.xsh_bin $script -- paths $table work/tickets/XSH-1.json src/lib.rs
  assert everything.status.ok and everything.stdout == "test=true\n", everything.stderr
}

test test_aggregate_exits_nonzero_unless_every_job_passed { |ctx|
  let script = fp"{fs.cwd()?}/dev/ci_changes.xsh"
  let cases = [
    {entries: ["changes=success", "build=success", "test=success"], skipped_ok: "false", ok: true},
    {entries: ["changes=success", "build=skipped", "test=skipped"], skipped_ok: "true", ok: true},
    {entries: ["changes=success", "build=skipped"], skipped_ok: "false", ok: false},
    {entries: ["changes=success", "build=failure"], skipped_ok: "true", ok: false},
    {entries: ["changes=failure", "build=skipped"], skipped_ok: "true", ok: false},
    {entries: ["changes=success", "build=cancelled"], skipped_ok: "true", ok: false},
    {entries: ["changes=success", "build="], skipped_ok: "true", ok: false},
    {entries: ["changes=success", "oops"], skipped_ok: "true", ok: false},
  ]
  for case in cases {
    env ({SKIPPED_OK: case.skipped_ok}) {
      let entries = case.entries
      let result = run.capture --text $ctx.xsh_bin $script -- aggregate @entries
      assert result.status.ok == case.ok, f"{case.entries.join(" ")} skipped_ok={case.skipped_ok}: {result.stderr}"
    }
  }
}
