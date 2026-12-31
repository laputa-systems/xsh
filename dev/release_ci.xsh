##! Require canonical Test and Lint of the exact release commit.
##!
##!     release_ci.xsh -- REPOSITORY SHA BRANCH EVENT WORKFLOW ATTEMPTS PAUSE_SECONDS
##!
##! An automatic release starts when Test passes and holds the release slot, so it waits here for
##! that commit's Lint: it looks up to ATTEMPTS times, PAUSE_SECONDS apart.

type Repo = {full_name: Str}
type Run = {
  path: Str,
  head_sha: Str,
  head_branch: Str,
  event: Str,
  repository: Repo,
  head_repository: Repo?,
  run_number: Int,
  run_attempt: Int,
  status: Str,
  conclusion: Str?,
}
type RunPage = {total_count: Int, workflow_runs: List[Run]}
type Summary = {name: Str, status: Str, conclusion: Str?}

proc exact_runs(repository: Str, sha: Str, branch: Str) -> Result[List[Run]] {
  let response = run.capture --text gh api --method GET f"repos/{repository}/actions/runs" -f f"head_sha={sha}" -f f"branch={branch}" -f event=push -f per_page=100
  guard response.status.ok else { fail f"cannot query exact Test and Lint: {response.stderr.trim()}" }
  let page = json.decode(response.stdout)?.require(RunPage)?
  guard page.total_count == page.workflow_runs.len() else { fail "incomplete exact CI response" }
  page.workflow_runs
}

pure latest(runs: List[Run], path: Str, repository: Str, sha: Str, branch: Str) -> Run? {
  var selected: Run? = null
  for candidate in runs {
    continue when candidate.path != path or candidate.head_sha != sha or candidate.head_branch != branch or candidate.event != "push"
    continue when candidate.repository.full_name != repository
    guard let head = candidate.head_repository else { continue }
    continue when head.full_name != repository
    if let current = selected {
      continue when candidate.run_number < current.run_number
      continue when candidate.run_number == current.run_number and candidate.run_attempt < current.run_attempt
    }
    selected = candidate
  }
  selected
}

proc require_other_manual_checks(repository: Str, sha: Str, workflow: Str) {
  let response = run.capture --text gh run list --repo $repository --commit $sha --limit 100 --json name,status,conclusion
  guard response.status.ok else { fail f"cannot query manual CI: {response.stderr.trim()}" }
  let checks = [check for check in json.decode(response.stdout)?.require(List[Summary])? if check.name not in [workflow, f"{workflow} Darwin"]]
  guard ! checks.is_empty() else { fail "no CI runs on this commit" }
  for check in checks {
    guard check.status == "completed" and (check.conclusion ?? "") in ["success", "skipped", "neutral"] else { fail f"red or incomplete CI: {check.name}" }
  }
}

# The names of the required workflows that have not finished; one that finished otherwise than
# with success is an error.
proc unfinished(repository: Str, sha: Str, branch: Str) -> Result[List[Str]] {
  let runs = exact_runs(repository, sha, branch)?
  var pending = []
  for item in [{name: "Test", path: ".github/workflows/ci.yml"}, {name: "Lint", path: ".github/workflows/lint.yml"}] {
    guard let current = latest(runs, item.path, repository, sha, branch) else {
      pending += [item.name]
      continue
    }
    if current.status != "completed" {
      pending += [item.name]
    } else {
      guard current.conclusion == "success" else { fail f"{item.name} did not pass at {sha}: {current.conclusion ?? "missing conclusion"}" }
    }
  }
  pending
}

proc main(...arguments: List[Str]) [process, error, io, time] {
  guard arguments.len() == 7 else { fail "expected repository, SHA, branch, event, workflow, attempts and pause in seconds" }
  let repository = arguments[0]
  let sha = arguments[1]
  let branch = arguments[2]
  let event = arguments[3]
  guard event in ["workflow_dispatch", "workflow_run"] else { fail "invalid release event" }
  var attempts = if event == "workflow_run" { arguments[5] as Int } else { 1 }
  let pause = arguments[6] as Int
  var pending = unfinished(repository, sha, branch)?
  while ! pending.is_empty() and attempts > 1 {
    time.sleep(1s * pause)
    attempts -= 1
    pending = unfinished(repository, sha, branch)?
  }
  guard pending.is_empty() else { fail f"waiting for required CI at {sha}: {pending.join(", ")}" }
  require_other_manual_checks(repository, sha, arguments[4]) when event == "workflow_dispatch"
  print "green"
}
