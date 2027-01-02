//! The long help of `xsht` commands and help topics.
//!
//! `xsht help NAME` and `xsht NAME --help` print these sections after the
//! options; `xsht --help` does not. Each text is paragraphs separated by blank
//! lines, and a line that starts with `- ` starts a list item. The renderer
//! wraps the words, so the source lines need not fit any width.

use crate::xsht::commands::HelpSection;

pub(crate) const CHECK: &[HelpSection] = &[
    HelpSection {
        title: "Checking",
        text: r#"
Each script goes through the same pre-evaluation check path as execution,
including dynamic-boundary checks and lowerability validation. The script does
not run. There is no permissive mode for dynamic values. Unlike `xsh` running a
CLI entry, `xsht check` lowers and verifies every function, including those no
selected command would reach.
"#,
    },
    HelpSection {
        title: "Machine-readable output (--format json)",
        text: r#"
`--format json` writes each diagnostic to stdout as one JSON object on its
own line (JSON Lines); `--format text`, the default, renders them on stderr.
The exit status and the stderr timing line are the same in both formats.

Each object has `code`, `severity` and `message`; the primary location as
`file`, `start_line`, `start_column`, `end_line` and `end_column` (1-based);
`labels`, each with `style` (`primary` or `secondary`), the same location
fields and `text`; `notes`; `helps`, every help message; and `fixes`, each
help that is an explicit edit, with its `message`, the location it replaces,
`start_offset` and `end_offset` in bytes, and the `replacement` text. An
absent value is `null`. A file that cannot be read or decoded is still
reported as text on stderr.
"#,
    },
    HelpSection {
        title: "Annotation (--annotate)",
        text: r#"
`--annotate` writes safe inferred annotations in place, and only when checking
and lowerability produce no diagnostics. The default classes are defaulted
parameters, inferred returns and exported bindings; `locals` is opt-in. A bare
`--annotate` uses `[check] annotate` when the config sets it (see
`xsht help config`).
"#,
    },
    HelpSection {
        title: "Interface qualification (--compare-with)",
        text: r#"
With `--compare-with ORIGINAL_ROOT` and `--candidate-root CANDIDATE_ROOT`,
`xsht check CANDIDATE_PATH...` qualifies callable interfaces, CLI parsing contracts,
exported type-name availability and checked body facts. It writes neither tree.
It requires explicit entries and cannot combine with `--annotate` or
`--summary`.

Entries must be existing `.xsh` files inside the candidate root; a directory
is not an entry selector. Relative paths are relative to the working directory.
Each candidate source maps by its relative path to an existing original file.
Both complete programs use the original configuration and module roots, with
the candidate entry and import bytes loaded at the original canonical paths, so
nominal schema identity is the same in both.

The command checks and prepares each program once and does not run
initialization. Internal host declarations are excluded from both sides.
Embedded standard-library modules load normally.

Successful comparison prints `xsht check interface qualification: N callable,
M CLI`. The counts are unique physical source-path and name keys on the
original side, so a declaration loaded by several selected entries counts once.
At least one count must be nonzero.
"#,
    },
    HelpSection {
        title: "What qualification compares",
        text: r#"
- Declarations: each selected entry context must have the same declaration
set, keyed by logical source path and name, with the same export visibility. A
declaration can have different nominal schema identities as an entry and as an
import, so each context is compared only with its counterpart. Candidate
imports must resolve to the corresponding files, also through symlinks and
configured module roots.
- Callables: an original generic contract must stay equivalent; an original
concrete contract must be an instance of the candidate contract under the
checker's canonical comparison. A missing, extra, mismatched, unresolved or
unsupported contract fails with status 2 and a declaration diagnostic.
- CLI entries: command paths, parameter parser domains, defaults, rest
parameters and declared effect bounds. Help text and runtime behavior need
separate paired tests.
- Exported type names: each selected entry must export the same set, keyed by
relative source path and name. This covers aliases, bounded types, record
schemas, module contracts, enums and error families; a missing, renamed, newly
private or added public name fails. Private helper names and generic binder
spellings are not in the set. Ordinary structural alias semantics stay. The
check establishes name availability, not equivalence of every unused type
definition; definitions used in callable, schema and body contracts keep their
canonical comparisons.
- Checked bodies: the complete checked body owner set of each selected
program, keyed by selected entry, canonical source path, module-resolution key
and entry or declaration name. Checked operation and stage selections, effect
summaries and emitted runtime validation boundaries must be preserved under the
canonical body contract. A body loaded in several entry contexts is compared
per context. Within one entry, bodies with the same key must have mutually
preserved contracts. Missing facts, unsupported capture and preparation errors
fail qualification.

These checks do not establish runtime behavior equivalence.
"#,
    },
    HelpSection {
        title: "Classifications",
        text: r#"
Each failed declaration, CLI or checked-body diagnostic ends with one tag. A
tag does not change the exit status: any reported mismatch fails.

- `[interface-drift]`: a public signature change, a contract comparison that
cannot be established, or a checked-body difference the strict comparison
cannot preserve.
- `[expected-private-generalization]`: a private callable whose candidate
scheme is at least as general as the original annotation. The annotated
contract stays an established instance after the candidate scheme instantiates
its parameters and return, and an original structural schema boundary implied
by the contract's own ground type may be absent from the candidate. Retained
and nominal schema boundaries still count as drift. A checked-body diagnostic
gets this tag only when its private declaration satisfies the generalization
and the body source is unchanged, also when the interface comparison accepts
the instance.
- `[checked-body-drift]`: every other checked-body difference.
"#,
    },
    HelpSection {
        title: "Source roots",
        text: r#"
Both roots bound the source view. Reachable user imports must stay inside the
original root and have candidate files, and reachable module paths must resolve
inside their own root. Every candidate `.xsh` file must have an original
counterpart: adding or deleting modules is not supported. Source discovery
skips symlinks, `.git`, `.work`, `target` and `node_modules`. Candidate import
validation fails when the current `XSH_MODULE_PATH` resolves a module outside
`CANDIDATE_ROOT`.
"#,
    },
];

