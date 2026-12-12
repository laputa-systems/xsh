# XSHT Tooling

`xsht` checks, formats, lints, tests, and inspects XSH source. `xsht test` runs
native tests, `xsht trace` runs a traced script, and the private
`xsht runtime-stats` command runs one script with allocation and phase reports.
Use `xsht --help` for the complete command reference and examples, or
`xsht help COMMAND` for one command; the
registry in `crates/xsht/src/commands.rs` owns that interface. The plain `xsh`
runner rejects tracing flags. Script stdout and stderr stay undecorated;
diagnostics go to stderr. Scripts run by `xsht profile`, `xsht trace`, or
`xsht runtime-stats` see their original script operand through
`process.script_path()`, including a relative path or symlink alias.

## Configuration

The nearest `xsht-config.ini` above a file supplies its per-file settings,
regardless of the command's working directory. Lookup uses the file's absolute
lexical path and does not follow symlinks. Without a config, tools use defaults
and the file has no project module roots. Relative paths resolve from the
config directory. Invalid configs fail the command.

Directory discovery applies `exclude` rules from configs between a file and the
walk root; `[format] exclude` adds a rule for `xsht fmt`. An outer config's
exclusion remains in a nested project, but discovery started there does not
apply configs above its root. A path named on the command line bypasses
discovery exclusions. The ignore precedence is `.fdignore`, `.ignore`,
`.gitignore`, shared Git `info/exclude`, then global Git rules. Linked
worktrees use the shared `info/exclude`. Discovery prunes ignored directories,
fails on unexcluded unreadable directories, and does not follow directory
symlinks.

`include`, `test_roots`, and `[coverage] exclude` come from the current
directory's config. `include` adds roots to no-argument discovery; `module_path`
adds module roots after file-relative lookup and `XSH_MODULE_PATH`. `xsht test`
searches `tests/` unless `test_roots` changes that default. The formatter uses
`[format] line-width` (default 120) and `[format] exclude`. Coverage exclusions
remove files from its source denominator. `[check] annotate`, `[lint]`,
`[dead-code]`, and `[coverage]` hold the other per-project policies. The parser
in `crates/xsht/src/cli/files.rs` owns accepted keys and defaults.
The `[lint]` section rejects unknown keys, including retired rule switches.

### External command signatures

`[command-signature.NAME]` opts one statically named external command into
`xsht lint` flag checking; without such a section nothing changes. Keys, all
required except the lists: `reviewed-version` (the tool version whose flags the
signature lists), `pinned-version` (the version the project runs), `complete`
(`true` or `false`), `flags` and `value-flags` (newline-separated spellings such
as `-b` and `--check`; a value flag consumes the next word unless attached with
`=`). Short flags may cluster; checking stops at `--`.

`applet` names an XSH script relative to the configuration directory and takes
the place of `flags` and `value-flags`: its `cli main` entry, checked as
`xsht check` checks it, is the signature. `xsht lint` parses the call's
arguments with that entry's own parser and reports the usage error the applet
would raise, such as an unknown flag, a missing or surplus operand, or a value
of the wrong type; `--help` is valid. A script that does not check, or that has
no single `cli main` entry without a subcommand path, fails the lint run with
the section named.

Only `run NAME ...` with a literal head is checked. A flag list is checked up
to the first argument that is not a literal word; an applet is judged only when
every argument is literal, so computed heads and spliced or interpolated
arguments are never judged. A finding is `lint.command-signature` (an error)
when the signature is complete and the two versions are equal; otherwise it is
`lint.command-signature-advisory` (a warning), so a partial or stale signature
never causes a hard failure. Checking reads only the source and configuration,
plus the applet script and the modules it imports: it does not execute the tool
or the applet, look a tool up, or read the filesystem or network on behalf of
the call. A signature describes flags and argument shapes, not the command's
effects or authority. Flag lists do not model subcommands or flag arguments
beyond `value-flags`.

## API inventory

`xsht api summary --format jsonl` emits one JSON object with `schema_version: 1`.
`method_receiver_count` is the number of method receivers; `method_receivers`
is their inventory array. The summary also includes module, record and language
inventories with their counts. Field names are unique, so strict JSON decoders
can consume the complete response without discarding a count or an inventory.

## Checking and annotation

