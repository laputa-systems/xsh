error OrderError =
  Conflict(path: Path, owner: Str) |
  Pair(second: Str, first: Str) |
  Triple(zulu: Int, mike: Str, alpha: Bool)

error FetchError =
  # A variant without a payload carries only its message.
  Usage |
  Offline : Timeout |
  Rejected(url: Str, status: Int) |
  Refused(message: Str, port: Int) : PermissionDenied, Timeout

error OptionalError = Failed

type OptionalErrorSource = {load: proc() -> OptionalError?}

proc load_optional_error() -> OptionalError? {
  .Failed("optional failure")
}

let optional_error_source: OptionalErrorSource = OptionalErrorSource(load_optional_error)

pure count_of(text: Str, needle: Str) -> Int {
  text.split(needle).len() - 1
}

pure fetch_label(error: Error) -> Str {
  match Err(error) {
    Err(FetchError.Usage {message}) => f"usage: {message}"
    Err(FetchError.Offline) => "offline"
    Err(FetchError.Rejected {url, status}) => f"{url} answered {status}"
    Err(FetchError.Refused {message, port}) => f"{message} on {port}"
    else => "other"
  }
}

pure pair_fields(error: Error) -> Str {
  match Err(error) {
    Err(OrderError.Pair {second, first}) => f"second={second} first={first}"
    Err(OrderError.Triple {zulu, mike, alpha}) => f"zulu={zulu} mike={mike} alpha={alpha}"
    Err(OrderError.Conflict {path: file, owner}) => f"path={file} owner={owner}"
    else => "other"
  }
}

test test_positional_error_arguments_fill_fields_in_declaration_order {
  assert pair_fields(OrderError.Triple(1, "m", true)) == "zulu=1 mike=m alpha=true"
  assert pair_fields(OrderError.Triple(1, alpha: true, mike: "m")) == "zulu=1 mike=m alpha=true"
  assert pair_fields(OrderError.Triple(1, "m", alpha: false)) == "zulu=1 mike=m alpha=false"
}

test test_error_equality_ignores_argument_order {
  assert OrderError.Pair(second: "s", first: "f") == OrderError.Pair(first: "f", second: "s")
  assert OrderError.Pair(second: "s", first: "f") != OrderError.Pair(second: "f", first: "s")
  assert OrderError.Triple(1, "m", true) == OrderError.Triple(alpha: true, mike: "m", zulu: 1)
  assert pair_fields(OrderError.Conflict(owner: "o", path: p"x")) == "path=x owner=o"
}

test test_target_typed_error_arguments_fill_fields_in_declaration_order {
  let inferred: OrderError = .Triple(1, "m", true)
  assert pair_fields(inferred) == "zulu=1 mike=m alpha=true"
  assert inferred == OrderError.Triple(1, "m", true)
}

test test_error_arguments_evaluate_in_source_order { |ctx|
  let executed = test.expect(
    ctx,
    r"""error E = Mixed(second: Int, first: Str) | Pair(left: Int, right: Int)
proc marked(value: Int) -> Int {
  print $value
  return value
}
proc labeled(value: Str) -> Str {
  print $value
  return value
}
match Err(E.Mixed(marked(1), labeled("b"))) {
  Err(E.Mixed {second, first}) => print f"second={second} first={first}"
  else => print "other"
}
match Err(E.Pair(right: marked(2), left: marked(3))) {
  Err(E.Pair {left, right}) => print f"left={left} right={right}"
  else => print "other"
}
""",
    status: 0,
  )?
  assert executed.stdout == """1
b
second=1 first=b
2
3
left=3 right=2
"""
}

test test_narrowed_optional_error_pattern_from_callable_field {
  let possible = optional_error_source.load()
  if possible != null {
    assert possible is .Failed
    assert possible.message == "optional failure"
  } else {
    assert false, "expected the callable field to return an error"
  }
}

test test_narrowed_optional_error_pattern_rejects_unrelated_family { |ctx|
  let rejected = test.run_script(
    ctx,
    """error ExpectedError = Failed(message: Str)
error OtherError = Failed(message: Str)
let possible: ExpectedError? = ExpectedError.Failed("failure")
if possible != null {
  assert possible is OtherError.Failed
}
""",
  )?
  assert ! rejected.success, rejected.stderr
  assert "err[check.pattern-type]" in rejected.stderr
}

