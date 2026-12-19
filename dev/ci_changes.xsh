##! Maps the paths a change touches to the CI job groups that must run.
##!
##!     xsh dev/ci_changes.xsh -- paths TABLE PATH...
##!     xsh dev/ci_changes.xsh -- ci TABLE REPOSITORY WORKFLOW
##!     xsh dev/ci_changes.xsh -- release TABLE REPOSITORY SHA EVENT
##!     [SKIPPED_OK=true] xsh dev/ci_changes.xsh -- aggregate JOB=RESULT...
##!
##! TABLE is the one checked-in table (dev/ci-changed-paths.txt). Each mapping mode
##! prints one `GROUP=true` or `GROUP=false` line per group the table declares, ready
##! for $GITHUB_OUTPUT.
##!
##! `ci` diffs a pull request's merge commit against its first parent, the base
##! branch tip it was merged into, which is the change since the merge base. A push is
##! diffed against the tip it replaced ($CHANGES_BEFORE, the event's `before`) when
##! that tip is its first parent, which is how a merged pull request or a single
##! commit lands, and WORKFLOW's push run on that tip passed. A filtered push
##! therefore reports green only on top of a green tip, so it cannot hide a red main.
##! Any other event, a push to a tag, a push of several commits or a force-push, a
##! tip whose run failed, is still running or cannot be looked up, a failed diff and a
##! path no rule names all turn every group on: a filter that cannot tell what
##! changed runs everything. The lookup needs `gh` and GH_TOKEN with actions: read.
##!
##! `release` decides whether the Release workflow publishes SHA. It prints `publish`,
##! or `skip TAG` when no path changed since the newest published release TAG maps
##! to any group, so the products would be the same. It compares with that release's
##! commit rather than SHA's parent, because the release workflow drops superseded
##! waiting runs and a parent comparison could leave a code change unreleased behind a
##! prose commit. A manual dispatch, no published release, a release commit that is
##! not an ancestor of SHA, a failed lookup or diff and any path no rule skips all
##! print `publish`, with the reason on stderr. The commits must be in the checkout's
##! history, and the lookup needs `gh` and GH_TOKEN.
##!
##! `aggregate` reduces the `needs.JOB.result` of each job a required check waits for
##! to one verdict. A job passes when it succeeded, or when it was skipped and the
##! caller says the path filter skipped it (SKIPPED_OK=true, set from the filter's own
##! output). Failure, cancellation, a skip the filter did not ask for, an empty result
##! and a list with no jobs all fail the check.

use ci_reuse

const RELEASE_TAG = rx"^release-([0-9a-f]{40})$"

## A workflow run as GitHub lists it.
export type RunRow = {path: Str, status: Str, conclusion: Str?, run_number: Int, run_attempt: Int}

## One page of GitHub's run listing.
export type RunPage = {total_count: Int, workflow_runs: List[RunRow]}

## What a table rule does to the groups.
export enum Effect { EveryGroup, NoGroup, NamedGroups(List[Str]) }

## A path pattern and its effect. A pattern is a glob in which only `*` is special
## and it also crosses `/`.
export type Rule = {pattern: Str, effect: Effect}

## The declared groups and the rules, in file order.
export type Table = {groups: List[Str], rules: List[Rule]}

## A table that cannot be read: each variant names the line that is wrong.
export error TableError =
  NoGroups |
  GroupsAfterRules(line: Int) |
  BadGroups(line: Int) |
  BadRule(line: Int, text: Str) |
  UnsupportedGlob(line: Int, pattern: Str) |
  UndeclaredGroup(line: Int, group: Str)

## The event that started the run, as far as the filter tells them apart.
export enum Event { PullRequestEvent, PushEvent, DispatchEvent, OtherEvent(Str) }

## Where a pushed ref points.
export enum RefKind { Branch, Elsewhere(Str) }

## Why every group runs.
export enum Reason {
  NotAMergeCommit,
  NotABranchUpdate(Str),
  NotOnTheReplacedTip,
  NoParent,
  NoBase(Str),
  TipNotPassed(Str),
  LookupFailed(Str),
  DiffFailed(Str),
}