`xsht check` prepares each script through the same pre-evaluation check path as
execution, including dynamic-boundary checks and lowerability validation; it
does not run the script. There is no permissive mode for dynamic values.
Unlike a signature CLI invocation of `xsh`, `xsht check` lowers and verifies
all functions, including those no selected command would reach.
`--annotate` writes safe inferred annotations in place only after checking and
lowerability produce no diagnostics. Its default classes are defaulted
parameters, inferred returns, and exported bindings; `locals` is opt-in. A
bare `--annotate` uses `[check] annotate` when configured.

`xsht check --compare-with ORIGINAL_ROOT --candidate-root CANDIDATE_ROOT
CANDIDATE_PATH...` qualifies callable interfaces, CLI parsing contracts, exported
type-name availability, and checked body facts
without writing either tree.
Candidate entries must be existing `.xsh` files inside the explicit candidate
root; directories are not entry selectors. Relative paths are relative to the
working directory. Candidate sources map by their relative path to existing
original files. Both complete programs use the original configuration and module
roots, with candidate entry and import bytes loaded at the original canonical
paths. This preserves nominal schema identity across the pair.

Within each selected entry context, qualification requires equal declaration
sets keyed by logical source path and name, preserving export visibility. A
physical declaration can have different nominal schema identities when its file
is checked as an entry and when imported; each context is compared only with its
corresponding entry in the other tree. Candidate imports must resolve to the same
corresponding files, including through symlinks and configured module roots.
Original generic contracts must remain equivalent; original concrete contracts
must be instances of candidate contracts under the checker's canonical
comparison. Missing, extra, mismatched, unresolved, or unsupported contracts
fail with status 2 and a declaration diagnostic. CLI comparison covers
command paths, parameter parser domains, defaults, rest parameters, and declared
effect bounds. Help text and runtime behavior require separate paired tests.
Exported type names must form the same set in each selected entry, keyed by
relative source path and name. This covers aliases, bounded types, record schemas,
module contracts, enums, and error families; missing, renamed, newly private, or
additional public names fail qualification. Private helper names and generic
binder spellings do not enter this availability set. Ordinary structural alias
semantics stay unchanged. This check establishes name availability, not independent
equivalence of every unused type definition. Definitions used in callable, schema,
and checked body contracts retain those existing canonical comparisons.
Internal host declarations
are excluded from both sides. The command checks each program once and prepares
it once without executing initialization. It compares each selected program's
complete checked body owner set, keyed by selected entry, canonical source path,
module-resolution key, and entry or declaration name. Checked operation and stage
selections, effect summaries, and emitted runtime validation boundaries must be
preserved according to the canonical body contract. A body loaded in several
entry contexts is compared separately with its corresponding candidate context.
Within one selected entry, checked bodies with the same key must have mutually
preserved contracts.
Missing facts, unsupported capture, and preparation errors fail qualification.
Each failed declaration, CLI, or checked-body diagnostic ends with a
classification. `[interface-drift]` marks a public signature change, an
unestablished contract comparison, or a checked-body difference that the strict
comparison cannot preserve. `[expected-private-generalization]` marks a private
callable whose candidate scheme is at least as general as the original
annotation: the annotated contract remains an established instance after the
candidate scheme instantiates its parameters and return, and an original
structural schema boundary implied by that contract's own ground type may be
absent from the candidate. Retained and nominal schema boundaries still count as
drift. A checked-body diagnostic carries the expected classification only when
its private declaration satisfies that generalization and the body source is
unchanged, including when the interface comparison accepts the instance;
`[checked-body-drift]` marks every other checked-body difference. Classification
does not change the exit status: any reported mismatch still fails
qualification. These checks do not establish runtime behavior equivalence.

Both roots bound the source view: reachable user imports must stay inside the
original root and have candidate files. Every candidate `.xsh` file must have
an original counterpart; module additions and deletions are unsupported. Source
discovery skips symlinks, `.git`, `.work`, `target`, and `node_modules`.
Reachable module paths must resolve inside their respective roots.
Candidate import validation fails when the current `XSH_MODULE_PATH` resolves
a module outside `CANDIDATE_ROOT`. Embedded standard-library modules load
normally. Successful comparison prints `xsht check interface qualification: N callable, M CLI`,
counting unique physical source-path/name keys on the original side, so
declarations loaded by multiple selected entries count once. At least one count
must be nonzero. Comparison requires explicit entries and cannot combine with
`--annotate` or `--summary`.