test test_structured_error_runs_on_forced_frames { |ctx|
  let output = test.run_xsh(
    ctx,
    r"""error E = Failed(message: Str, code: Int) : Timeout
let problem = E.Failed("no route", 17)
assert problem == E.Failed("no route", 17)
assert problem.message == "no route"
assert problem is Timeout
""",
  )?
  assert output.status == 0, output.stderr
}

test test_positional_error_arguments_are_checked_against_declaration_order { |ctx|
  let swapped = test.run_script(
    ctx,
    """error E = Triple(zulu: Int, mike: Str, alpha: Bool)
let triple = E.Triple("m", 1, true)
""",
  )?
  assert ! swapped.success, swapped.stderr
  assert "check.type-mismatch" in swapped.stderr
  assert "expected Int, found Str" in swapped.stderr

  let extra = test.run_script(
    ctx,
    """error E = Triple(zulu: Int, mike: Str, alpha: Bool)
let triple = E.Triple(1, "m", true, 4)
""",
  )?
  assert ! extra.success, extra.stderr
  assert "too many error constructor arguments" in extra.stderr
}

test test_error_families_declare_variants_payloads_and_facets {
  assert fetch_label(FetchError.Rejected("https://example.test", 503)) == "https://example.test answered 503"
  assert fetch_label(FetchError.Refused("refused", 22)) == "refused on 22"
  assert fetch_label(FetchError.Offline()) == "offline"
  let offline: Error = FetchError.Offline("no route")
  assert offline is Timeout == true
  assert offline is PermissionDenied == false
  let refused: Error = FetchError.Refused("refused", 22)
  assert refused is PermissionDenied == true
  assert refused is Timeout == true
  let usage: Error = FetchError.Usage("bad flag")
  assert usage is Timeout == false
}

test test_payloadless_variants_take_their_message_positionally {
  assert FetchError.Usage("not a URL").message == "not a URL"
  assert FetchError.Usage().message == "FetchError.Usage"
  assert fetch_label(FetchError.Usage("not a URL")) == "usage: not a URL"
  assert fetch_label(FetchError.Usage()) == "usage: FetchError.Usage"
  assert fetch_label(FetchError.Offline("no route")) == "offline"
  assert FetchError.Usage("a") == FetchError.Usage("a")
  assert FetchError.Usage("a") != FetchError.Usage("b")
  assert FetchError.Usage() == FetchError.Usage("FetchError.Usage")
  let inferred: FetchError = .Usage("inferred")
  assert inferred.message == "inferred"
  assert inferred == FetchError.Usage("inferred")
}

test test_declared_payloads_keep_their_message_rule {
  assert FetchError.Rejected("https://example.test", 503).message == "FetchError.Rejected"
  assert FetchError.Refused("refused", 22).message == "refused"
  assert FetchError.Refused(port: 22, message: "refused").message == "refused"
}

test test_payloadless_variants_reject_other_arguments { |ctx|
  let named = test.run_script(
    ctx,
    """error E = Usage | Other(code: Int)
let usage = E.Usage(message: "named")
""",
  )?
  assert ! named.success, named.stderr
  assert "check.error-constructor" in named.stderr
  assert "pass its message positionally" in named.stderr

  let extra = test.run_script(
    ctx,
    """error E = Usage | Other(code: Int)
let usage = E.Usage("one", "two")
""",
  )?
  assert ! extra.success, extra.stderr
  assert "check.arity" in extra.stderr

  let typed = test.run_script(
    ctx,
    """error E = Usage | Other(code: Int)
let usage = E.Usage(1)
""",
  )?
  assert ! typed.success, typed.stderr
  assert "check.type-mismatch" in typed.stderr
  assert "expected Str, found Int" in typed.stderr

  let field = test.run_script(
    ctx,
    """error E = Usage | Other(code: Int)
match Err(E.Usage("x")) {
  Err(E.Usage {code}) => print $code
  else => print "other"
}
""",
  )?
  assert ! field.success, field.stderr
  assert "check.pattern-field" in field.stderr

  let missing = test.run_script(
    ctx,
    """error E = Usage | Other(code: Int)
let other = E.Other()
""",
  )?
  assert ! missing.success, missing.stderr
  assert "missing error payload field" in missing.stderr
}