## What a run is diffed against: its first parent, a pushed tip once that tip's
## run is known to have passed, or nothing, which runs everything.
export enum Plan { RunAll(Reason), BaseOfMerge, PushedOnto(Str) }

## What the mapping is taken from: the paths that differ from a revision, or
## every group on.
export enum Basis { RunAllGroups(Reason), Since(Str) }

## A workflow run of the lookup, newest by number and attempt.
export type Run = {path: Str, outcome: ci_reuse.Outcome, number: Int, attempt: Int}

## What a job reported to the check that waits for it.
export enum JobResult { Succeeded, Skipped, Unfinished(Str) }

## One job a check waits for.
export type Job = {name: Str, result: JobResult}

## An aggregate entry that is not `JOB=RESULT`.
export error JobError = Malformed(entry: Str)

## A release as `gh release list` reports it; a draft has no publication time.
export type ReleaseRow = {tagName: Str, isDraft: Bool, publishedAt: Str?}

## Why a release is published rather than skipped.
export enum Publishing {
  Manual,
  NoPriorRelease,
  NotDescended(Str),
  Unknown(Str),
  Changed(Str, List[Str]),
}

## Whether the Release workflow publishes, or skips because only the paths the table
## skips changed since the named release.
export enum Decision { Publish(Publishing), Skip(Str) }

## The command line.
export enum Action {
  Paths(Str, List[Str]),
  Ci(Str, Str, Str),
  Release(Str, Str, Str, Event),
  Aggregate(List[Str]),
}

## Whether `path` matches `pattern`, where each `*` stands for any run of characters,
## `/` included.
export pure glob_matches(pattern: Str, path: Str) -> Bool {
  let pieces = pattern.split("*")
  return path == pattern when pieces.len() == 1
  let first = pieces[0]
  let last = pieces[-1]
  return false when ! path.starts_with(first) or ! path.ends_with(last)
  let end = path.byte_len() - last.byte_len()
  var at = first.byte_len()
  return false when end < at
  for middle in pieces[1..pieces.len() - 1] {
    guard let found = path.find(middle, start: at) else { return false }
    at = found + middle.byte_len()
    return false when at > end
  }

  true
}

pure effect_of(word: Str, groups: List[Str], line: Int) -> Result[Effect, Error] {
  return EveryGroup when word == "*"
  return NoGroup when word == "-"
  let named = word.split(",")
  for group in named {
    return Err(TableError.UndeclaredGroup(line:, group:)) when group not in groups
  }

  NamedGroups(named)
}

## Reads the table: `@groups NAME...` once, before the rules, then one `PATTERN GROUPS`
## rule per line, where GROUPS is `*` for every group, `-` for none or a
## comma-separated list. `#` starts a comment. A malformed rule, an undeclared group
## and a table without groups are errors.
export pure parse_table(text: Str) -> Result[Table, Error] {
  var groups = []
  var rules = []
  var line = 0
  for raw in text.lines() {
    line += 1
    let words = raw.split("#")[0].fields()
    continue when words.is_empty()
    if words[0] == "@groups" {
      return Err(TableError.BadGroups(line:)) when ! groups.is_empty() or words.len() == 1
      groups = words[1..]
      continue
    }

    return Err(TableError.GroupsAfterRules(line:)) when groups.is_empty()
    return Err(TableError.BadRule(line:, text: words.join(" "))) when words.len() != 2
    return Err(TableError.UnsupportedGlob(line:, pattern: words[0])) when "?" in words[0] or "[" in words[0]
    rules += [Rule(words[0], effect_of(words[1], groups, line)?)]
  }

  return Err(TableError.NoGroups("the table declares no @groups")) when groups.is_empty()
  Table(groups:, rules:)
}

