type Label = {name: Str}
type Owner = {login: Str}
type Pull = {number: Int, headRefName: Str, headRepositoryOwner: Owner, isDraft: Bool, labels: List[Label]}
type Options = {base: Str, numbers: List[Int], exclude: List[Int], labels: List[Str], push: Bool}
type Outcome = {branch: Str, included: List[Int], skipped: List[Int]}
enum Skip { Excluded, Draft, Labeled }

pure help() -> Str {
  "usage: cargo dev pr-batch [PR...] [--base REF] [--exclude N...] [--skip-label LABEL] [--push]"
}

pure parse(arguments: List[Str]) -> Result[Options, Error] {
  var base = "origin/master"
  var numbers = []
  var exclude = []
  var labels = ["do-not-merge"]
  var push = false
  var i = 0
  while i < arguments.len() {
    let arg = arguments[i]
    if arg == "--exclude" {
      i += 1
      guard i < arguments.len() else { fail "--exclude requires a PR number" }
      guard ! arguments[i].starts_with("--") else { fail "--exclude requires a PR number" }
      while i < arguments.len() and ! arguments[i].starts_with("--") {
        let number = arguments[i] as Int
        guard number > 0 else { fail "PR numbers must be positive" }
        exclude += [number]
        i += 1
      }
    } else if arg in ["--base", "--skip-label"] {
      guard i + 1 < arguments.len() else { fail f"{arg} requires a value" }
      let value = arguments[i + 1]
      match arg {
        "--base" => base = value
        else => labels += [value]
      }
      i += 2
    } else if arg == "--push" {
      push = true
      i += 1
    } else {
      let number = arg as Int
      guard number > 0 else { fail "PR numbers must be positive" }
      numbers += [number]
      i += 1
    }
  }
  {base: base, numbers: numbers, exclude: exclude, labels: labels, push: push}
}

proc execute(root: Path, arguments: List[Str]) [fs, process, env, time, error, io] -> Result[Outcome, Error] {
  let options = parse(arguments)?
  let response = run.text gh pr list --limit 1000 --json number,headRefName,headRepositoryOwner,isDraft,labels
  let pulls = json.decode(response)?.require(List[Pull])?
  let available = [pull.number for pull in pulls]
  for number in options.numbers {
    guard number in available else { fail f"open PR #{number} not found" }
  }
  let work = fp"{root}/.work/wt"
  work.mkdir()
  let day = time.format(time.now() * 1000000, "%Y-%m-%d", utc: true)?
  var suffix = 0
  var branch = f"integrate/pr-batch-{day}"
  loop {
    let local = run.capture --text git -C $root show-ref --verify --quiet f"refs/heads/{branch}"
    guard local.status.ok or local.status.exited_with(1) else { fail f"cannot inspect local branches: {local.stderr}" }
    let remote = run.capture --text git -C $root ls-remote --exit-code --heads origin f"refs/heads/{branch}"
    guard remote.status.ok or remote.status.exited_with(2) else { fail f"cannot inspect origin: {remote.stderr}" }
    break when ! local.status.ok and remote.status.exited_with(2)
    suffix += 1
    branch = f"integrate/pr-batch-{day}-{suffix}"
  }
  let integration = fp"{work}/pr-batch-{day}-{suffix}"
  let scratch = fp"{work}/pr-batch-{day}-{suffix}-rebase"
  run git -C $root worktree add -q -b $branch $integration $options.base
  var included = []
  var skipped = []
  print "PR\tstatus\treason"
  for pull in pulls |> sort-by .number {
    continue when ! options.numbers.is_empty() and pull.number not in options.numbers
    let reason: Skip? = if pull.number in options.exclude { Excluded } else if pull.isDraft { Draft } else if ! [label.name for label in pull.labels if label.name in options.labels].is_empty() { Labeled } else { null }
    if let skipped_reason = reason {
      skipped += [pull.number]
      let description = match skipped_reason { Excluded => "excluded", Draft => "draft", Labeled => "label" }
      print f"{pull.number}\tskipped\t{description}"
      continue
    }
    let refspec = f"refs/pull/{pull.number}/head"
    run git -C $root fetch -q origin $refspec
    let head = (run.text git -C $root rev-parse FETCH_HEAD).trim()
    let fork = (run.text git -C $root merge-base $options.base $head).trim()
    let tip = (run.text git -C $integration rev-parse HEAD).trim()
    run git -C $root worktree add -q --detach $scratch $head
    let rebased = run.capture --text git -C $scratch rebase --reapply-cherry-picks --empty=keep --onto $tip $fork
    if ! rebased.status.ok {
      let conflicts = (run.text git -C $scratch diff --name-only --diff-filter=U).trim()
      guard conflicts != "" else { fail f"rebase #{pull.number} failed: {rebased.stderr}" }
      run git -C $scratch rebase --abort
      run git -C $root worktree remove $scratch
      skipped += [pull.number]
      print f"{pull.number}\tskipped\tconflict: {conflicts}"
      continue
    }
    let rebased_head = (run.text git -C $scratch rev-parse HEAD).trim()
    if rebased_head == tip {
      run git -C $root worktree remove $scratch
      skipped += [pull.number]
      print f"{pull.number}\tskipped\talready integrated"
      continue
    }
    let message = f"Merge pull request #{pull.number} from {pull.headRepositoryOwner.login}/{pull.headRefName}"
    run git -C $integration merge --no-ff -m $message $rebased_head
    run git -C $root worktree remove $scratch
    included += [pull.number]
    print f"{pull.number}\tincluded\t"
  }
  if options.push {
    run git -C $root push origin f"refs/heads/{branch}:refs/heads/{branch}"
    run gh workflow run ci.yml --ref $branch
    run gh workflow run lint.yml --ref $branch
  }
  print f"branch: {branch}"
  {branch: branch, included: included, skipped: skipped}
}

proc main(...arguments: List[Str]) [fs, process, env, time, error, io] {
  if arguments == ["--help"] or arguments == ["-h"] {
    print (help())
    return
  }
  let _ = execute(fs.cwd()?, arguments)?
}
