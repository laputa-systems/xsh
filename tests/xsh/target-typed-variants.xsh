test test_target_typed_variants_follow_expected_types { |ctx|
  let executed = test.expect(
    ctx,
    r"""enum Kind { File, Binary, Symlink, Tree(Int) }
error ProofError = Missing(file: Path) | Failed(kind: Str, message: Str)
type Entry = {path: Path, kind: Kind}

pure label(kind: Kind) -> Str {
  match kind {
    File => "file"
    Binary => "binary"
    Symlink => "symlink"
    Tree(depth) => f"tree {depth}"
  }
}

pure classify(executable: Bool) -> Kind {
  if executable { .Binary } else { .File }
}

pure deepest() -> Kind {
  return .Tree(2)
}

pure require_binary(entry: Entry) -> Result[Entry, ProofError] {
  if entry.kind != .Binary {
    return Err(.Failed(kind: "proof-kind", message: f"{entry.path} is {label(entry.kind)}"))
  }
  entry
}

pure find(entries: List[Entry], file: Path) -> Result[Entry, ProofError] {
  for entry in entries {
    if entry.path == file {
      return Ok(entry)
    }
  }
  Err(.Missing(file:))
}

const entries: List[Entry] = [{path: p"usr/bin/xsh", kind: .Binary}, {path: p"usr/share", kind: .Tree(3)}]
let annotated: Kind = .Symlink
let optional: Kind? = .File
let kinds: List[Kind] = [.File, .Tree(1)]
let by_name: Map[Kind] = {sh: .Symlink}
let entry = Entry(path: p"usr/bin/sh", kind: .Symlink)
let picked: Kind = match entry.kind {
  Symlink => .File
  else => .Binary
}

print label(annotated)
print label(.Tree(4))
print label(optional ?? .Binary)
print ([label(kind) for kind in kinds].join(","))
print label(by_name["sh"])
print label(entry.kind)
print label(picked)
print label(classify(true))
print label(deepest())
print label(entries[1].kind)
print (entry.kind == .Symlink)
print (.File == entry.kind)
print (entries[0].kind != .Binary)
print require_binary(entries[0])?.path
match require_binary(entry) {
  Ok(_) => print "unexpected"
  Err(ProofError.Failed {kind, message}) => print f"{kind}: {message}"
  Err(_) => print "other"
}
match find(entries, p"etc/missing") {
  Ok(_) => print "unexpected"
  Err(ProofError.Missing {file}) => print f"missing {file}"
  Err(_) => print "other"
}
""",
    status: 0,
  )?
  assert executed.stdout == """symlink
tree 4
file
file,tree 1
symlink
symlink
file
binary
tree 2
tree 3
true
false
false
usr/bin/xsh
proof-kind: usr/bin/sh is symlink
missing etc/missing
"""
}