pub(crate) const FMT: &[HelpSection] = &[HelpSection {
    title: "Who runs it",
    text: r#"
For a person who wants their own files laid out. Agents, checks, fixes and
builds do not run it, and no check depends on layout.
"#,
}, HelpSection {
    title: "Configuration",
    text: r#"
The width is `[format] line-width` (default 120). Directory discovery also
skips files that `[format] exclude` matches. See `xsht help config`.
"#,
}];

pub(crate) const LINT: &[HelpSection] = &[
    HelpSection {
        title: "Exit status",
        text: r#"
Lint analyzes checked facts. It skips files with check errors and includes
check warnings. A lint warning exits 1. A note is advice: notes alone exit 0,
and a report that has notes ends with their count; `--deny-notes` makes them
exit 1. Over several files the highest status wins: 1 for lint warnings, 2 for
check or read errors, 4 for write errors. File order does not change the
status.
"#,
    },
    HelpSection {
        title: "Selecting and fixing",
        text: r#"
`--only` selects lint rules or other fixable diagnostic codes. Naming a rule
turns it on even when its `[lint]` switch is off, but `[lint.RULE] exclude`
still applies. Inferred-return rules stay off when `[check] annotate` writes
returns.

`--only exact` selects the repairs of rejected source that can mean only one
program, such as a detached `else` or `&&` for `and`. It leaves out fixes that
choose for the author, such as discarding an ignored result. `xsht lint --fix
--only exact FILE` is therefore safe to run before reading the errors.

A fix changes only the text it replaces and never formats the file. Every fix
candidate is reparsed and rechecked, and a fix is declined when it adds checker diagnostics
or drops comments. Before that, `--fix` repairs rejected spellings that have one
exact replacement, such as a detached `else`. Those repairs are kept while
other errors remain; a file under an invalid config is left unchanged.
`--runless` reports external-command use unless `[lint] runless-except` permits
the command. `--list` prints the rule catalog; `--format jsonl` prints it for
tools. Rule switches and excludes are in `xsht help config`.
"#,
    },
    HelpSection {
        title: "External command signatures",
        text: r#"
A `[command-signature.NAME]` section (see `xsht help config`) opts one
statically named command into flag checking; without one nothing changes. Only
`run NAME ...` with a literal head is checked. A flag list is checked up to the
first argument that is not a literal word. Short flags may cluster, and
checking stops at `--`. An applet is judged only when every argument is
literal, so computed heads and spliced or interpolated arguments are never
judged.

With `applet`, the script's `cli main` entry, checked as `xsht check` checks
it, is the signature. Lint parses the call's arguments with that entry's own
parser and reports the usage error the applet would raise, such as an unknown
flag, a missing or surplus operand, or a value of the wrong type; `--help` is
valid. A script that does not check, or that has no single `cli main` entry
without a subcommand path, fails the lint run and names the section.

A finding is `lint.command-signature`, an error, when the signature is complete
and its two versions are equal; otherwise it is
`lint.command-signature-advisory`, a warning, so a partial or stale signature
never fails hard. Checking reads only the source and configuration, plus the
applet script and its imports. It does not run or look up the tool or the
applet, and reads no file or network on the call's behalf. A signature
describes flags and argument shapes, not effects or authority. Flag lists do
not model subcommands, or flag arguments beyond `value-flags`.
"#,
    },
    HelpSection {
        title: "Rule notes",
        text: r#"
Lint reports findings in the selected files and in the modules they import from
the same repository. An imported module of another repository, such as a pinned
dependency on `XSH_MODULE_PATH`, is checked but reports no lint finding, and
`--fix` does not write it; one line names the modules this left out. Select a
file to lint it.

`lint.unused-callable` reports an unexported callable that no bundle entry
reaches. A `proc main` or `cli main` is an entry in every module, also in an
imported one, because the same file may run as a script; native tests are
entries only in the entry script.

`lint.unused-const` reports a private top-level constant that is never read.
Exported constants are module interface and this rule does not report them.

`lint.unused-export` reports an exported declaration that no module in the
discovered workspace references. It resolves module aliases from
`use ... as ...` and `namespace.Name` references in values, types, signatures,
enum variants and error families, and follows re-export chains, so a reference
from another module's exported binding keeps its target live. Same-named
exports of different modules stay distinct, because each reference resolves
through the importing module's alias to one module. An export that only test
modules or only its own module use is a separate note, reported when the rule
is selected with `--only lint.unused-export`; a default run reports only
exports that nothing references.

`lint.unused-export` reports nothing in modules that `[dead-code] public-api`
declares a published interface. A module named by a literal
`module.load(p"PATH")` path is reached at run time and is not reported; a
computed path cannot be recognized, so declare its module with `public-api`. A
proc named `main` is invoked by the runner, so it is an entry, not an import. A
`--fix` run leaves this workspace analysis to the next ordinary lint, because
its rewrites can change which modules reference an export. A module that
exports every required entry of a `module { ... }` contract implements it, and
only its exports that the contract names are dynamic interface names; a module
that does not implement the contract is reported normally. A contract with no
required entry identifies no implementer and is ignored. An unresolved import
exempts only the members reached through its alias, such as `alias.name`.

`lint.prefer-inferred-proc-return` is opt-in, because a private return
annotation can make a helper easier to read even when inference keeps its type.
It proves equality of checked facts before it offers a deletion, and keeps
exported signatures, entry signatures, recursive annotations and annotations
needed for contextual typing.

`lint.prefer-atomically-replace` reports a temporary-file publication only when
its final rename uses `overwrite: true`; a rename that refuses an existing
destination does not replace the same way.
"#,
    },
];

