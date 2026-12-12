##! Native test origin coverage: every frozen upstream test has a native test or a reason.
##!
##! A native test claims an upstream test with a comment line immediately above
##! its `test` declaration, anywhere under `core/tests` or `tests/xsh`. The tag
##! names the suite and the frozen ID: `uutils test_basename::test_help`,
##! `gnu tests/ls/color-norm.sh` or `busybox awk/awk -F case 0`, after
##! `# origin:`. A test that is deliberately not ported (it stays a Rust boundary
##! test or needs facilities XSH tests cannot have) is listed with a reason in
##! `core/tests/origins/exceptions.json` as `{"<suite> <id>": "reason"}`.
##!
##! The report lists frozen tests with neither, detached or duplicate origin
##! tags, tags that name no frozen test, and invalid exception entries. Strict
##! mode fails when any of those is present.
##!
##!     xsh dev/checks/origins.xsh -- [--root DIR] [--suite uutils|gnu|busybox] [--util NAME] [--strict]

## The frozen upstream test IDs by suite and utility, relative to the repository root.
export const FREEZE = "core/tests/origins/freeze.json"

## The frozen tests that are deliberately not ported, with a reason each, relative to the repository root.
export const EXCEPTIONS = "core/tests/origins/exceptions.json"

## The repository directories whose `.xsh` files may claim origins.
export const TEST_ROOTS = ["core/tests", "tests/xsh"]

## The upstream suites a tag may name.
export const SUITES = ["uutils", "gnu", "busybox"]

const TAG = rx"^\s*#\s*origin:\s*(uutils|gnu|busybox)\s+(.+?)\s*$"
const TEST_DECLARATION = rx"^\s*test\s+[A-Za-z_][A-Za-z0-9_]*\s*\{"

## Origin tags found in the test sources: the files that claim each
## `SUITE ID`, and the tags that are not directly above a test declaration.
export type Claims = {found: Map[List[Str]], detached: List[Str]}

## A coverage report and whether strict mode rejects it.
export type Report = {lines: List[Str], failed: Bool}

## Which frozen tests the counts and the unmapped list cover; null selects every suite or utility.
export type Scope = {suite: Str? = null, util: Str? = null}

## Origin tags in one source file at the repository-relative `source_path`.
export pure tags_in(source_path: Str, source: Str) -> Claims {
  var found: Map[List[Str]] = {}
  let lines = source.lines()
  let detached = collect {
    for index in range(lines.len()) {
      let line = lines[index]
      continue unless "origin:" in line
      let tag = TAG.captures(line)
      continue when tag.is_empty()
      if index + 1 >= lines.len() or ! TEST_DECLARATION.matches(lines[index + 1]) {
        yield f"{source_path}:{index + 1}"
        continue
      }
      let key = f"{tag[1]} {tag[2]}"
      found[key] = [@found.get(key) ?? [], source_path]
    }
  }
  Claims(found:, detached:)
}

## Collects the origin tags of every `.xsh` file under the test roots.
export proc claims(root: Path) [fs, error] -> Result[Claims, Error] {
  var found: Map[List[Str]] = {}
  var detached = []
  for test_root in TEST_ROOTS {
    let base = fp"{root}/{test_root}"
    continue unless base.exists()
    let files = fs.walk(base, gitignore: false, stat: false, hidden: true)? |> where .kind != "dir" and .name.ends_with(".xsh") |> map .path |> sort()
    for file in files {
      let file_claims = tags_in(file.relative_to(root).display(), file.read_text()?)
      for {key, value: paths} in file_claims.found {
        found[key] = [@found.get(key) ?? [], @paths]
      }
      detached += file_claims.detached
    }
  }
  Claims(found:, detached:)
}

