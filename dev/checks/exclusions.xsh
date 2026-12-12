##! Validates `core/tests/origins/exclusions.json`: per test, categorized and explained.
##!
##! Upstream test exclusions are exact uutils test IDs (`test_<util>::function`),
##! never whole modules. Each has a utility, a category from the closed list
##! below and a reason. With a uutils checkout (`UUTILS_ROOT`), every ID must
##! also name a test in the pinned tree, so a stale exclusion cannot stay after
##! upstream renames or removes a test. Excluded tests still count in the totals
##! as `excluded`; the denominator never shrinks.
##!
##!     xsh dev/checks/exclusions.xsh -- [--root DIR] [--uutils-root DIR]

## The exclusion list, relative to the repository root.
export const EXCLUSIONS = "core/tests/origins/exclusions.json"

## The closed list of exclusion categories, with what each one means.
export const CATEGORIES: Map[Str] = {
  selinux: "needs SELinux",
  smack: "needs SMACK",
  "needs-root": "requires privileges the harness does not grant",
  "host-oracle": "compares against a host tool that the clean environment does not have",
  "help-text": "asserts uutils-specific help or version text",
  "uutils-internal": "exercises uutils itself, not command behavior",
  platform: "tests another platform's behavior",
  "clap-wording": "asserts clap's diagnostic wording; XSH follows GNU getopt_long wording",
  "gnu-semantics": "asserts behavior that conflicts with the pinned GNU behavior XSH follows",
  "uutils-extension": "asserts a uutils extension GNU does not have; XSH follows GNU",
  "thread-model": "traces the process with strace without -f and expects a syscall on the main thread; XSH evaluates scripts on one worker thread",
}

const ID = rx"^test_([a-z0-9_]+)::([A-Za-z0-9_:]+)$"
const RSTEST_CASE = rx"^case_([0-9]+)_(\w+)$"
const CASE_ATTRIBUTE = rx"(?m)^[ \t]*#\[case(?:::(\w+))?(?:\(|\])"
# A reason shorter than this cannot explain an exclusion.
const MIN_REASON = 20

type ExclusionFile = {tests: List[Any]}

## The problems found in an exclusion list and the number of distinct IDs in it.
export type Validation = {problems: List[Str], seen: Int}

# The parts of an ID come from `ID`, so they hold only word characters and need
# no regex escaping.
proc declares(source: Str, function: Str) [error] -> Result[Bool, Error] {
  regex.compile(f"\\bfn {function}\\b")?.matches(source)
}

## Whether the test path of an exclusion ID (`function`, `module::function` or
## an rstest `function::case_N_name`) names a test in the upstream test source.
export proc test_id_exists(test_path: Str, source: Str) [error] -> Result[Bool, Error] {
  let parts = test_path.split("::")
  let case = RSTEST_CASE.captures(parts[-1])
  let function_parts = if case.is_empty() { parts } else { parts[..parts.len() - 1] }
  let functions: List[Str] = collect {
    for part in function_parts { yield part when declares(source, part) }
  }
  return false when functions.is_empty()
  return true when case.is_empty()

  let function = functions[-1]
  let declaration = regex.compile(f"(?m)((?:^[ \\t]*#\\[[^\\n]*\\][ \\t]*\\n)+)^[ \\t]*fn\\s+{function}\\b")?.captures(source)
  return false when declaration.is_empty()
  let cases = [CASE_ATTRIBUTE.captures(found.text)[1] for found in CASE_ATTRIBUTE.find(declaration[1])]
  let ordinal = case[1] as Int
  1 <= ordinal and ordinal <= cases.len() and cases[ordinal - 1] == case[2]
}

# A field of a decoded exclusion as text, null when it is missing or not text.
pure text_field(entry: Map[Any], name: Str) -> Str? {
  let value = entry.get(name) ?? null
  return null when value == null
  if let Ok(text) = value.require(Str) { text } else { null }
}

pure shown(value: Str?) -> Str {
  if value == null { "null" } else { f"'{value}'" }
}

## Validates decoded exclusion entries. With `uutils_root`, each ID must also
## name a test in that uutils checkout. Returns one problem per defect and the
## number of distinct IDs.
export proc exclusion_problems(entries: List[Any], uutils_root: Path? = null) [fs, error] -> Result[Validation, Error] {
  var sources: Map[Str] = {}
  var seen: Set[Str] = set.empty()
  let problems: List[Str] = collect {
    for raw in entries {
      let entry = raw.require(Map[Any])?
      let test_id = text_field(entry, "id") ?? ""
      let parts = ID.captures(test_id)
      if parts.is_empty() {
        let shown_id = if test_id == "" { "<missing id>" } else { test_id }
        yield f"{shown_id}: not an exact `test_<util>::function` ID (module-wide exclusions are rejected)"
        continue
      }
      yield f"{test_id}: listed twice" when test_id in seen
      seen = seen.add(test_id)
      let util = parts[1]
      let utility = text_field(entry, "utility")
      yield f"{test_id}: utility must be '{util}', found {shown(utility)}" when utility != util
      let category = text_field(entry, "category")
      if category == null or category not in CATEGORIES {
        yield f"{test_id}: category {shown(category)} is not one of {CATEGORIES.keys().join(", ")}"
      }
      let reason = text_field(entry, "reason") ?? ""
      yield f"{test_id}: needs a reason that explains the exclusion" when reason.trim().count_chars() < MIN_REASON
      if uutils_root != null {
        if util not in sources {
          let file = fp"{uutils_root}/tests/by-util/test_{util}.rs"
          sources[util] = if file.exists() { file.read_text()? } else { "" }
        }
        yield f"{test_id}: no such test in the pinned uutils tree" unless test_id_exists(parts[2], sources[util])
      }
    }
  }
  Validation(problems:, seen: seen.len())
}

## Checks the exclusion list of the repository at `root`. With `uutils_root`,
## every ID must also name a test in that uutils checkout.
export proc check(root: Path, uutils_root: Path? = null) [fs, error] -> Result[Str, Error] {
  let data = json.read(fp"{root}/{EXCLUSIONS}")?.require(ExclusionFile)?
  let outcome = exclusion_problems(data.tests, uutils_root:)?
  guard outcome.problems.is_empty() else { fail ["exclusions check failed:", @[f"  {line}" for line in outcome.problems]].join("\n") }
  f"exclusions: {outcome.seen} per-test exclusion(s), all categorized and explained"
}

type Options = {root: Str, uutils_root: Str}

proc main(...argv: List[Str]) [fs, env, error, io] {
  let options: Options = cli.parse(argv, {
    root: {form: "--root PATH", default: "."},
    uutils_root: {form: "--uutils-root PATH", default: ""},
  })?
  let uutils_text = if options.uutils_root == "" { env.get("UUTILS_ROOT") ?? "" } else { options.uutils_root }
  let uutils_root: Path? = if uutils_text == "" { null } else { fp"{uutils_text}" }
  match check(fp"{options.root}", uutils_root:) {
    Ok(summary) => print $summary
    Err(error) => { eprint $error.message; exit 1 }
  }
}