## The groups one path touches: those of the first rule that matches it, and every
## group when no rule names it.
export pure groups_of(table: Table, path: Str) -> List[Str] {
  for rule in table.rules {
    continue when ! glob_matches(rule.pattern, path)
    return match rule.effect {
      EveryGroup => table.groups
      NoGroup => []
      NamedGroups(named) => named
    }
  }

  table.groups
}

## One `GROUP=true|false` line per declared group: true for each group some path
## touches.
export pure report(table: Table, paths: List[Str]) -> List[Str] {
  var hit = []
  for path in paths {
    for group in groups_of(table, path) {
      hit += [group] when group not in hit
    }
  }

  [f"{group}={group in hit}" for group in table.groups]
}

## The report in which every group runs.
export pure everything(table: Table) -> List[Str] {
  [f"{group}=true" for group in table.groups]
}

## Reads GitHub's event name.
export pure event_of(name: Str) -> Event {
  match name {
    "pull_request" => PullRequestEvent
    "push" => PushEvent
    "workflow_dispatch" => DispatchEvent
    else => OtherEvent(name)
  }
}

## Reads a pushed ref.
export pure ref_kind(ref: Str) -> RefKind {
  if ref.starts_with("refs/heads/") { Branch } else { Elsewhere(ref) }
}

## What a run is diffed against. `merged` says the checked-out commit has a second
## parent; `parent` is its first parent, if any; `before` is the commit a push
## replaced.
export pure plan(event: Event, ref: RefKind, before: Str, merged: Bool, parent: Str?) -> Plan {
  match event {
    PullRequestEvent => if merged { BaseOfMerge } else { RunAll(NotAMergeCommit) }
    DispatchEvent => RunAll(NoBase("workflow_dispatch"))
    OtherEvent(name) => RunAll(NoBase(name))
    PushEvent => match ref {
      Elsewhere(name) => RunAll(NotABranchUpdate(name))
      Branch => {
        guard let tip = parent else { return RunAll(NoParent) }
        if tip == before { PushedOnto(tip) } else { RunAll(NotOnTheReplacedTip) }
      }
    }
  }
}

## A run as the lookup reads it.
export pure run_of(row: RunRow) -> Run {
  {path: row.path, outcome: ci_reuse.outcome(row.status, row.conclusion), number: row.run_number, attempt: row.run_attempt}
}

## Whether the newest run of the workflow among `runs` finished with success.
export pure newest_passed(runs: List[Run], workflow: Str) -> Bool {
  var newest: Run? = null
  for found in runs {
    continue when found.path != workflow
    if let current = newest {
      continue when found.number < current.number
      continue when found.number == current.number and found.attempt < current.attempt
    }

    newest = found
  }

  guard let latest = newest else { return false }
  latest.outcome == .Passed
}

## The tag of the newest published release: the latest publication time among the
## non-draft `release-SHA` tags.
export pure newest_release(rows: List[ReleaseRow]) -> Str? {
  var newest: ReleaseRow? = null
  for row in rows {
    continue when row.isDraft or ! RELEASE_TAG.matches(row.tagName)
    guard let published = row.publishedAt else { continue }
    if let current = newest {
      continue when published <= (current.publishedAt ?? "")
    }

    newest = row
  }

  guard let found = newest else { return null }
  found.tagName
}

## The commit a `release-SHA` tag names.
export pure release_commit(tag: Str) -> Str {
  RELEASE_TAG.captures(tag)[1]
}

## Skip when none of the paths changed since the release maps to a group.
export pure decide(table: Table, tag: Str, paths: List[Str]) -> Decision {
  let hit = [path for path in paths if ! groups_of(table, path).is_empty()]
  if hit.is_empty() { Skip(tag) } else { Publish(Changed(tag, hit)) }
}

## Reads GitHub's result of a job.
export pure job_result(text: Str) -> JobResult {
  match text {
    "success" => Succeeded
    "skipped" => Skipped
    else => Unfinished(text)
  }
}