pub(crate) const MODULE_GRAPH: &[HelpSection] = &[
    HelpSection {
        title: "Resolution",
        text: r#"
The loader that runs a program resolves each `use`. It looks beside the
importing file and then in DIR. `XSH_MODULE_PATH` and `xsht-config.ini` take no
part, so the same files always give the same graph. Nothing is type-checked or
run.
"#,
    },
    HelpSection {
        title: "Output",
        text: r#"
One JSON object on stdout:

- `schema_version`: 1. A change in the meaning of a field changes it.
- `runtime_revision`: the 40-digit commit this `xsht` was built from, or `null`
for a build of a modified tree or without a recorded commit.
- `entries`: the entries, as given.
- `modules`: every file the entries load, themselves included, sorted by
`path`, its slash path below DIR. `imports` lists the file's `use` statements in
order.

Each import has its dotted `name` and a `resolution`: `standard` for a module of
this executable; `library` for an embedded `stdlib.NAME`, with NAME in
`library`; or `file`, with the `path` of an entry in `modules`.
"#,
    },
    HelpSection {
        title: "Exit status",
        text: r#"
0 prints the graph. 2 prints nothing on stdout and reports every problem on
stderr, each at the import that has it: a module that is missing, with the
candidate files; one that cannot be read or parsed; an import cycle; a file that
conflicts with an embedded library; an imported `cli main`. Bad arguments also
exit with 2.
"#,
    },
];

pub(crate) const SURFACE: &[HelpSection] = &[
    HelpSection {
        title: "Output",
        text: r#"
`xsht surface --format jsonl FILE...` writes one JSON object per input file on
stdout, in the order given; `--root DIR` discovers `*.xsh` files under DIR as
`xsht check` does and prints rows in sorted path order. `jsonl` is the only
format and the default. Fields:

- `file`: the input path as given or discovered.
- `status`: `ok`, `parse_error` or `check_error`.
- `diagnostics`: each diagnostic's `code` and `severity`, matching
`xsht check --format json`; a diagnostic without a code uses
`diagnostic.uncoded`. A file that cannot be read yields `parse_error` with code
`io.read-error`.
- `imports`: direct resolved import source paths. `deps`: their transitive
closure, direct imports included, without the file itself. Paths are relative
to the working directory when below it. Embedded standard-library modules are
not file paths and are omitted.
- `api`: sorted canonical `xsht api` ids used by the file, each with `id`,
`kind` and `count`. Module calls, methods, records, enums, error families and
language references use the catalog ids. A module call emits
`module.MODULE.FUNCTION` and `module.MODULE`; a method call emits
`method.RECEIVER.METHOD` from the checker's receiver type. When that type is
unavailable, a method id is emitted only when exactly one receiver defines the
method name.
- `language`: sorted language construct tags (`language.control.if`,
`language.expr.pipe`, `language.decl.record`, and so on) with kind `construct`,
and effect tags (`language.effect.fs`) with kind `effect`.
- `effects`: capability families written in effect clauses or required by
resolved API calls and command forms.
- `type_forms`: type forms referenced by annotations, declarations and checked
expression types (`record`, `enum`, `error`, `Result`, `Optional`, `List`,
`Map`, `Set`, `Str`, `Int`, and so on).

A parsed file whose check fails still yields the syntactic surface. A parse
failure yields diagnostics and whatever syntactic surface the recovered arena
still exposes; a file that could not be read yields an empty surface.
`repo` is not derived and is omitted.
"#,
    },
    HelpSection {
        title: "Exit status",
        text: r#"
0 emits a row for every input file, including files with parse or check
errors. 2 reports bad arguments, configuration or discovery failures on
stderr.
"#,
    },
];