The frontend facade exposes `CheckedCallableContract` through
`CheckOutput::callable_declaration_contract(definition)` and
`CheckOutput::callable_contract_at(span)`. These immutable views share the
checker-selected signature, symbols and published callable relationships after
source disposal. `CheckedFunctionDeclaration::callable_contract()` exposes the
declaration alone. Use the `CheckOutput` accessors when a signature contains
nested generic callable relationships.
At an invocation span, `callable_contract_at` returns the callee's declaration
contract. `CheckOutput::callable_value_contract_at(span)` returns a contract
only for a checked function value reference. Annotation consumers use this
query for initializer and argument values.
`is_generic()` and `kind()` describe the checked declaration. `Display` uses
stable bound parameter names and expands each nested callable relationship once.
For example, `callable#0{...}` defines a relationship and a later `callable#0`
refers to it. These local labels are diagnostic output, not annotation syntax.
`equivalent_to` compares structure modulo bound type, row and effect parameter
names, including complete nested callable target families. Missing relationship
context cannot establish equivalence. `generalized_by` tests whether a candidate
contract is at least as general as an annotated contract under the same
established instance, allowing a structural schema boundary implied by the
annotated ground type to be absent. `join_effects` combines finite effect
requirements only when the remaining checked shape agrees; an unrestricted
clause remains unrestricted. Per-call instantiation does not replace
the declaration contract. Failed or unresolved declarations have no view.
`CheckedCallableContract::kind()` returns the public `CallableKind` (`Pure`,
`Proc`, or `Stream`), excluding CLI entry declarations. `ModuleExportType`
uses `GenericCallable { kind, optional }` for quantified exports. Its
`field_type()` returns `Option<Type>`; an unsupported generic stream value
projection has no ground callable representation.

`source_annotation()` returns source text only for expressible callable types;
callers recheck it in the insertion scope. Displayed `forall` notation is
diagnostic text, not an annotation to insert. A `T0: MapKey` binder reports the
existing finite key-domain requirement on that type parameter.

## Lint

`xsht lint` analyzes checked facts. It skips files with check errors and
includes check warnings. Lint warnings fail with status 1; notes are advice,
exit 0 on their own, and are counted at the end of a report that contains them.
`--deny-notes` makes notes fail with status 1.
For multiple files, the highest status wins: 1 for lint warnings, 2 for check
or read errors, and 4 for write errors. File order does not change the status.

`--only` selects lint rules or other fixable diagnostic codes. Naming a rule
enables it even when its `[lint]` switch is off, but `[lint.RULE] exclude` still
applies; inferred-return rules remain off when `[check] annotate` writes
returns. A scoped fix edits only the selected spans and does not format other
bytes. Unscoped fixes format rewritten files. Fix candidates are reparsed and
rechecked; a fix is declined if it adds checker diagnostics or drops comments.
`--runless` reports external-command use unless `[lint] runless-except` permits
that command. `xsht lint --list` prints the lint catalog, with `--format jsonl` for tools.

`lint.unused-callable` reports an unexported callable that no bundle entry
reaches. A `proc main` or `cli main` is an entry in every module, including one
the bundle imports, because the same file may also run as a script; native
tests are entries only in the entry script.

`lint.unused-const` reports a private top-level constant that is never read.
Exported constants are part of the module interface and are not reported by this rule.

`lint.unused-export` is the workspace counterpart: it reports an exported
declaration that no module in the discovered workspace references. It resolves
module aliases from `use ... as ...` and `namespace.Name` references in values,
types, signatures, enum variants and error families, and it follows re-export
chains, so a reference from another module's exported binding keeps its target
live. Same-named exports in different modules stay distinct because every
reference resolves through the importing module's alias to exactly one module.
An export that only test modules use, or that only its own module uses, is
reported separately as a note when the rule is selected with
`--only lint.unused-export`; a default run reports only exports that nothing
references. `[dead-code] public-api` declares modules whose exports are a
published interface consumed outside the project, as glob patterns relative to
the configuration directory; the rule reports nothing in them. This repository
declares `stdlib/**/*.xsh` and `core/lib/**/*.xsh` that way. A module named by a
literal `module.load(p"PATH")` path is reached at run time, so its exports are
not reported either; a computed path cannot be recognized and should be
declared with `public-api`. A proc named `main` is invoked by the runner, so it
is an entry rather than an import, and a `--fix` run leaves the workspace
analysis to the next ordinary lint because its rewrites can change which
modules reference an export. A module that exports every required entry of a
`module { ... }` contract is treated as implementing it, and only that module's
exports named by the contract are dynamic interface names; a module that does
not implement the contract is reported normally. A contract with no required
entry cannot identify an implementer and is ignored. An unresolved import
exempts only the members reached through its alias, such as `alias.name`,
because that is the reference the rule cannot follow.