## Reads one `JOB=RESULT` entry.
export pure parse_job(entry: Str) -> Result[Job, Error] {
  guard let at = entry.find("=") else { return Err(JobError.Malformed(entry:)) }
  return Err(JobError.Malformed(entry:)) when at == 0
  Job(entry.byte_slice(0, at), job_result(entry.byte_slice(at + 1)))
}

## The jobs that fail the check, one line each: failed, cancelled, without a result,
## or skipped when the filter did not ask for it. An empty list of jobs fails too.
export pure problems(jobs: List[Job], skipped_ok: Bool) -> List[Str] {
  return ["no jobs to wait for"] when jobs.is_empty()
  collect {
    for job in jobs {
      match job.result {
        Succeeded => {}
        Skipped => yield f"{job.name} was skipped, but the filter did not skip it" when ! skipped_ok
        Unfinished(text) => yield if text == "" { f"{job.name} has no result" } else { f"{job.name} {text}" }
      }
    }
  }
}

## Describes why every group runs.
export pure describe(reason: Reason) -> Str {
  match reason {
    NotAMergeCommit => "the pull request checkout is not a merge commit"
    NotABranchUpdate(name) => f"a push to {name} is not a branch update"
    NotOnTheReplacedTip => "the push does not land on the tip it replaced"
    NoParent => "the pushed commit has no parent"
    NoBase(event) => f"a {event} event has no base to diff"
    TipNotPassed(workflow) => f"{workflow} has no passing push run on the tip it replaced"
    LookupFailed(message) => f"cannot look up the tip's run: {message}"
    DiffFailed(message) => f"cannot list the changed paths: {message}"
  }
}

## Describes why a release is published.
export pure describe_publishing(reason: Publishing) -> Str {
  match reason {
    Manual => "a manual dispatch always publishes"
    NoPriorRelease => "there is no published release to compare with"
    NotDescended(tag) => f"{tag} is not an ancestor of this commit"
    Unknown(message) => f"cannot compare with the last release: {message}"
    Changed(tag, paths) => f"{paths.len()} path(s) changed since {tag}, first {paths[0]}"
  }
}

## Reads the command line.
export pure command(arguments: List[Str]) -> Result[Action, Error] {
  guard ! arguments.is_empty() else { fail "expected paths, ci, release or aggregate" }
  let rest = arguments[1..]
  match arguments[0] {
    "paths" if ! rest.is_empty() => Paths(rest[0], rest[1..])
    "ci" if rest.len() == 3 => Ci(rest[0], rest[1], rest[2])
    "release" if rest.len() == 4 => Release(rest[0], rest[1], rest[2], event_of(rest[3]))
    "aggregate" if ! rest.is_empty() => Aggregate(rest)
    else => fail "expected paths TABLE PATH..., ci TABLE REPOSITORY WORKFLOW, release TABLE REPOSITORY SHA EVENT or aggregate JOB=RESULT..."
  }
}

proc load(path: Str) [fs, error] -> Result[Table, Error] {
  parse_table(fp"{path}".read_text()?)
}

proc git(...arguments: List[Str]) [process, error] -> Result[Str] {
  let response = run.capture --text git -c core.quotepath=off @arguments
  guard response.status.ok else { fail f"git {arguments.join(" ")} failed: {response.stderr.trim()}" }
  response.stdout.trim()
}

proc api(path: Str) [process, error] -> Result[Str] {
  let response = run.capture --text gh api --method GET $path
  guard response.status.ok else { fail f"cannot query {path}: {response.stderr.trim()}" }
  response.stdout
}

# Whether the workflow's push run on the commit passed.
proc passed_on(repository: Str, workflow: Str, commit: Str) [process, error] -> Result[Bool, Error] {
  let page = json.decode(api(f"repos/{repository}/actions/runs?head_sha={commit}&event=push&per_page=100")?)?.require(RunPage)?
  guard page.total_count == page.workflow_runs.len() else { fail f"incomplete run list for {commit}" }
  newest_passed([run_of(row) for row in page.workflow_runs], workflow)
}