pub(crate) const PROFILE: &[HelpSection] = &[
    HelpSection {
        title: "Script mode",
        text: r#"
The profiler uses the script's configured module roots and the CLI entry its
arguments select. The script's stdout and stderr stay undecorated;
diagnostics go to stderr. `process.script_path()` returns the script operand
as written, also a relative path or a symlink alias. The summary lists sites
by exclusive time. Method and module sites name the called operation, and the
call graph keeps the names of functions in dynamic modules. `--quiet` keeps
the script output and requested reports, and cannot be used with `--compare`.
A failed report write exits 4.

`--json` writes the `xsht-profile/1` format. `--folded` writes stack paths with
exclusive nanoseconds. The report's largest-inclusive-child walk is a dominant
aggregate stack, not a causal critical path: JSON keeps the `critical_path`
array and sets `critical_path_kind: "dominant-aggregate-stack"`. At a parallel
stage the walk ends at the worker with the largest start delay plus wall time;
worker frame paths are not separated by worker.
"#,
    },
    HelpSection {
        title: "Native and hybrid modes",
        text: r#"
`--native` and `--hybrid` profile compiled execution instead of the
interpreter. They cannot be combined with each other or with `--compare`.
`xsht profile --native|--hybrid` needs an XSH checkout, found from
`XSH_SOURCE_ROOT`, the `xsht` build directory, or the working directory. It
builds the `native-lex` translator once in the checkout's target directory,
packages the script into a private temporary directory (with `--hybrid`, every
refused direct call becomes a verified interpreted boundary), builds the
`native-program` executable under the `profiling` profile with frame pointers,
line tables and symbols kept, and runs it from the working directory.

The program samples its own stack with a helper thread that sends `SIGPROF` to
the evaluating thread at `XSH_PROFILE_RATE_HZ` (default 100). The signal
handler captures the interrupted program counter and frame pointers; the
helper thread unwinds the frame-pointer chain and the executable's symbol
table resolves each frame to the compiled XSH function index, the function's
definition span, and runtime helper names. A sample in a runtime helper is
charged to the compiled function executing at the signal, and each sample adds
its weight to the inclusive time of every XSH function on the unwound stack.
A call inside interpreted code through a verified boundary is attributed to
the interpreted callee. The sampler writes `xsht-native-profile/1` beside the
run; the report keeps the script's exit status, stdout and stderr.

The `xsht-profile/1` report adds three sections to the interpreted shape:
`execution` (mode, compiled and interpreted function counts, rate, samples,
dropped samples, wall time, sample clock and exact sample accounting,
boundary totals and per-site boundary calls and nanoseconds,
`XSH_PREPARED_CACHE_RECEIPT` phases when a run wrote them, and
the program's own phase marks when it keeps them under `XLD_TIMING` — the
profile runs the program with `XLD_TIMING` pointing at a private file unless
the caller set it),
`allocations` (total count, bytes, live and peak live bytes, and per-site
count, bytes, attributed live and peak bytes) and `cow` (copy-on-write and
clone events per kind and per site, with copied items and bytes). Sites carry
`definition_span`, `file` and `line` from the embedded sources, plus `samples`
and `inclusive_samples`. `execution.sample_clock` is `"elapsed-wall-clock"`:
periodic samples estimate elapsed time, not CPU time, and native edges count
sampled stack adjacencies rather than actual call events. The recorded
sample count equals `execution.sample_accounting`'s direct leaf, frame
fallback and unattributed sample counts summed together. Samples with at
least one unresolved frame are counted separately and may still have known
leaf attribution. Zero recorded samples or dropped samples make the sampling
report incomplete. Inconsistent sample counts, rates or unknown XSH function
indices refuse report generation. `provenance` identifies the observed source
bundle (length-prefixed names and source text, SHA-256), the loaded runtime's
build revision when known, and the observed executable bytes. Native runs
select Cargo's reported artifacts, bind the package's complete member hashes
and translator bytes, and require the sampled runtime's observed embedded
source digest and build revision to agree. On Linux the process executable's
actual device and inode must match the measured binary; other hosts do not
claim that process-level check. Clean Git checkout revisions are verified
around the builds and run; dirty/exported checkouts report no source revision.
These are content and build identities, not signatures, CPU qualification or
proof of isolated benchmark conditions. Allocation and copy-on-write attribution
uses the compiled function current on the evaluating thread at the event; frees debit
the freeing thread's current function. Peak live bytes is the largest
attributed live balance of a function, not process RSS. The sampler reports
`completeness.mode: "sampling"` and `critical_path_kind: "sample-hot-stack"`.
`--folded` writes sample stack paths with sampled nanoseconds. A stack is unwound through the
sampled thread's frame-pointer chain, so caller frames appear only while the program kept frame
pointers: the `profiling` profile that `xsht profile` builds passes `-C force-frame-pointers=yes`,
while an x86_64 `verification` build omits them and reports depth-one stacks whose leaf is still
the compiled function index the program published.
"#,
    },
    HelpSection {
        title: "Sites and time",
        text: r#"
A site is a function definition and call span, or a host call span. The report
records calls, inclusive and exclusive wall nanoseconds, blocked nanoseconds,
allocation count and bytes, and caller-to-callee edges. Allocation totals and
inclusive time include nested calls; inclusive time includes blocked time. The
calibration value estimates the cost of one profiling enter or exit hook.

Blocked time counts waits the evaluator makes, including those in nested
calls: sleep, child waits, network waits and process-stream reads. A streamed
process lifetime is an overlapping opaque region, because the evaluator may run
consumer code while the process exists; it is never subtracted from exclusive
time. Spawned-child opaque intervals end when the evaluator takes the handle
for a wait or cleanup, so they describe observed overlap, not exact exit time.
Parallel worker wall times overlap; the parent records its wait as blocked.
Overlapping worker times are attribution, not elapsed workload time.

A dynamic module load names its canonical path relative to the working
directory when possible. Its `module-prepare` and `module-init` children
measure preparation and top-level execution; a cached load omits the
corresponding child. Preparation has `parse`, `check` and `lower` children, and
the rest of it is exclusive time on the parent. An initializer keeps its call
stack under its `module-init` site, including work observed before a failed
load.

Profiling keeps the ordinary execution routes: scalar call plans, inlined and
forwarded calls, callable plans, fast expressions and integer pipeline
callbacks run as without a profile, and each call made inside them is
attributed to its own site, including methods a plan compiles inline. Each
site's `scalar_plan_calls` counts the calls that entered the verified integer
execution plan; they are included in `calls`. Counts include merged worker
observations. Reports written before this counter existed omit it.
"#,
    },
    HelpSection {
        title: "Parallel stages",
        text: r#"
`stages` reports each observed parallel stage: executions, items, workers,
per-worker item counts and timings, critical time, busy-time imbalance, parent
setup, spawn and wait, and the buffered result count. Times are nanoseconds.
Parent setup runs from after the input-size pass to scope entry, spawn through
the last worker spawn, and wait for the rest of the scope. Worker setup starts
at thread entry; per-worker slot cloning counts as parent spawn. Repeated
executions sum counts and worker timings, and critical time is their maximum.
Worker timings overlap and must not be added to parent time.

`buffered_bytes` and `input_bytes` sum per-item structural retained-size
estimates, and `buffered_item_max_bytes` is the largest result estimate;
repeated executions sum the totals and take the maximum item size. Each item
walk counts shared Arc payloads once, but sharing across items counts again.
Strings and byte views count their whole backing payload, vectors count
capacity, maps and sets count entry storage and nested values, and scalars
count zero. The estimate excludes allocator metadata, B-tree node overhead, Arc
headers and opaque resource internals: it is not allocator-exact and not RSS.

`worker_alloc_peak_bytes` is the largest thread-local allocation pressure of
each worker slot across executions, not RSS and not a concurrent live total.
Cross-thread frees debit the freeing thread, not the allocating site.
`unobserved` lists the remaining gaps.

Ordinary and queue-fed `par-map` merge worker calls into the parent report.
Queue-fed stages report callback attribution but not worker lifetime timings.
The fused
`par-map`/`reduce` route omits worker attribution and increments
`completeness.dropped`.
"#,
    },
    HelpSection {
        title: "Completeness",
        text: r#"
Each evaluator keeps up to 32768 distinct call paths. Past that limit it still
counts and times every site and updates the paths it knows, and calls on
omitted paths still run; the report counts them in
`completeness.omitted_path_calls`. Folded stacks, call edges and the dominant
stack cover the kept paths. The `complete` field is false when attribution was
dropped or omitted. `execution_status` records the script's exit status
separately.
"#,
    },
    HelpSection {
        title: "Comparing profiles (--compare)",
        text: r#"
A matched site's exclusive time is regressed only when the increase exceeds
both the threshold percentage (default 10) and ten times the larger calibration
cost times the larger call count. Sampling and hook attribution measure
different clocks; matched deltas across those collection modes are
descriptive only, never a clean or regressed comparison. Sampling
comparisons also require the same sampling rate, reconciled samples and
observed native provenance receipt (including Linux process executable
identity), and less than 10 percent of recorded samples without direct leaf
attribution. Old reports without these receipts remain descriptive, not
clean or regressed. Different source revisions can still match sites; a
downstream acceptance gate must check the receipt against its expected source
and runtime identity.

Sites are grouped by kind, name and file. Identical location sets match
directly. Across offset shifts, sites match only when each report has one
distinct definition or call site of that kind. Different sets with several
locations, and missing locations, are ambiguous. Added, removed and ambiguous
sites stay visible. This name-based match is a heuristic, not proof that a
function is unchanged.

The comparison is inconclusive when either report is incomplete, has dropped or
missing attribution, lacks calibration, sites or an execution status, or uses
a missing or unsupported collection mode; when the execution statuses differ;
when there are no unambiguous matches; when either side has zero attributed
exclusive time; or when unmatched sites have at least 10 percent of either
side's attributed exclusive time. That 10 percent bound does not depend on the
threshold. Profiles without `execution_status` stay readable but compare as
inconclusive. Both `attribution` and `sampling` collection modes are accepted,
so interpreted, native and hybrid reports compare in one schema. A sampling
report has no hook calibration (`overhead_ns_per_hook` is 0), so its noise
floor is zero and the threshold alone decides a regression. When a site's name
differs across modes (a compiled profile keeps the qualified module path), one
group on each side whose only location is the same definition or call site
matches by kind, file and location; the row records
`match_method: "kind-file-location"`.

The `outcome` and exit status are 0 for `clean`, 1 for `regressed` and 3 for
`inconclusive`; the status is 2 for invalid input or a write error.
Inconclusive wins over regressed, and the regressed rows stay visible. `--json PATH`
writes `xsht-profile-comparison/1`: the `sites` rows with per-row matching
metadata, plus `outcome` and `reasons`. Check `outcome` or the exit status
before treating rows as comparable. Format tags and fields stay; readers that
reject unknown JSON fields must accept added ones. Comparison is diagnostic: an
ordinary run with a workload oracle remains the speed gate.
"#,
    },
];