`lint.prefer-inferred-proc-return` remains opt-in. A private return annotation
can make a helper's result easier to read even when inference preserves its
type. The rule proves equality of checked facts before offering a deletion.
It preserves exported signatures, entry signatures, recursive annotations and
annotations needed for contextual typing. Enable it when you want private
helpers to omit redundant return types.

`lint.prefer-atomically-replace` reports a temporary-file publication only
when its final rename explicitly uses `overwrite: true`; a rename that refuses
an existing destination does not have equivalent replacement behavior.

## Native tests

`xsht test` discovers native `test NAME { ... }` declarations and rejects
trace-only flags. See
[test ownership and commands](TESTING.md#native-tests-first) for repository
test selection and profiles. Use `xsht help test` for test-runner options.

`FILTER` selects matching IDs; `--exact FILTER` selects one exact ID. Both
execution, `--list`, and `--list-json` reject an absent exact ID. Repeat
`--exact-id ID` to freeze a set across modules; it cannot combine with
`FILTER` or `--exact`.
Use `--exact-ids-file PATH` to read the set from a JSON array of strings. The
array and each ID must be nonempty. The file must be regular and at most 16 MiB;
symlinks to regular files are accepted. This option cannot combine with `FILTER`,
`--exact`, or `--exact-id`. Every requested ID must exist and occur once,
including during listing. `--list-json` emits the matching IDs as a JSON array,
including IDs with newlines. It cannot combine with `--list` or `--events-jsonl`.
Validation completes before a test starts. A selected module's compiler
diagnostics remain compiler diagnostics; they are not reported as missing IDs.
Invalid unselected modules do not block an exact set. Selected declarations in
the same source module share one prepared program.

`--cov` reports statement-derived line and trace-derived API coverage; `--cov-json PATH` writes
its structured report. `api_hits` counts distinct test IDs in `tests` and
trace events in `events`. Each `source_coverage` entry has `denominator_basis`
(`ast` or fallback `lines`), `executable_line_numbers`, and `line_tests`, an
object mapping line numbers to test IDs. `branches` lists source byte offsets,
the starting line, kind and an `arms` object of execution counts, including
zero counts for untaken outcomes. `total_branch_arms` and `covered_branch_arms`
count possible and taken outcomes for the file. `source_totals_by_basis` keeps the two
denominators separate. Source `category` is `root` or `outside_root`;
`unavailable_sources` lists unreadable observed sources and their known hits.
`test_collection` maps selected IDs to `complete`, `incomplete`, or `missing`;
these statuses describe the traces the harness can observe. Dynamically loaded module
initializers contribute observed statements, branches, and API calls; an unchanged
module reused from the evaluator cache is not initialized again. Totals are lower
bounds when a selected trace is incomplete or missing. The JSON field
`unobserved_children_possible` is always true: observed test and child traces
contribute evidence, but an untraced child or a child killed before writing its
trace cannot be ruled out. A truncated observed child trace or malformed trace
row marks its test incomplete. Complete records from other observed traces still
contribute; the status does not certify that every child was observed.

Fused scanner loops report their entire source span as executed once per fused node run.
Branch points within that span are reported as `fused`, neither taken nor not
taken; `fused_branch_points` counts them separately from covered branch arms.

`--events-jsonl PATH` creates a new file and refuses existing files or symlinks.
It cannot combine with `--list`. Each newline-terminated schema-1 object has
`schema`, `run_id`, and `event`. The stream contains:

- `run_started` with the sorted `selected` ID array and integer `workers` count.
- `case_started` with `case_id`, zero-based `worker`, and integer
  `start_offset_ns` since the run started when a test is admitted.
- `case_finished` with `case_id`, `outcome`, `reason`, and integer `duration_ns`.
  Outcomes are `passed`, `failed`, `skipped`, `timed_out`, `cancelled`, or
  `not_executed`. A reason is null for success, or an object with `kind` and
  `detail`; a timeout also includes its `limit` as a duration string.
- One `run_finished` with `status`, `selected` and `completed` counts, counts
  for every outcome, `reason`, and integer `duration_ns`.

Each selected ID has exactly one terminal outcome. A never-admitted test has
`not_executed` without `case_started`. Consumers must reject unknown schemas,
malformed or duplicate records, invalid order, missing terminal outcomes, and
streams without the final summary; a partial file cannot establish success.
The runner checks its own lifecycle and reports event-write and cleanup errors.
Consumers must also require the actual process status to agree with the final
row: a final write or flush failure can leave readable bytes while the runner
exits unsuccessfully.
Test durations describe execution and scheduling, not performance measurements.
Nested `test.run_*` results retain their existing raw child `status`; native
cases themselves execute in-process and have no invented child exit status.

Required exact-set skips leave the scope incomplete with exit 2. Existing
filter and single-exact skip behavior is unchanged. Failures and timeouts exit
1, retaining any cleanup or runner failure in the final reason when it can be
written. Invalid selection, event output, or incomplete cleanup without an
observed failure exits 2. SIGINT and
SIGTERM stop admission, cancel active tests, and drain owned workers before
exit 130. Pending tests receive terminal outcomes. A second signal aborts
immediately and can leave a truncated stream. An in-process evaluator that
cannot stop within its existing cleanup grace is reported as still running;
that scope cannot pass and requires process shutdown. `--fail-fast` records
remaining selected tests as not executed.

## API queries

`xsht api` queries the language and standard-library registry. With no
selector, it prints a getting-started guide. Use `xsht help api` for query
syntax and output options.

`enum:NAME` selects a built-in enum by its qualified name (`enum:archive.Format`)
or every built-in enum of a module (`enum:archive`). The answer lists each
variant with its purpose.

`error:FAMILY` selects a built-in error family (`error:SshError`). The answer
lists its fields and each variant, with the variant's purpose where the
registry documents one.

`xsht ir-tags` and `xsh::ir::full_instruction_tag_names()` expose the
full-instruction tag names in schema order.

## Desugar

`xsht desugar SCRIPT` prints formatted source with sugar statements replaced
by their core expansion. It does not check or modify the input. It fails if the
input or expanded output does not parse back to the same program.

## Generated references

Generated reference sources and check commands are listed in
[documentation testing](TESTING.md#generated-docs).

## Source representations

`xsht grep` matches semantic AST expressions, respecting expression
boundaries and ignoring whitespace and comments. Uppercase identifiers are
expression metavariables; `ARGS..` matches zero or more arguments. A pattern
beginning with `for` is a loop head: it matches loops with the same number of
bindings, and a metavariable in a binding position matches any loop binding.
`xsht refactor` replaces each matched expression span and reuses captured
source text. Its `--dry-run` prints proposed replacements without writing
files. It does not format; run `xsht fmt` afterwards. See
[Architecture](ARCHITECTURE.md) for AST and CST invariants.

## Profile a script

Run `xsht profile --json profile.json --folded profile.folded script.xsh -- arg`
to collect call attribution. The profiler uses the script's configured module roots
and the CLI entry selected by its arguments. It preserves script output and
prints sites ordered by exclusive time. Method and module sites name the called
operation, and the call graph retains the names of functions in dynamic modules. `--json` writes a report in the
`xsht-profile/1` format. `--quiet` suppresses the human profile summary while preserving script output and requested reports; it cannot be used with `--compare`. `--folded` writes stack paths and exclusive nanoseconds. The report labels its largest-inclusive-child walk as a dominant aggregate stack. It is not a causal critical path. At a parallel stage, the walk ends at the worker with the largest start-delay-plus-wall-time; worker frame paths are not separated by worker. JSON retains the `critical_path` array for existing consumers and adds `critical_path_kind: "dominant-aggregate-stack"`.

`stages` reports each observed parallel stage's executions, items, workers, per-worker item counts and timings, critical time, busy-time imbalance, parent setup, spawn and wait, and buffered result count. Parent setup runs from after the input-size pass to scope entry; spawn runs through the last worker spawn; wait covers the rest of the scope. Times are nanoseconds. Repeated executions sum counts and worker timings; critical time is the maximum. Worker setup starts at thread entry; per-worker slot cloning is included in parent spawn. `buffered_bytes` and `input_bytes` sum per-item structural retained-size estimates, and `buffered_item_max_bytes` is the largest result estimate. Repeated executions sum the totals and take the maximum item size. Each item walk counts shared Arc payloads once, but sharing across items is counted separately. Strings and byte views count their entire backing payload; vectors count capacity, maps and sets count entry storage and nested values, and scalars count zero. The estimate excludes allocator metadata, B-tree node overhead, Arc headers, and opaque resource internals; it is not allocator-exact or RSS. `worker_alloc_peak_bytes` is the maximum thread-local allocation pressure for each worker slot across executions, not RSS or a concurrent live total. Cross-thread frees debit the freeing thread, not the allocating site. `unobserved` lists remaining gaps. Parallel worker timings overlap and must not be added to parent time.
Each site's `scalar_plan_calls` counts calls that entered the verified integer
execution plan. These calls are included in `calls`. Counts include merged
worker observations. Reports written before this counter was added omit it.

Profiling keeps the ordinary execution routes. Scalar call plans, inlined and
forwarded calls, callable plans, fast expressions and integer pipeline callbacks
run as they do without a profile, and the report attributes each call made
inside them to its own site, including the methods a plan compiles inline.
`xsht trace` keeps the same routes and reports each such call with the
`pure.enter`, `pure.exit`, `method.call` and `method.result` events the frame
route emits. Coverage keeps them too and counts the statements, branch arms,
loop decisions and `try` outcomes the frame route counts. A call plan whose
body branches, short-circuits or calls another plan, a single-arm pattern `if`
on a regular expression, and a `for` loop whose body is only such an `if`
still run on frames under coverage.

A dynamic module initializer retains its call stack beneath its `module-init` site,
including work observed before a failed load. Cached reuse does not rerun it.
Each evaluator retains up to 32,768 distinct call paths. After reaching this
limit it continues counting and timing every site and updating paths it already
knows. Calls on omitted paths still run. The report counts those calls in
`completeness.omitted_path_calls` and marks the capture incomplete. Folded
stacks, call edges and the dominant stack cover the retained paths.
The report's `complete` field is false when attribution was dropped. The `execution_status` field records the script's exit status separately. Parallel
worker wall times are overlapping regions; the parent records its wait as blocked.

Run `xsht profile --compare base.json new.json --threshold 10` to compare sites.
The default regression threshold is 10 percent. A matched site's exclusive time is marked regressed only when its increase exceeds both that threshold and ten times the larger calibration cost times the larger call count.

The comparison groups sites by kind, name, and file. It matches identical location sets directly. Across offset shifts, it matches only when each report has one distinct definition or call site of the same kind. Differing sets with multiple locations and missing locations are ambiguous. Added, removed, and ambiguous sites remain visible. This name-based match is a heuristic, not proof that a function is unchanged.

The comparison is inconclusive if either report is incomplete, has dropped or missing attribution, lacks calibration, sites, or an execution status, or uses a missing or unsupported collection mode. Different execution statuses are also inconclusive. It is also inconclusive if there are no unambiguous matches, either side has zero attributed exclusive time, or unmatched sites account for at least 10 percent of either side's attributed exclusive time. The fixed 10 percent comparability bound is independent of the regression threshold. Overlapping worker times are attribution, not elapsed workload time.

The command exits 0 for a clean comparison, 1 for a detected regression, 3 for an inconclusive comparison, and 2 for an invalid input or write error. Inconclusive takes precedence over regression, while individual regression rows remain visible. `--json PATH` writes `xsht-profile-comparison/1` with the existing `sites` rows plus `outcome`, `reasons`, and per-row matching metadata. Consumers must check `outcome` or the exit status before treating the rows as comparable. The format tags and existing fields remain; readers that reject unknown JSON fields must accept the added fields. Older profiles without `execution_status` remain readable but compare as inconclusive. Profile comparison is diagnostic; an ordinary execution with a workload oracle remains the speed gate.

A site identifies a function definition and call span, or a host call span.
The report records calls, inclusive and exclusive wall nanoseconds, blocked
nanoseconds, allocation count, allocation bytes, and caller-to-callee edges.
Allocation totals include allocations in nested calls. Inclusive time includes
blocked time and nested calls. Blocked time includes waits in nested calls.
Dynamic module loads name the canonical path relative to the working directory when
possible. Their `module-prepare` and `module-init` children measure preparation
and top-level execution; cached loads omit the corresponding child. Preparation
has `parse`, `check`, and `lower` phase children; remaining preparation work is
exclusive time on the parent. The calibration value estimates the cost of a
profiling enter or exit hook.

Blocked time counts waits made by the evaluator, including sleep, child waits,
network waits, and process-stream reads. A streamed process lifetime is an
overlapping opaque region: the evaluator may run consumer code while the
process exists. The lifetime is never subtracted from exclusive time.

Ordinary `par-map` merges worker profiles into the parent report. The fused
`par-map`/`reduce` route omits worker attribution and increments `completeness.dropped`.
A nonzero dropped count marks the capture incomplete.
Spawned-child opaque intervals end when the evaluator takes the handle for a
wait or cleanup, so they describe observed overlap rather than exact exit time.