# The first parent of the checked-out commit, if it has one.
proc first_parent() [process, error] -> Str? {
  let parent = try run.capture --text git rev-parse --verify --quiet "HEAD^1"
  if let Ok(found) = parent { found.stdout.trim() } else { null }
}

proc basis(repository: Str, workflow: Str) [process, env, error] -> Basis {
  let merged = try run.capture --text git rev-parse --verify --quiet "HEAD^2"
  let event = event_of(env.get("GITHUB_EVENT_NAME") ?? "")
  let ref = ref_kind(env.get("GITHUB_REF") ?? "")
  match plan(event, ref, env.get("CHANGES_BEFORE") ?? "", merged is Ok(_), first_parent()) {
    RunAll(reason) => RunAllGroups(reason)
    BaseOfMerge => Since("HEAD^1")
    PushedOnto(tip) => match passed_on(repository, workflow, tip) {
      Ok(passed) => if passed { Since(tip) } else { RunAllGroups(TipNotPassed(workflow)) }
      Err(failure) => RunAllGroups(LookupFailed(failure.message))
    }
  }
}

# The tag of the newest published release, if there is one.
proc newest_published(repository: Str) [process, error] -> Result[Str?, Error] {
  let response = run.capture --text gh release list --repo $repository --limit 100 --json tagName,isDraft,publishedAt
  guard response.status.ok else { fail f"cannot list releases: {response.stderr.trim()}" }
  newest_release(json.decode(response.stdout)?.require()?)
}

proc compare_with_release(table: Table, repository: Str, sha: Str) [process, error] -> Result[Decision, Error] {
  guard let tag = newest_published(repository)? else { return Ok(Publish(NoPriorRelease)) }
  let base = release_commit(tag)
  let ancestry = run.capture --text git merge-base --is-ancestor $base $sha
  return Ok(Publish(NotDescended(tag))) when ancestry.status.exited_with(1)
  guard ancestry.status.ok else { fail f"cannot relate {base} to {sha}: {ancestry.stderr.trim()}" }
  Ok(decide(table, tag, changed(base, sha)?))
}

proc release_decision(table: Table, repository: Str, sha: Str, event: Event) [process, error] -> Decision {
  return Publish(Manual) when event == DispatchEvent
  match compare_with_release(table, repository, sha) {
    Ok(decision) => decision
    Err(failure) => Publish(Unknown(failure.message))
  }
}

proc print_lines(lines: List[Str]) [io] {
  for line in lines {
    print $line
  }
}

# A move is listed under both of its paths, so a file moved out of a covered
# directory still counts.
proc changed(base: Str, head: Str) [process, error] -> Result[List[Str]] {
  git("diff", "--name-only", "--no-renames", base, head)?.lines()
}

proc mapping(table: Table, source: Basis) [process, error, io] {
  match source {
    Since(base) => match changed(base, "HEAD") {
      Ok(paths) => print_lines(report(table, paths))
      Err(failure) => {
        eprint f"ci_changes: {describe(DiffFailed(failure.message))}; running everything"
        print_lines(everything(table))
      }
    }
    RunAllGroups(reason) => {
      eprint f"ci_changes: {describe(reason)}; running everything"
      print_lines(everything(table))
    }
  }
}

proc main(...arguments: List[Str]) [fs, process, env, error, io] {
  match command(arguments)? {
    Paths(path, paths) => print_lines(report(load(path)?, paths))
    Ci(path, repository, workflow) => mapping(load(path)?, basis(repository, workflow))
    Release(path, repository, sha, event) => match release_decision(load(path)?, repository, sha, event) {
      Skip(tag) => print f"skip {tag}"
      Publish(reason) => {
        eprint f"ci_changes: publishing: {describe_publishing(reason)}"
        print "publish"
      }
    }
    Aggregate(entries) => {
      let jobs = [parse_job(entry)? for entry in entries]
      let found = problems(jobs, (env.get("SKIPPED_OK") ?? "") == "true")
      for problem in found {
        eprint f"not ok: {problem}"
      }

      exit 1 when ! found.is_empty()
    }
  }
}