pub(crate) const TRACE: &[HelpSection] = &[HelpSection {
    title: "Tracing",
    text: r#"
Tracing runs only under `xsht`: `xsh` rejects these options. The script's
stdout and stderr stay undecorated; diagnostics go to stderr.
`process.script_path()` returns the script operand as written, also a relative
path or a symlink alias. Tracing keeps the ordinary execution routes, as
profiling does (see `xsht help profile`), and reports each call inside them with the `pure.enter`, `pure.exit`, `method.call` and
`method.result` events the frame route emits. A failed trace write exits 4.
"#,
}];

pub(crate) const API: &[HelpSection] = &[HelpSection {
    title: "Summary as JSON Lines",
    text: r#"
With no query, `xsht api` prints a getting-started guide.
`xsht api summary --format jsonl` prints one JSON object with
`schema_version: 1`. `method_receiver_count` is the number of method receivers
and `method_receivers` is their inventory. The object also has the module,
record and language inventories with their counts. Field names are unique, so a
strict JSON decoder reads the whole object without losing a count or an
inventory.
"#,
}];

pub(crate) const TEST: &[HelpSection] = &[
    HelpSection {
        title: "Running",
        text: r#"
`xsht test` discovers native `test NAME { ... }` declarations under `tests/`,
or under the config's `test_roots` (see `xsht help config`). It does not take
trace options. Selected declarations of one source module share one prepared
program, and all of them run on threads of one process.
"#,
    },
    HelpSection {
        title: "Isolation (--isolate-files)",
        text: r#"
`--isolate-files` runs each test file in a process of its own. A test that
aborts, or that a signal ends, then fails with its ID and the signal, a new
process runs the rest of its file, and every other test still reports a
result. Selection, skips, failures, timeouts, output, coverage and exit status
are otherwise those of an ordinary run.

The differences: tests of one file run one after another, `--jobs` counts
files, and each process checks its file again, which costs CPU time. A test
reads an empty standard input. Finding and checking the test files still
happens in the runner itself, so a crash there ends the run. Each process
prepares its own file and evaluates its top-level declarations, so a crash
there ends only that file.

Processes that a test leaves behind are killed when its file's process ends.
On Linux that covers every descendant and needs procfs with child lists; on
macOS it covers the ones that stay in the process's session. A process that
does not respond within 30 seconds of its test's limit is killed and the test
reports the timeout. `--isolate-files` cannot combine with `--list` or
`--list-json`.
"#,
    },
    HelpSection {
        title: "Selecting tests",
        text: r#"
`FILTER` selects the IDs that contain it, and `--exact` selects the one ID
equal to it; several FILTERs select every ID any of them selects. Running,
`--list` and `--list-json` all reject an absent exact ID. Running also rejects
a FILTER that selects nothing; the listing options print an empty list.
`--exact-id` freezes a set across modules. `--exact-ids-file` reads the set
from a JSON array of strings: the array and each ID must be nonempty, and the
file must be a regular file of at most 16 MiB (a symlink to one is accepted).
Every requested ID must exist and occur once, also when listing.
`--list-json` prints the matching IDs as one JSON array, also IDs that contain
newlines.

Selection is validated before any test starts. A selected module's compiler
diagnostics stay compiler diagnostics, not missing IDs, and invalid unselected
modules do not block an exact set.
"#,
    },
    HelpSection {
        title: "Impact selection (--record-impact, --affected)",
        text: r#"
`--record-impact PATH` atomically writes a versioned per-test impact index
after a successful full run from a clean Git checkout. `--affected PATH` reads
that index and selects tests affected by Git content changes, including
untracked files. `--affected-since REV` requires REV to match the index's
recording base; a mismatch runs the full suite. Invalid, stale, unsafe, or
empty selections also run the full suite. For files observed by a test, the
index records absence or local file identity, mode, size and timestamps.
Changing these inputs can select tests even when Git reports no change to
the file. The index includes a digest of the checkout path. Moving the
checkout or changing the project directory runs the full suite.

`--shadow` runs the full suite and compares its results with affected
selection. `--explain` prints the selection reason for each test to stderr.
`--impact-json PATH` writes a schema-1 object with `schema`, `mode`,
`selected_ids`, `omitted_ids`, `missed_failures`, `fallback`, `selected_us`,
`total_us`, `selection_us`, `recheck_us` and `phases`. The ID arrays are
sorted, `mode` is `affected` or `shadow`, and `fallback` is null or a reason.
A run clears the previous impact report before executing tests. An interrupted
or incomplete event stream produces no report. A change to the set of
modified paths or to an omitted test's observed files invalidates the
comparison. Durations are integer microseconds. `selected_us` and `total_us`
sum case durations, which can overlap. `selection_us` includes the final
input check (`recheck_us`).

`phases.elapsed_us` measures runner wall time through the final event,
including setup and cleanup. Within `phases`, `discovery_us` covers setup
and inventory, `load_us` reads and loads modules, `check_prepare_us` spans
parallel checking and preparation, and `execution_us` spans case execution.
`check_worker_us` sums checking durations within `check_prepare_us`.
`prepare_worker_us` sums module preparations, including those performed
lazily in execution before a file's first test. These sums can exceed wall
time. Check the command exit
status as well as the report. Use ignored or out-of-tree paths for the
index and reports.

Use the same whole-file filters (for example, `_test.xsh`) for recording and
selection. Shadow executes that entire scope. Tests with unknown inputs,
processes, environment reads or directory dependencies stay selected.
This includes GNU option parsing and queries for mount or filesystem state.
`--record-impact` cannot combine with `--affected`. Both impact modes reject
individual test filters, `--exact`, `--exact-id`, `--exact-ids-file`, `--list`,
`--list-json` and `--fail-fast`. `--record-impact` also rejects
`--isolate-files`. `--affected-since`, `--shadow`, `--explain` and
`--impact-json` require `--affected`. Invalid option combinations exit 2.
"#,
    },
    HelpSection {
        title: "Discovery progress (--progress)",
        text: r#"
`--progress` reports discovery, loading and checking on standard error,
including during listing. It does not change the results on standard output
or the lifecycle event file. Without the flag, discovery is quiet.
"#,
    },
    HelpSection {
        title: "Exit status",
        text: r#"
Failures and timeouts exit 1; a cleanup or runner failure stays in the final
reason when it can be written. An exact set with a skipped test leaves the
scope incomplete and exits 2; filter and single `--exact` skips do not. Invalid
selection, event output, or incomplete cleanup without an observed failure
exits 2.

SIGINT and SIGTERM stop admission, cancel active tests and drain owned workers,
then exit 130. Pending tests get terminal outcomes. A second signal aborts at
once and can leave a truncated event stream. An in-process evaluator that does
not stop within its cleanup grace is reported as still running; that scope
cannot pass and the process must shut down. `--fail-fast` records the
remaining selected tests as not executed.
"#,
    },
    HelpSection {
        title: "Event stream (--events-jsonl)",
        text: r#"
`--events-jsonl PATH` creates a new file and refuses an existing file or
symlink; it cannot combine with `--list`. Each newline-terminated schema-1 object has `schema`, `run_id` and
`event`:

- `run_started`: the sorted `selected` ID array and the integer `workers`.
- `case_started`, when a test is admitted: `case_id`, the zero-based `worker`
and the integer `start_offset_ns` since the run started.
- `case_finished`: `case_id`, `outcome`, `reason` and the integer
`duration_ns`. A reason is null for success, or an object with `kind` and
`detail`; a timeout also has its `limit` as a duration string.
- `run_finished`, once: `status`, the `selected` and `completed` counts,
`counts` for every outcome, `reason` and the integer `duration_ns`.

Outcomes are `passed`, `failed`, `skipped`, `timed_out`, `cancelled` and
`not_executed`. Each selected ID has exactly one terminal outcome; a test never
admitted is `not_executed` without `case_started`. The runner checks its own
lifecycle and reports event-write and cleanup errors.

With event output enabled, the runner flushes each `case_started` row before
running that case, even with parallel workers. After a process abort, inspect
complete start rows without a matching finish to find the possible active IDs.
A missing finish does not by itself identify the cause of an abort;
`--isolate-files` does.

A consumer must reject unknown schemas, malformed or duplicate records, invalid
order, missing terminal outcomes and streams without the final row: a partial
file cannot establish success. It must also require the process status to agree
with the final row, because a failed final write or flush can leave readable
bytes while the runner exits unsuccessfully. Durations describe execution and
scheduling, not performance. Nested `test.run_*` results keep their raw child
`status`; native cases have no exit status of their own, and one whose isolated
process died has the signal in its reason's `detail`.
"#,
    },
    HelpSection {
        title: "Coverage (--cov)",
        text: r#"
`--cov` reports statement-derived line coverage, and with `--api`
trace-derived API coverage. `[coverage] exclude` removes files from the source
denominator. `--cov-json PATH` writes the report:

- `source_coverage`: one entry per file with `denominator_basis` (`ast`, or
the fallback `lines`), `category` (`root` or `outside_root`),
`executable_line_numbers`, and `line_tests`, which maps line numbers to test
IDs.
- `branches` in each entry: source byte offsets, the starting line, the kind
and an `arms` object of execution counts, with zero for an untaken outcome.
`total_branch_arms` and `covered_branch_arms` count the file's possible and
taken outcomes.
- `source_totals_by_basis` keeps the two denominators apart.
- `unavailable_sources` lists unreadable observed sources and their known hits.
- `test_collection` maps each selected ID to `complete`, `incomplete` or
`missing`, which describe the traces the harness can observe.
- `unobserved_children_possible` is always true.
- `api_hits`, with `--api`, counts distinct test IDs in `tests` and trace
events in `events`.

Totals are lower bounds when a selected trace is incomplete or missing.
Observed test and child traces are evidence, but an untraced child, or one
killed before it wrote its trace, cannot be ruled out. A truncated observed
child trace or a malformed trace row marks its test incomplete; complete
records from other traces still count. A dynamically loaded module initializer
contributes its statements, branches and API calls; a module reused from the
evaluator cache is not initialized again.

A fused scanner loop reports its whole source span as executed once per fused
node run. Its branch points are `fused`, neither taken nor untaken, and
`fused_branch_points` counts them apart from covered arms. Coverage keeps the
ordinary execution routes and counts the statements, branch arms, loop
decisions and `try` outcomes the frame route counts. A call plan whose body
branches, short-circuits or calls another plan, a single-arm pattern `if` on a
regular expression, and a `for` loop whose body is only such an `if` still run
on frames under coverage.
"#,
    },
];