test test_target_typed_variants_match_their_qualified_spellings { |ctx|
  let root = test.temp_dir(ctx, name: "target-typed-module")?
  fp"{root}/kinds.xsh".write_atomic("""##! File kinds.
## A packaged file's kind.
export enum Kind { File, Binary, Symlink }
## A packaged file's ownership failure.
export error OwnerError = Unowned(file: Path) | Conflict(file: Path, owner: Str)
## A packaged file.
export type Entry = {path: Path, kind: Kind}
""")
  let executed = test.expect(
    ctx,
    r"""use kinds as k
enum State: Str { Ready = "ready", Missing = "missing" }

pure owner(file: Path) -> Result[Str, k.OwnerError] {
  if file == p"etc/shadow" {
    return Err(.Unowned(file:))
  }
  Err(.Conflict(file:, owner: "base"))
}

pure describe(result: Result[Str, k.OwnerError]) -> Str {
  match result {
    Ok(name) => name
    Err(k.OwnerError.Unowned {file}) => f"unowned {file}"
    Err(k.OwnerError.Conflict {file, owner}) => f"{file} owned by {owner}"
    Err(_) => "other"
  }
}

let short: k.Kind = .Binary
let long: k.Kind = k.Binary
print (short == long)
let entry = k.Entry(path: p"bin/sh", kind: .Symlink)
print (entry.kind == k.Symlink)
print describe(owner(p"etc/shadow"))
print describe(owner(p"etc/hosts"))
let ready: State = .Ready
let pending: State = .Missing
print (json.encode({ready, pending})?)
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert executed.stdout == """true
true
unowned etc/shadow
etc/hosts owned by base
{"pending":"missing","ready":"ready"}
"""
}

test test_target_typed_variants_reject_missing_or_ambiguous_types { |ctx|
  for case in [
    {
      source: """enum Kind { File, Binary }
let kind = .Binary
""",
      message: "has no expected enum or error family type",
    },
    {
      source: """error ProofError = Failed(message: Str)
proc check() -> Result[Unit] {
  return Err(.Failed("missing"))
}
""",
      message: "names no single error family",
    },
    {
      source: """enum Kind { File, Binary }
let kind: Kind = .Binry
""",
      message: "did you mean `.Binary`?",
    },
    {
      source: """enum Kind { File, Binary }
let name: Str = .File
""",
      message: "is not an enum or error family",
    },
    {
      source: """enum Kind { File, Tree(Int) }
let kind: Kind = .Tree
""",
      message: "expects 1 argument(s)",
    },
    {
      source: """enum Kind { File, Tree(Int) }
let kind: Kind = .Tree("deep")
""",
      message: "expected Int",
    },
    {
      source: """enum Kind { File, Binary }
pure pick() {
  .File
}
""",
      message: "has no expected enum or error family type",
    },
  ] {
    let rejected = test.run_script(ctx, case.source)?
    assert ! rejected.success, case.source
    assert case.message in rejected.stderr, rejected.stderr
    assert "check.stream-item" not in rejected.stderr, rejected.stderr
  }
}

test test_dot_names_inside_stream_stages_read_the_item { |ctx|
  let executed = test.expect(
    ctx,
    r"""enum Kind { File, Binary }
type Entry = {name: Str, kind: Kind}
let entries: List[Entry] = [Entry(name: "xsh", kind: .Binary), Entry(name: "conf", kind: .File)]
let names = entries |> where { |entry| entry.kind == Binary } |> map .name
print names.join(",")
""",
    status: 0,
  )?
  assert executed.stdout == "xsh\n"

  let rejected = test.run_script(
    ctx,
    r"""enum Kind { File, Binary }
type Entry = {name: Str, kind: Kind}
let entries: List[Entry] = [Entry(name: "xsh", kind: .Binary)]
let names = entries |> where .kind == .Binary |> map .name
""",
  )?
  assert ! rejected.success
  assert "check.unknown-field" in rejected.stderr, rejected.stderr
}

test test_prefer_inferred_variant_fix_preserves_behavior_and_converges { |ctx|
  let root = test.temp_dir(ctx, name: "inferred-variant-lint")?
  fp"{root}/kinds.xsh".write_atomic("""##! Kinds.
## A file kind.
export enum Kind { File, Binary }
""")
  let source = r"""use kinds
error ProofError = Failed(kind: Str, message: Str)
type Entry = {path: Path, kind: kinds.Kind}

proc check(entry: Entry) -> Result[Unit, ProofError] {
  if entry.kind == kinds.Binary {
    return Err(ProofError.Failed(kind: "proof", message: f"{entry.path} is a binary"))
  }
}

let entries: List[Entry] = [{path: p"bin/xsh", kind: kinds.Binary}, {path: p"etc/conf", kind: kinds.File}]
for entry in entries {
  match check(entry) {
    Ok(_) => print f"{entry.path} ok"
    Err(error) => print $error.message
  }
}
"""
  let module_env = {XSH_MODULE_PATH: root.display()}
  let before = test.expect(ctx, source, status: 0, args: [], env: module_env)?
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(source)
  let first = run.capture --text "xsht" lint --only lint.prefer-inferred-variant $candidate
  assert first.status.exited_with(1), first.stderr
  assert "lint.prefer-inferred-variant" in first.stderr
  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-inferred-variant $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = candidate.read_text()?
  assert "Err(.Failed(kind: \"proof\"" in fixed, fixed
  assert "kind: .Binary}" in fixed, fixed
  assert "kind: .File}" in fixed, fixed
  assert "entry.kind == .Binary" in fixed, fixed
  assert "kind: kinds.Kind}" in fixed, fixed
  let after = test.expect(ctx, fixed, status: 0, args: [], env: module_env)?
  assert after.stdout == before.stdout
  let second = run.capture --text "xsht" lint --only lint.prefer-inferred-variant $candidate
  assert second.status.exited_with(0), second.stderr
}

test test_prefer_inferred_variant_fix_keeps_the_dot_in_imported_calls { |ctx|
  let root = test.temp_dir(ctx, name: "inferred-imported-variant-lint")?
  fp"{root}/boot.xsh".write_atomic("""##! Boot choices.

## Firmware paths.
export type FirmwareFiles = {kernel: Path}

## Boot source.
export enum Boot { Direct, Firmware(FirmwareFiles) }

## Echo the selection.
export pure pick(boot: Boot) -> Boot { boot }
""")
  let candidate = fp"{root}/main.xsh"
  let source = r"""use boot
let firmware = boot.FirmwareFiles(kernel: p"vmlinuz")
let unconstrained = boot.Firmware(firmware)
let chosen = boot.pick(boot.Firmware(firmware))
let named = boot.pick(boot: boot.Firmware(firmware))
assert chosen == named
assert chosen == unconstrained
"""
  candidate.write_atomic(source)
  let before = run.capture --text "xsht" check $candidate
  assert before.status.exited_with(0), before.stderr
  let linted = run.capture --text "xsht" lint --only lint.prefer-inferred-variant $candidate
  assert linted.status.exited_with(1), linted.stderr
  assert linted.stderr.split("help: select `.Firmware` from the expected type\n").len() == 3, linted.stderr

  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-inferred-variant $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = candidate.read_text()?
  assert fixed == source.replace(
    "boot.pick(boot.Firmware(firmware))", with: "boot.pick(.Firmware(firmware))",
  ).replace("boot: boot.Firmware(firmware)", with: "boot: .Firmware(firmware)"), fixed
  let checked = run.capture --text "xsht" check $candidate
  assert checked.status.exited_with(0), checked.stderr
  let ran = run.capture --text "xsh" $candidate
  assert ran.status.exited_with(0), ran.stderr
  let again = run.capture --text "xsht" lint --only lint.prefer-inferred-variant $candidate
  assert again.status.exited_with(0), again.stderr

  let invalid = fp"{root}/no-dot.xsh"
  invalid.write_atomic(fixed.replace("pick(.Firmware(firmware))", with: "pick(Firmware(firmware))").replace(
    "boot: .Firmware(firmware)", with: "boot: Firmware(firmware)",
  ))
  let rejected = run.capture --text "xsht" check $invalid
  assert rejected.status.exited_with(2), rejected.stderr
  assert "err[check.unresolved-call]: unresolved pure function call `Firmware`" in rejected.stderr, rejected.stderr
}

test test_prefer_inferred_variant_fix_rechecks_equality_after_propagation { |ctx|
  let root = test.temp_dir(ctx, name: "inferred-variant-after-propagation")?
  fp"{root}/kinds.xsh".write_atomic("""##! Kinds.
## A file kind.
export enum Kind { File, Binary }
## Select a kind.
export pure pick() -> Result[Kind, Error] { Ok(.Binary) }
""")
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(r"""use kinds
assert kinds.pick()? == kinds.Binary
assert kinds.File != kinds.pick()?
""")
  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-inferred-variant $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = candidate.read_text()?
  assert "kinds.pick()? == .Binary" in fixed, fixed
  assert ".File != kinds.pick()?" in fixed, fixed
  let checked = run.capture --text "xsht" check $candidate
  assert checked.status.exited_with(0), checked.stderr
}

test test_prefer_inferred_variant_skips_stage_items_and_unknown_targets { |ctx|
  let root = test.temp_dir(ctx, name: "inferred-variant-skip")?
  fp"{root}/kinds.xsh".write_atomic("""##! Kinds.
## A file kind.
export enum Kind { File, Binary }
## A kind failure.
export error KindError = Unexpected(message: Str)
""")
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(r"""use kinds
type Entry = {kind: kinds.Kind}

proc fail() -> Result[Unit] {
  return Err(kinds.KindError.Unexpected("generic"))
}

let inferred = kinds.Binary
let entries: List[Entry] = [Entry(kind: .Binary)]
let rebuilt = entries |> map { |entry| Entry(kind: kinds.File) }
print ${rebuilt.len()}
print ${[inferred].len()}
""")
  let linted = run.capture --text "xsht" lint --only lint.prefer-inferred-variant $candidate
  assert linted.status.exited_with(0), linted.stderr
}

const variant_pattern_kinds = """##! Kinds.

## A file kind.
export enum Kind { File, Binary, Tree(Int) }

## Why ownership is unknown.
export error OwnerError = Unowned | Conflict(file: Path, owner: Str)
"""

test test_target_typed_variant_patterns_match_like_their_qualified_spellings { |ctx|
  let root = test.temp_dir(ctx, name: "inferred-variant-patterns")?
  fp"{root}/kinds.xsh".write_atomic(variant_pattern_kinds)
  let executed = test.expect(
    ctx,
    r"""use kinds as k

enum Level { Info, Warn, Fault(Str) }

error FetchError =
  Usage |
  Offline : Timeout |
  Rejected(url: Str, status: Int)

pure fetch(step: Int) -> Result[Level, FetchError] {
  return Err(.Usage("bad flag")) when step == 0
  return Err(.Offline()) when step == 1
  return Err(.Rejected(url: "u", status: 503)) when step == 2
  return Ok(.Fault("disk")) when step == 3
  return Ok(.Warn) when step == 4
  Ok(.Info)
}

pure describe(step: Int) -> Str {
  match fetch(step) {
    Err(.Usage {message}) => f"usage: {message}"
    Err(.Offline) => "offline"
    Err(.Rejected {url, status}) => f"{url} {status}"
    Ok(.Fault(reason)) => f"fault {reason}"
    Ok(.Warn | .Info) => "calm"
    else => "other"
  }
}

pure owner(kind: k.Kind) -> Result[k.Kind, k.OwnerError] {
  return Err(.Unowned("nobody")) when kind == k.File
  return Err(.Conflict(file: p"bin", owner: "base")) when kind == k.Binary
  Ok(kind)
}

pure owned(kind: k.Kind) -> Str {
  match owner(kind) {
    Ok(.Tree(depth)) => f"tree {depth}"
    Ok(k.Binary | .File) => "plain"
    Err(.Unowned {message}) => f"unowned: {message}"
    Err(.Conflict {owner, ..}) => f"conflict with {owner}"
    else => "other"
  }
}

for step in range(6) {
  print describe(step)
}
print owned(k.File)
print owned(k.Binary)
print owned(k.Tree(3))

let level: Level = .Warn
let kind: k.Kind = .Binary
print (level is .Warn) (level is .Info) (kind is .Binary) (kind is .Tree(_))
if level is .Warn {
  print "warn body"
}
let failure: FetchError = .Rejected(url: "x", status: 1)
if failure is .Rejected {status: 1, ..} {
  print "rejected 1"
}
if let .Rejected {status, ..} = failure {
  print f"if-let rejected {status}"
}
if let Err(.Usage {message}) = fetch(0) {
  print f"if-let {message}"
}
let guarded = match level {
  Warn if failure
    .message != "" => "a guard still continues onto a .name line"
  else => "other"
}
print $guarded
""",
    status: 0,
    args: [],
    env: {XSH_MODULE_PATH: root},
  )?
  assert executed.stdout == """usage: bad flag
offline
u 503
fault disk
calm
calm
unowned: nobody
conflict with base
tree 3
true false true false
warn body
rejected 1
if-let rejected 1
if-let bad flag
a guard still continues onto a .name line
"""
}

test test_target_typed_variant_patterns_cannot_head_a_match_arm { |ctx|
  for source in [
    """enum Level { Info, Warn }
let level: Level = Warn
match level {
  .Info => print "info"
  else => print "other"
}
""",
    """enum Level { Info, Warn, Fault(Str) }
let level: Level = Warn
let label = match level {
  Info => "info"
  .Fault(reason) => reason
  else => "other"
}
""",
    """error E = Usage | Other(code: Int)
let failure: E = .Usage("x")
match failure {
  E.Usage => print "usage"
  .Other {code} => print "other"
}
""",
    """enum Level { Info, Warn }
let level: Level = Warn
let label = match level { .Info => "info", else => "other" }
""",
  ] {
    let rejected = test.run_script(ctx, source)?
    assert ! rejected.success, source
    assert "parse.inferred-variant-arm" in rejected.stderr, rejected.stderr
    assert "continues the line before it" in rejected.stderr, rejected.stderr
  }
}

test test_target_typed_variant_patterns_need_a_matched_type_that_names_them { |ctx|
  let prelude = """enum Level { Info, Warn, Fault(Str) }
error E = Usage | Other(code: Int)
proc broad() -> Result[Level] { Ok(Info) }
pure narrow() -> Result[Level, E] { Ok(Info) }
let text = "x"
"""
  for {tested, code, reason} in [
    {
      tested: "broad() is Err(.Usage)",
      code: "check.inferred-variant",
      reason: "names no single error family",
    },
    {
      tested: "narrow() is Ok(.Missing)",
      code: "check.inferred-variant",
      reason: "has no variant `Missing`",
    },
    {
      tested: "text is .Info",
      code: "check.inferred-variant",
      reason: "is not an enum or error family",
    },
    {
      tested: "narrow() is Ok(.Fault)",
      code: "check.pattern-arity",
      reason: "match them as `.Fault(...)`",
    },
    {
      tested: "narrow() is Ok(.Info {message: _})",
      code: "check.pattern-constructor",
      reason: "is an enum variant",
    },
    {
      tested: "narrow() is Err(.Other(_))",
      code: "check.pattern-constructor",
      reason: "is an error variant",
    },
    {
      tested: "narrow() is Err(.Other {missing: _})",
      code: "check.pattern-field",
      reason: "unknown error payload field",
    },
  ] {
    let rejected = test.run_script(ctx, f"{prelude}let found = {tested}\n")?
    assert ! rejected.success, tested
    assert code in rejected.stderr, rejected.stderr
    assert reason in rejected.stderr, rejected.stderr
  }
}

test test_prefer_inferred_variant_fix_reaches_patterns_but_not_arm_heads { |ctx|
  let root = test.temp_dir(ctx, name: "inferred-variant-pattern-lint")?
  fp"{root}/kinds.xsh".write_atomic(variant_pattern_kinds)
  let source = r"""use kinds as k

error FetchError = Usage | Rejected(url: Str, status: Int)

pure fetch(step: Int) -> Result[k.Kind, FetchError] {
  return Err(.Usage("bad flag")) when step == 0
  return Err(.Rejected(url: "u", status: 503)) when step == 1
  return Ok(.Tree(2)) when step == 2
  Ok(.Binary)
}

proc broad(step: Int) -> Result[k.Kind] {
  fetch(step)
}

pure describe(step: Int) -> Str {
  match fetch(step) {
    Err(FetchError.Usage {message}) => f"usage: {message}"
    Err(FetchError.Rejected {url, status}) => f"{url} {status}"
    Ok(k.Tree(depth)) => f"tree {depth}"
    Ok(k.Binary | k.File) => "plain"
    else => "other"
  }
}

for step in range(4) {
  print describe(step)
  let kind = fetch(step) ?? .File
  let label = match kind {
    k.File | k.Binary => "leaf"
    k.Tree(_) => "tree"
  }
  print $label (kind is k.Binary) (fetch(step) is Err(FetchError.Usage))
  match broad(step) {
    Err(FetchError.Usage {message}) => print f"broad usage {message}"
    else => print "broad other"
  }
}
"""
  let module_env = {XSH_MODULE_PATH: root.display()}
  let before = test.expect(ctx, source, status: 0, args: [], env: module_env)?
  let candidate = fp"{root}/main.xsh"
  candidate.write_atomic(source)
  let first = run.capture --text "xsht" lint --only lint.prefer-inferred-variant $candidate
  assert first.status.exited_with(1), first.stderr
  assert "the matched value's type already selects this variant" in first.stderr, first.stderr
  let fixing = run.capture --text "xsht" lint --fix --only lint.prefer-inferred-variant $candidate
  assert fixing.status.exited_with(0), fixing.stderr
  let fixed = candidate.read_text()?
  # An arm head keeps its qualifier, while a later alternative needs none.
  # `Result[k.Kind]` carries the broad `Error`, which names no family.
  for kept in [
    "    Err(.Usage {message}) => f\"usage: {message}\"",
    "    Err(.Rejected {url, status}) => f\"{url} {status}\"",
    "    Ok(.Tree(depth)) => f\"tree {depth}\"",
    "    Ok(.Binary | .File) => \"plain\"",
    "    k.File | .Binary => \"leaf\"",
    "    k.Tree(_) => \"tree\"",
    "(kind is .Binary) (fetch(step) is Err(.Usage))",
    "    Err(FetchError.Usage {message}) => print f\"broad usage {message}\"",
  ] {
    assert kept in fixed, fixed
  }

  let after = test.expect(ctx, fixed, status: 0, args: [], env: module_env)?
  assert after.stdout == before.stdout
  let second = run.capture --text "xsht" lint --only lint.prefer-inferred-variant $candidate
  assert second.status.exited_with(0), second.stderr
}

test test_target_typed_variant_patterns_with_unions_and_else_arms { |ctx|
  let prelude = """enum Level { Info, Warn }
error FetchError = Usage | Rejected(url: Str, status: Int)
pure pick(step: Int) -> Union[Str, FetchError] {
  return FetchError.Usage("bad") when step == 0
  "text"
}
"""
  # A union names no single family; its narrowed member does.
  let narrowed = test.expect(
    ctx,
    prelude + """let value = pick(0)
if value is FetchError {
  print (value is .Usage) (value is .Rejected {status: 1, ..})
}
""",
    status: 0,
  )?
  assert narrowed.stdout == "true false\n"

  let union = test.run_script(ctx, prelude + "let found = pick(0) is .Usage\n")?
  assert ! union.success, union.stdout
  assert "check.inferred-variant" in union.stderr, union.stderr
  assert "test the member first" in union.stderr, union.stderr

  # After an `else` arm's body too, a `.Name` line is read as an arm head.
  let after_else = test.run_script(
    ctx,
    prelude + """let level: Level = Warn
let label = match level {
  Info => "info"
  else => "other"
  .Warn => "warn"
}
""",
  )?
  assert ! after_else.success, after_else.stdout
  assert "parse.inferred-variant-arm" in after_else.stderr, after_else.stderr
  assert "parse.match-else-arm" in after_else.stderr, after_else.stderr
}

# `Ok(...)` and `Err(...)` are never `null`, so under an optional `Result`
# they take the payload and error types of the `Result` inside it, in a
# return, a tail, a binding, and an argument.
test test_result_constructors_follow_an_optional_result_type { |ctx|
  let executed = test.expect(
    ctx,
    r"""error FetchError = Gone(message: Str) | Usage(code: Int)

pure pending(step: Int) -> Result[Int, FetchError]? {
  return null when step == 0
  return Ok(7) when step == 1
  return Err(.Usage(2)) when step == 2
  Err(.Gone("gone"))
}

pure describe(outcome: Result[Int, FetchError]?) -> Str {
  guard let settled = outcome else {
    return "pending"
  }
  match settled {
    Ok(value) => f"ok {value}"
    Err(FetchError.Usage {code}) => f"usage {code}"
    Err(_) => "gone"
  }
}

let bound: Result[Int, FetchError]? = Err(.Usage(4))
let kept: Result[Int, FetchError]? = Ok(5)
print ${describe(pending(0))} ${describe(pending(1))} ${describe(pending(2))} ${describe(pending(3))}
print ${describe(bound)} ${describe(kept)} ${describe(Err(.Gone("argument")))} ${describe(Ok(6))}
""",
    status: 0,
  )?
  assert executed.stdout == "pending ok 7 usage 2 gone\nusage 4 ok 5 gone ok 6\n", executed.stdout

  # The payload is still checked against the type under the `?`.
  let mismatched = test.run_script(
    ctx,
    r"""error FetchError = Gone(message: Str)

let wrong: Result[Int, FetchError]? = Ok("seven")
""",
  )?
  assert ! mismatched.success, mismatched.stdout
  assert "check.type-mismatch" in mismatched.stderr, mismatched.stderr
}

test test_later_body_context_closes_a_target_variant_family { |ctx|
  let good = test.expect(ctx, r"""enum Action { Add, Remove }
type Event = {action: Action}
pure consume(event: Event) -> Unit {}
pure selected(event) -> Bool {
  let selected = event.action == .Add
  consume(event)
  selected
}
assert selected({action: Add})
assert !selected({action: Remove})
""", status: 0)?
  assert good.stderr == "", good.stderr
}

test test_generic_target_variants_use_each_callers_nominal_family { |ctx|
  let root = test.temp_dir(ctx, name: "generic-target-variants")?
  fp"{root}/first.xsh".write_atomic("##! First choices.\n## First choice.\nexport enum Choice { Same, FirstOther }\n")
  fp"{root}/second.xsh".write_atomic("##! Second choices.\n## Second choice.\nexport enum Choice { Same, SecondOther }\n")
  fp"{root}/provider.xsh".write_atomic("##! Generic choice selection.\nuse first\nuse second\n## Select matching choices.\nexport pure selected(event) -> Bool { event.action == .Same }\n")
  let executed = test.expect(
    ctx,
    r"""use first
use second
use provider
enum State: Str { Same = "same", Different = "different" }
pure selected(event) -> Bool { event.action == .Same }
pure unused(event) -> Bool { event.action == .Same }
pure forwarded(event) -> Bool { selected(event) }
pure guarded(event) -> Bool { if event != null { event.action == .Same } else { false } }
pure optional(flag: Bool) -> first.Choice? { if flag { first.Same } else { null } }
print (selected({action: optional(true)}))
print (selected({action: optional(false)}))
print (selected({action: first.Same}))
print (selected({action: first.FirstOther}))
print (forwarded({action: second.Same}))
print (forwarded({action: second.SecondOther}))
print (guarded({action: first.Same}))
print (provider.selected({action: first.Same}))
print (provider.selected({action: second.SecondOther}))
print (selected({action: Same}))
print (selected({action: Different}))
""",
    status: 0,
    env: {XSH_MODULE_PATH: root},
  )?
  assert executed.stdout == "true\nfalse\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\nfalse\ntrue\nfalse\n"
  let rejected = test.run_script(ctx, "enum A { Same, Other }\nenum B { Missing }\npure selected(event) -> Bool { event.action == .Same }\nassert selected({action: Missing})\n")?
  assert ! rejected.success, rejected.stderr
  assert "check.inferred-variant" in rejected.stderr, rejected.stderr
}

test test_builtin_enum_match_patterns { |ctx|
  let executed = test.expect(ctx, """pure describe_compression(c: archive.Compression) -> Str {
  match c {
    archive.Compression.Gzip => "gzip"
    archive.Compression.Xz | .Zstd => "modern"
    else => "other"
  }
}
pure format(f: archive.Format) -> Str {
  match f {
    archive.Format.Tar => "tar"
    archive.Format.Zip | .Cpio => "other"
  }
}
let gzip: archive.Compression = .Gzip
assert gzip is .Gzip
assert describe_compression(gzip) == "gzip"
assert describe_compression(.Xz) == "modern"
assert describe_compression(.Zstd) == "modern"
assert describe_compression(.Plain) == "other"
assert format(.Tar) == "tar"
assert format(.Zip) == "other"
assert format(.Cpio) == "other"
""", status: 0)?
  assert executed.success, executed.stderr
}

test test_builtin_enum_match_diagnostics { |ctx|
  for {source, code} in [
    {source: """let c: archive.Compression = .Gzip
let result = match c { archive.Compression.Gzip => 1 }
""", code: "check.match-value-exhaustive"},
    {source: """let c: archive.Compression = .Gzip
match c { archive.Compression.Nope => print "no", else => print "other" }
""", code: "check.pattern-constructor"},
    {source: """let c: archive.Compression = .Gzip
match c { .Gzip => print "yes", else => print "other" }
""", code: "parse.inferred-variant-arm"},
  ] {
    let rejected = test.run_script(ctx, source)?
    assert ! rejected.success, source
    assert code in rejected.stderr, rejected.stderr
  }
}

test test_imported_enum_payload_patterns_suggest_the_visible_alias { |ctx|
  let root = test.temp_dir(ctx, name: "qualified-enum-pattern-hint")?
  fp"{root}/kinds.xsh".write_atomic(variant_pattern_kinds)
  let matched = test.expect(
    ctx,
    r"""use kinds as k
let value = k.Tree(3)
match value {
  Tree(depth) => print $depth
  else => print "other"
}
""",
    env: {XSH_MODULE_PATH: root},
    status: 2,
    stderr: ["enum constructor pattern `Tree` needs qualification", "use `k.Tree(...)` to match this variant"],
  )?
  assert "constructor patterns require a Result value" not in matched.stderr
  let if_let = test.expect(
    ctx,
    r"""use kinds as k
if let Tree(depth) = k.Tree(3) {
  print $depth
}
""",
    env: {XSH_MODULE_PATH: root},
    status: 2,
    stderr: ["enum constructor pattern `Tree` needs qualification", "use `k.Tree(...)` to match this variant"],
  )?
  assert "constructor patterns require a Result value" not in if_let.stderr
  test.expect(
    ctx,
    r"""use kinds as k
let value = k.Tree(3)
match value {
  k.Tree(depth) => print $depth
  else => print "other"
}
if let k.Tree(depth) = value {
  print $depth
}
let wrapped: Result[Int] = Ok(4)
if let Ok(depth) = wrapped {
  print $depth
}
""",
    env: {XSH_MODULE_PATH: root},
    status: 0,
    stdout: ["3", "3", "4"],
  )?
}