## Builds the coverage report for frozen tests, claims and exceptions.
## `exceptions` is the decoded exceptions file; a missing file counts as an empty object.
export pure coverage(freeze: Map[Map[List[Str]]], exceptions: Any, claimed: Claims, scope: Scope = Scope()) -> Report {
  var reasons: Map[Any] = {}
  var shape_invalid = false
  if let Ok(entries) = exceptions.require(Map[Any]) { reasons = entries } else { shape_invalid = true }
  var frozen_keys: Set[Str] = set.empty()
  var totals: Map[Int] = {}
  var mapped: Map[Int] = {}
  let missing = collect {
    for {key: suite, value: by_util} in freeze {
      for {key: util, value: ids} in by_util {
        for test_id in ids {
          let key = f"{suite} {test_id}"
          frozen_keys = frozen_keys.add(key)
          continue when (scope.suite != null and suite != scope.suite) or (scope.util != null and util != scope.util)
          totals[suite] = (totals.get(suite) ?? 0) + 1
          if key in claimed.found or key in reasons {
            mapped[suite] = (mapped.get(suite) ?? 0) + 1
          } else {
            yield key
          }
        }
      }
    }
  }
  let stray = claimed.found.keys() |> where { |key| key not in frozen_keys }
  let unknown = reasons.keys() |> where { |key| key not in frozen_keys }
  let empty_reasons = collect {
    for {key, value: reason} in reasons {
      let text = if let Ok(given) = reason.require(Str) { given } else { "" }
      yield key when text.trim().is_empty()
    }
  }
  let duplicates = collect {
    for {key, value: paths} in claimed.found { yield key when paths.len() > 1 }
  }
  let lines = collect {
    for {key: suite, value: total} in totals {
      yield f"{suite}: {mapped.get(suite) ?? 0}/{total} frozen tests have a native test or a reason"
    }
    yield "exceptions file must contain an object mapping frozen test IDs to reasons" when shape_invalid
    yield f"{unknown.len()} exception keys name no frozen test (first: {unknown[0]})" unless unknown.is_empty()
    yield f"{empty_reasons.len()} exception entries need a non-empty reason string (first: {empty_reasons[0]})" unless empty_reasons.is_empty()
    yield f"{claimed.detached.len()} origin tags are not immediately above a test declaration (first: {claimed.detached[0]})" unless claimed.detached.is_empty()
    yield f"{stray.len()} origin tags name no frozen test (first: {stray[0]})" unless stray.is_empty()
    yield f"{duplicates.len()} upstream tests are claimed twice (first: {duplicates[0]})" unless duplicates.is_empty()
    yield f"{missing.len()} frozen tests are unmapped (first: {missing[0]})" unless missing.is_empty()
  }
  let invalid = shape_invalid or ! unknown.is_empty() or ! empty_reasons.is_empty() or ! claimed.detached.is_empty() or ! duplicates.is_empty()
  Report(lines:, failed: invalid or ! missing.is_empty() or ! stray.is_empty())
}

## Reports origin coverage for the repository at `root`.
export proc report(root: Path, scope: Scope = Scope()) [fs, error] -> Result[Report, Error] {
  let freeze = json.read(fp"{root}/{FREEZE}")?.require(Map[Map[List[Str]]])?
  let exceptions_file = fp"{root}/{EXCEPTIONS}"
  let exceptions = if exceptions_file.exists() { json.read(exceptions_file)? } else { json.decode("{}")? }
  coverage(freeze, exceptions, claims(root)?, scope:)
}

## Checks origin coverage strictly: fails with the report when anything is unmapped or invalid.
export proc check(root: Path) [fs, error] -> Result[Str, Error] {
  let outcome = report(root)?
  guard ! outcome.failed else { fail outcome.lines.join("\n") }
  outcome.lines.join("\n")
}

type Options = {root: Str, suite: Str, util: Str, strict: Bool}

proc main(...argv: List[Str]) [fs, error, io] {
  let options: Options = cli.parse(argv, {
    root: {form: "--root PATH", default: "."},
    suite: {form: "--suite SUITE", default: ""},
    util: {form: "--util NAME", default: ""},
    strict: {form: "--strict", default: false},
  })?
  guard options.suite == "" or options.suite in SUITES else { eprint f"--suite must be one of {SUITES.join(", ")}"; exit 2 }
  let scope = Scope(
    suite: if options.suite == "" { null } else { options.suite },
    util: if options.util == "" { null } else { options.util },
  )
  let outcome = report(fp"{options.root}", scope:)?
  for line in outcome.lines { print $line }
  exit 1 when options.strict and outcome.failed
}