pub(crate) const CONFIG: &[HelpSection] = &[
    HelpSection {
        title: "Lookup",
        text: r#"
The nearest `xsht-config.ini` above a file supplies its per-file settings,
whatever the command's working directory. Lookup uses the file's absolute
lexical path and does not follow symlinks. Without a config, tools use the
defaults and the file has no project module roots. Relative paths resolve from
the config's directory. An invalid config fails the command. A list value is
one entry per line: continuation lines are indented, and `#` starts a comment
line.
"#,
    },
    HelpSection {
        title: "Discovery",
        text: r#"
Directory discovery applies the `exclude` rules of the configs between a file
and the walk root; `[format] exclude` adds rules for `xsht fmt`. An outer
config's exclusion stays in force in a nested project, but discovery started in
the nested project does not apply configs above its root. A path named on the
command line bypasses discovery exclusions. Ignore files apply in this order:
`.fdignore`, `.ignore`, `.gitignore`, the shared Git `info/exclude` (also for
linked worktrees), then global Git rules. Discovery prunes ignored directories,
fails on an unexcluded unreadable directory, and does not follow directory
symlinks.
"#,
    },
    HelpSection {
        title: "Keys",
        text: r#"
`include`, `test_roots` and `[coverage] exclude` are read only from the config
in the current directory.

- `include`: more roots for discovery without path arguments.
- `exclude`: globs that discovery skips.
- `module_path`: module roots, searched after file-relative lookup and
`XSH_MODULE_PATH` (default: the config's directory).
- `test_roots`: where `xsht test` looks (default `tests/`). Each entry must
exist.
- `[check] annotate`: the classes a bare `xsht check --annotate` writes.
- `[format] line-width`: a positive integer (default 120).
- `[format] exclude`: globs that `xsht fmt` discovery also skips.
- `[lint]`: rule switches and `runless-except`. Unknown keys, including
retired switches, are errors. `true` turns on a rule that is off by default
and `false` turns off one that is on. Off by default:
`prefer-inferred-pure-returns`, `prefer-inferred-proc-returns`, `prefer-set`,
`prefer-text-pattern`, `enum-test-chain`. On by default: `prefer-inferred-private-effects`,
`prefer-env-string`, `prefer-item-shorthand`, `prefer-tempdir-scope`.
- `[lint] runless-except`: commands that `xsht lint --runless` permits.
- `[lint.RULE] exclude`: globs where one rule does not apply; RULE must be a
lint code, such as `[lint.unused-local]`.
- `[dead-code] exclude`: globs where the dead-code rules do not apply.
- `[dead-code] public-api`: globs of modules whose exports are a published
interface used outside the project; `lint.unused-export` reports nothing in
them.
- `[coverage] exclude`: globs removed from the coverage source denominator.
"#,
    },
    HelpSection {
        title: "[command-signature.NAME]",
        text: r#"
Opts one statically named external command into `xsht lint` flag checking (see
`xsht help lint`). Every key is required except the flag lists and `applet`:

- `reviewed-version`: the tool version whose flags the signature lists.
- `pinned-version`: the version the project runs.
- `complete`: `true` or `false`.
- `flags`, `value-flags`: spellings such as `-b` and `--check`, one per line. A
value flag consumes the next word unless its value is attached with `=`.
- `applet`: an XSH script, relative to the config's directory, whose
`cli main` entry is the signature. It replaces `flags` and `value-flags`.

Any other key is an error.
"#,
    },
];