test test_brace_error_declarations_are_rejected_with_the_pipe_spelling { |ctx|
  for case in [
    {source: "error E {\n    Usage\n    Other(code: Int)\n}\n", rewrite: "error E = Usage | Other(code: Int)"},
    {source: "error E { Usage }\n", rewrite: "error E = Usage"},
    {source: "export error E {\n    A(file: Path,\n      message: Str)\n    B : Timeout\n}\n", rewrite: "error E = A(file: Path, message: Str) | B : Timeout"},
  ] {
    let rejected = test.run_script(ctx, case.source)?
    assert ! rejected.success, rejected.stderr
    assert "parse.error-brace-declaration" in rejected.stderr, rejected.stderr
    assert case.rewrite in rejected.stderr, rejected.stderr
  }

  let empty = test.run_script(ctx, "error E {\n}\n")?
  assert ! empty.success, empty.stderr
  assert "parse.error-variant" in empty.stderr, empty.stderr

  let generic = test.run_script(
    ctx,
    """error E[T] {
    Usage
}
""",
  )?
  assert ! generic.success, generic.stderr
  assert "parse.generic-error-family" in generic.stderr, generic.stderr
}

test test_error_families_export_and_match_across_modules { |ctx|
  let root = test.temp_dir(ctx, name: "error-family-module")?
  fp"{root}/fetch.xsh".write_atomic("""##! Fetch failures.
## Why a fetch failed.
export error FetchError = Usage | Rejected(url: Str, status: Int) : PermissionDenied
## Fails with a usage error.
export proc refuse(reason: Str) -> Result[Unit, FetchError] {
  return Err(.Usage(reason))
}
""")
  let executed = test.expect(
    ctx,
    r"""use fetch
match fetch.refuse("not a URL") {
  Err(fetch.FetchError.Usage {message}) => print f"usage: {message}"
  else => print "other"
}
print ${fetch.FetchError.Usage().message}
print ${fetch.FetchError.Usage("local").message}
let rejected: Error = fetch.FetchError.Rejected("https://example.test", 403)
print ${rejected is PermissionDenied}
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert executed.stdout == """usage: not a URL
FetchError.Usage
local
true
"""
}

test test_prefer_implicit_message_fix_preserves_behavior_and_converges { |ctx|
  let root = test.temp_dir(ctx, name: "implicit-message-lint")?
  let source = r"""error ProofError = Usage(message: Str) | Failed(kind: Str, message: Str) | Missing(message: Str) : NotFound

error StageError = Skipped(message: Str) | Broken(detail: Str)

proc check(name: Str) -> Result[Unit, ProofError] {
  let message = f"no {name}"
  return Err(ProofError.Usage(message: "empty name")) when name == ""
  return Err(.Missing(message:)) when name == "gone"
  return Err(ProofError.Failed(kind: "kind", message:)) when name == "bad"
}

for name in ["", "gone", "bad", "ok"] {
  match check(name) {
    Err(ProofError.Usage {message}) => print f"usage: {message}"
    Err(ProofError.Missing {message: text}) => print f"missing: {text}"
    Err(error) => print $error.message
    Ok(_) => print "ok"
  }
}
print ${StageError.Skipped("positional already").message}
print ${StageError.Broken("detail").message}
"""
  let before = test.expect(ctx, source, status: 0)?
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(source)
  let first = run.capture --text "xsht" lint --only lint.prefer-implicit-message $candidate
  assert first.status.exited_with(1), first.stderr
  assert "lint.prefer-implicit-message" in first.stderr
  assert "`Usage` takes its message positionally" in first.stderr, first.stderr
  assert "variant `Missing` restates the message every error carries" in first.stderr, first.stderr
  assert "first pass the message positionally at each `Usage(message: ...)` call" in first.stderr, first.stderr
  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-implicit-message $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = candidate.read_text()?
  assert "error ProofError = Usage | Failed(kind: Str, message: Str) | Missing : NotFound" in fixed, fixed
  assert "error StageError = Skipped | Broken(detail: Str)\n" in fixed, fixed
  assert "ProofError.Usage(\"empty name\")" in fixed, fixed
  assert "Err(.Missing(message))" in fixed, fixed
  assert "ProofError.Failed(kind: \"kind\", message:)" in fixed, fixed
  let after = test.expect(ctx, fixed, status: 0)?
  assert after.stdout == before.stdout
  let second = run.capture --text "xsht" lint --only lint.prefer-implicit-message $candidate
  assert second.status.exited_with(0), second.stderr
}

test test_prefer_implicit_message_preserves_exported_payloads { |ctx|
  let root = test.temp_dir(ctx, name: "implicit-message-exported")?
  let module_source = """##! Fetch failures.
## Why a fetch failed.
export error FetchError = Usage(message: Str) | Rejected(url: Str, status: Int)
## Fails with a usage error.
export proc refuse(reason: Str) -> Result[Unit, FetchError] {
  return Err(FetchError.Usage(message: reason))
}
"""
  let module_file = fp"{root}/fetch.xsh"
  module_file.write_atomic(module_source)
  let importer_source = r"""use fetch
match fetch.refuse("not a URL") {
  Err(fetch.FetchError.Usage {message}) => print f"usage: {message}"
  else => print "other"
}
print ${fetch.FetchError.Usage(message: "imported").message}
"""
  let module_env = {XSH_MODULE_PATH: root.display()}
  let before = test.expect(ctx, importer_source, status: 0, args: [], env: module_env)?
  let importer = fp"{root}/main.xsh"
  importer.write_atomic(importer_source)

  let reported = run.capture --text "xsht" lint --only lint.prefer-implicit-message $module_file
  assert reported.status.exited_with(1), reported.stderr
  assert "`Usage` takes its message positionally" in reported.stderr, reported.stderr
  assert "`FetchError` is exported" not in reported.stderr, reported.stderr
  assert "delete `(message: Str)` here" not in reported.stderr, reported.stderr
  assert "help: declare the variant without a payload" not in reported.stderr, reported.stderr

  # Positional call sites remain safe to fix; the exported field stays.
  let fixing_module = run.capture --text "xsht" lint --fix --only lint.prefer-implicit-message $module_file
  assert fixing_module.status.exited_with(0), fixing_module.stderr
  let fixed_module = module_file.read_text()?
  assert "export error FetchError = Usage(message: Str) | Rejected(url: Str, status: Int)" in fixed_module, fixed_module
  assert "Err(FetchError.Usage(reason))" in fixed_module, fixed_module
  let remaining = run.capture --text "xsht" lint --only lint.prefer-implicit-message $module_file
  assert remaining.status.exited_with(0), remaining.stderr
  assert "takes its message positionally" not in remaining.stderr, remaining.stderr
  let fixing_importer = run.capture --text "xsht" lint --fix --only lint.prefer-implicit-message $importer
  assert ! fixing_importer.status.exited_with(2), fixing_importer.stderr
  let fixed_importer = importer.read_text()?
  assert "fetch.FetchError.Usage(\"imported\")" in fixed_importer, fixed_importer
  let after = test.expect(ctx, fixed_importer, status: 0, args: [], env: module_env)?
  assert after.stdout == before.stdout

  # With every call positional, an explicit payload removal preserves this
  # consumer, including its match on the message.
  module_file.write_atomic(fixed_module.replace("Usage(message: Str)", with: "Usage"))
  let migrated = test.expect(ctx, fixed_importer, status: 0, args: [], env: module_env)?
  assert migrated.stdout == before.stdout

  # A named constructor in an importer still depends on the exported field.
  let stale = test.expect(ctx, importer_source, status: 2, args: [], env: module_env)?
  assert "err[check.error-constructor]" in stale.stderr, stale.stderr
  assert count_of(stale.stderr, "err[") == 1, stale.stderr
}

test test_prefer_implicit_message_is_on_without_being_named { |ctx|
  let root = test.temp_dir(ctx, name: "implicit-message-default")?
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(r"""error ProofError = Usage(message: Str) | Other(code: Int)
print ${ProofError.Usage(message: "named").message}
print ${ProofError.Other(code: 2).message}
""")
  let linted = run.capture --text "xsht" lint $candidate
  assert linted.status.exited_with(1), linted.stderr
  assert "warn[lint.prefer-implicit-message]: `Usage` takes its message positionally" in linted.stderr, linted.stderr
}

# A module reached through the linted root is counted from the check of the
# root's program. Each file's calls count toward its own family only, even
# where the root and the module declare a family of the same name.
test test_prefer_implicit_message_counts_each_file_of_a_program_apart { |ctx|
  let root = test.temp_dir(ctx, name: "implicit-message-program")?
  let module_file = fp"{root}/steps.xsh"
  module_file.write_atomic("""##! Steps.

error StepError = Skipped(message: Str) | Broken(code: Int)

## Describe a step.
export pure describe(step: Int) -> Str {
  if step == 0 {
    return StepError.Skipped("nothing to do").message
  }
  StepError.Broken(code: step).message
}
""")
  let main_source = r"""use steps

error StepError = Skipped(message: Str) | Broken(code: Int)

print steps.describe(0)
print ${StepError.Skipped(message: "named here").message}
print ${StepError.Broken(code: 2).message}
"""
  let main = fp"{root}/main.xsh"
  main.write_atomic(main_source)
  let module_env = {XSH_MODULE_PATH: root.display()}
  let before = test.expect(ctx, main_source, status: 0, args: [], env: module_env)?

  # The module's calls are positional, so its declaration is fixed at once;
  # the root's waits for its named call.
  let first = run.capture --text "xsht" lint --only lint.prefer-implicit-message $main
  assert first.status.exited_with(1), first.stderr
  assert count_of(first.stderr, "help: declare the variant without a payload") == 1, first.stderr
  assert count_of(first.stderr, "first pass the message positionally") == 1, first.stderr
  assert count_of(first.stderr, "help: pass the message positionally") == 1, first.stderr

  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-implicit-message $main
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = main.read_text()?
  assert "error StepError = Skipped | Broken(code: Int)" in fixed, fixed
  assert "StepError.Skipped(\"named here\")" in fixed, fixed
  assert "error StepError = Skipped | Broken(code: Int)" in module_file.read_text()?
  let after = test.expect(ctx, fixed, status: 0, args: [], env: module_env)?
  assert after.stdout == before.stdout
  let second = run.capture --text "xsht" lint --only lint.prefer-implicit-message $main
  assert second.status.exited_with(0), second.stderr
}

# `lint.prefer-fail` advises when changing an error family would change its
# meaning. Safe message edits can still remove the sole payload while keeping
# the nominal family.
test test_prefer_implicit_message_keeps_nominal_families { |ctx|
  let root = test.temp_dir(ctx, name: "implicit-message-fail")?
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(r"""error LoadError = Unreadable(message: Str)

error ParseError = Failed(message: Str)

proc load(name: Str) -> Result[Str] {
  if name == "" {
    return Err(LoadError.Unreadable(message: "empty name"))
  }
  name
}

proc parse(text: Str) -> Result[Int, ParseError] {
  if text == "" {
    return Err(ParseError.Failed(message: "empty text"))
  }
  text.byte_len()
}

match load("") {
  Err(problem) => print $problem.message
  Ok(name) => print $name
}
match parse("") {
  Err(ParseError.Failed {message}) => print f"parse: {message}"
  Ok(size) => print $size
}
""")
  let before = test.expect(ctx, candidate.read_text()?, status: 0, args: [])?
  assert before.stdout == "empty name\nparse: empty text\n", before.stdout

  let both = run.capture --text "xsht" lint --only lint.prefer-fail,lint.prefer-implicit-message $candidate
  assert both.status.exited_with(1), both.stderr
  assert "`LoadError.Unreadable` only carries a message; report it with `fail`" in both.stderr, both.stderr
  assert "`Failed` takes its message positionally" in both.stderr, both.stderr
  assert count_of(both.stderr, "warn[lint.prefer-implicit-message]") == 4, both.stderr
  assert count_of(both.stderr, "note[lint.prefer-fail]") == 1, both.stderr
  assert "warn[lint.prefer-fail]" not in both.stderr, both.stderr

  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-implicit-message $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = candidate.read_text()?
  assert "error LoadError = Unreadable\n" in fixed, fixed
  assert "LoadError.Unreadable(\"empty name\")" in fixed, fixed
  assert "error ParseError = Failed\n" in fixed, fixed
  assert "ParseError.Failed(\"empty text\")" in fixed, fixed

  let after = test.expect(ctx, fixed, status: 0, args: [])?
  assert after.stdout == before.stdout, after.stdout
}

test test_date_parse_keeps_its_nominal_invalid_error { |ctx|
  let source = p"core/lib/date_parse.xsh".read_text()?
  assert "error DateError = Invalid" in source, source
  assert "DateError.Invalid(" in source, source

  let candidate = test.temp_file(ctx, name: "date-parse.xsh", contents: bytes.from_text(source))?
  let linted = run.capture --text "xsht" lint --only lint.prefer-fail $candidate
  assert linted.status.exited_with(0), linted.stderr
  assert "note[lint.prefer-fail]" in linted.stderr, linted.stderr
  assert "DateError.Invalid" in linted.stderr, linted.stderr
  assert "warn[lint.prefer-fail]" not in linted.stderr, linted.stderr

  let fixed = run.capture --text "xsht" lint --fix --only lint.prefer-fail $candidate
  assert fixed.status.exited_with(0), fixed.stderr
  assert candidate.read_text()? == source
}

test test_device_error_source_keeps_its_nominal_kind_and_message { |ctx|
  let source = p"core/diff.xsh".read_text()?
  assert "error DeviceError = TooLarge\n" in source, source
  assert "TooLarge(message: Str)" not in source, source
  assert "DeviceError.TooLarge(\"input is unbounded or too large to compare\")" in source, source
  let candidate = test.temp_file(ctx, name: "diff.xsh", contents: bytes.from_text(source))?

  let both = run.capture --text "xsht" lint --only lint.prefer-fail,lint.prefer-implicit-message $candidate
  assert both.status.exited_with(0), both.stderr
  assert "note[lint.prefer-fail]" in both.stderr, both.stderr
  assert "warn[lint.prefer-implicit-message]" not in both.stderr, both.stderr

  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-fail,lint.prefer-implicit-message $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  assert candidate.read_text()? == source
}

test test_positional_error_arguments_fix_names_the_fields_they_fill { |ctx|
  let root = test.temp_dir(ctx, name: "positional-error-arguments")?
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(
    r"""error ScriptError = Failed(kind: Str, message: Str) | Triple(zulu: Int, mike: Str, alpha: Int)

proc check(kind: Str) -> Result[Unit, ScriptError] {
  let message = f"bad {kind}"
  return Err(ScriptError.Failed(kind, message)) when kind == "a"
  return Err(.Failed("usage", f"{kind} again")) when kind == "b"
  return Err(ScriptError.Triple(alpha: 2, 1, "m")) when kind == "c"
  return Err(ScriptError.Triple(3, "distinct", alpha: 4)) when kind == "d"
}

for kind in ["a", "b", "c", "d", "e"] {
  match check(kind) {
    Err(ScriptError.Failed {kind: label, message}) => print f"{label}: {message}"
    Err(ScriptError.Triple {zulu, mike, alpha}) => print f"{zulu} {mike} {alpha}"
    Err(error) => print $error.message
    Ok(_) => print "ok"
  }
}
""",
  )
  let first = run.capture --text "xsht" lint --only lint.positional-error-arguments $candidate
  assert ! first.status.exited_with(0), first.stderr
  assert "fields `kind` and `message` can hold the same value" in first.stderr, first.stderr
  assert "positional error constructor arguments must come before named ones" in first.stderr, first.stderr
  let fixing = run.capture --text "xsht" lint --fix --only lint.positional-error-arguments $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = candidate.read_text()?
  assert "ScriptError.Failed(kind:, message:)" in fixed, fixed
  assert ".Failed(kind: \"usage\", message: f\"{kind} again\")" in fixed, fixed
  assert "ScriptError.Triple(alpha: 2, zulu: 1, mike: \"m\")" in fixed, fixed
  assert "ScriptError.Triple(3, \"distinct\", alpha: 4)" in fixed, fixed
  let after = test.expect(ctx, fixed, status: 0)?
  assert after.stdout == """a: bad a
usage: b again
1 m 2
3 distinct 4
ok
"""
  let second = run.capture --text "xsht" lint --only lint.positional-error-arguments $candidate
  assert second.status.exited_with(0), second.stderr
}

# The call sits in a module that the linted root imports. The module is longer
# than the root, so an edit built from the root's text at the module's offsets
# would be cut from the wrong file.
test test_positional_error_arguments_fix_reaches_an_imported_module { |ctx|
  let root = test.temp_dir(ctx, name: "positional-error-arguments-module")?
  let module_file = fp"{root}/proof.xsh"
  module_file.write_atomic(r"""##! Proof helpers shared by several entry scripts.

## Why a proof failed.
export error ProofError = Failed(kind: Str, message: Str)

## A result every proof returns.
export type Outcome = {name: Str, detail: Result[Int]}

## Fails with a kind and a message.
export proc refuse(kind: Str, package: Str) -> Result[Unit, ProofError] {
  let message = f"{package} has no proof"
  return Err(ProofError.Failed(kind, message)) when package == "a"
  return Err(.Failed("missing", f"{package} is not installed")) when package == "b"
}

## Loads a proof.
export proc load(file: Path) [fs, error] -> Result[Str] {
  file.read_text()
}
""")
  let main = fp"{root}/main.xsh"
  main.write_atomic(r"""use proof
for package in ["a", "b", "c"] {
  match proof.refuse("kind", package) {
    Err(proof.ProofError.Failed {kind, message}) => print f"{kind}: {message}"
    Err(error) => print $error.message
    Ok(_) => print "ok"
  }
}
""")
  let module_env = {XSH_MODULE_PATH: root.display()}
  let fixing = run.capture --text "xsht" lint --fix --only lint.positional-error-arguments $main
  assert ! fixing.status.exited_with(2), fixing.stderr
  let fixed = module_file.read_text()?
  assert "Err(ProofError.Failed(kind:, message:))" in fixed, fixed
  assert "Err(.Failed(kind: \"missing\", message: f\"{package} is not installed\"))" in fixed, fixed
  let results = run.capture --text "xsht" lint --fix --only lint.public-result-error $main
  assert ! results.status.exited_with(2), results.stderr
  let spelled = module_file.read_text()?
  assert "detail: Result[Int, Error]}" in spelled, spelled
  assert "export proc load(file: Path) [fs, error] -> Result[Str, Error] {" in spelled, spelled

  let after = test.expect(ctx, main.read_text()?, status: 0, args: [], env: module_env)?
  assert after.stdout == """kind: a has no proof
missing: b is not installed
ok
"""
  let remaining = run.capture --text "xsht" check $main
  assert "check.positional-error-arguments" not in remaining.stderr, remaining.stderr
  assert "check.public-result-error" not in remaining.stderr, remaining.stderr
}

test test_error_constructors_follow_the_record_constructor_rules { |ctx|
  for call in [
    """E.Pair("s", "f")""",
    """E.Located(p"conf", "bad")""",
    """E.Maybe(1, null)""",
    """E.Triple(alpha: true, 1, "m")""",
  ] {
    let rejected = test.run_script(
      ctx,
      f"""error E = Pair(second: Str, first: Str) | Located(file: Path, message: Str) | Maybe(code: Int, other: Int?) | Triple(zulu: Int, mike: Str, alpha: Bool)
let built = {call}
""",
    )?
    assert ! rejected.success, call
    assert "check.positional-error-arguments" in rejected.stderr, rejected.stderr
  }

  test.expect(
    ctx,
    """error E = Pair(second: Str, first: Str) | Triple(zulu: Int, mike: Str, alpha: Bool)
let pair = E.Pair("s", first: "f")
let triple = E.Triple(1, "m", alpha: true)
print "ok"
""",
    status: 0,
  )?
}

# The match reads a missing path's result, so only the checker runs.
test test_error_family_construction_matching_and_facets_check { |ctx|
  let file = test.temp_file(
    ctx,
    name: "families.xsh",
    contents: bytes.from_text(r"""
error FsError = NotFound(file: Path) : NotFound | PermissionDenied(file: Path, op: Str) : PermissionDenied

pure missing(file: Path) -> Result[Str, FsError] {
  return Err(FsError.NotFound(file: file))
}

let result = missing(Path("missing"))
match result {
  Ok(text) => { print ${text} }
  Err(FsError.NotFound { file }) => { print ${file.display()} }
  Err(is PermissionDenied) => { print "permission denied" }
  Err(error) => { print ${error.message} }
}
"""),
  )?
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), checked.stderr
}

test test_error_family_reports_removed_error_record_and_payload_errors { |ctx|
  test.expect(
    ctx,
    r"""
error FsError = NotFound(file: Path) : NotFound
let old = Error(kind: "parse", message: "bad")
let bad = FsError.NotFound()
let result: Result[Str, FsError] = Err(FsError.NotFound(file: Path("missing")))
match result {
  Err({kind: "not-found"}) => { print "old" }
  Err(error) => { print ${error.kind} }
}
""",
    status: 2,
    stderr: ["[check.error-removed]", "[check.error-constructor]"],
  )?
}

pure mode_of(record: Str) -> Result[Str, OptionalError] {
  let mode = record[..3].split(" ")[0]
  Ok(mode)
}

test test_an_indexed_method_call_on_a_slice_keeps_a_declared_error_family {
  assert mode_of("a b c") == Ok("a")
}
