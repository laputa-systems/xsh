# Architecture

XSH checks a complete program before execution. Parsing produces an arena
program and a lossless concrete syntax tree (CST). The checker publishes
semantic facts, lowering builds indexed IR, and verification gates execution.
The CST serves formatting and tools that preserve source. The evaluator runs
only the verified indexed program.

For a signature CLI, `xsh` parses the arguments before lowering and selects the
entry command. It lowers and verifies the root statements and functions that
they or the selected entry can reach. A help request or parse error selects no
entry. Checking still covers every function body. The evaluator parses the same
arguments again and executes the verified program. As a result, `xsh` does not
report lowering or verifier failures in functions outside the selected scope.
`xsht check`, `xsht test`, and native test preparation remain eager. Without a
signature CLI, `xsh` prepares every root function and the imported functions the
root can reach, the reachability a `module.load` preparation uses.

[`SPEC.md`](SPEC.md) owns language behavior. This page maps the implementation
and its invariants. [`DESIGN.md`](DESIGN.md) explains syntax choices;
[`TESTING.md`](TESTING.md) owns build and test procedures; `xsht help COMMAND`,
`xsht help config` and [`XSHT-FMT.md`](XSHT-FMT.md) own tool behavior.

## Platform policy

XSH targets the Linux ABI on amd64 and arm64, with musl as its production
baseline and Crabc as its strategic native libc. Linux and Asterinas constitute
its primary optimization domain. Other platforms may be supported incidentally
but must not constrain Tier 1 architecture, performance or implementation
decisions.

| Tier | Platforms | Standing |
| --- | --- | --- |
| 1 | Linux amd64 and arm64 (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`) | Qualified. Design, optimization and release decisions are made here. |
| 1, strategic target | Asterinas amd64; AArch64 later | Part of the optimization domain through the Linux ABI, but not yet qualified. It becomes a qualified platform when an XSH product passes its suite on Asterinas; until then, no claim of support. |
| 2 | macOS arm64 | Supported incidentally. macOS amd64 builds only as a side effect. |
| none | everything else | Unclassified: no code paths, CI or support. A Tier 3 is defined only when a concrete platform and consumer exist. |

| C library | Standing |
| --- | --- |
| Crabc | Strategic native libc. Linux `dist` products link it ([C library](RELENG.md#c-library)). |
| musl | Production baseline and fallback. Tests, CI and every non-`dist` Linux build link it. |
| libSystem | Tier 2, macOS only. |
| glibc | Out of scope. A static musl binary that runs on a glibc host is Tier 1 Linux, not glibc support. |

What the tiers decide:

- **Tier 2 has no architectural veto.** Where Linux and Darwin differ, the
  Linux backend uses the best Linux mechanism, and Darwin gets a thin backend
  behind a narrow boundary at the OS seam. The shared core stays
  platform-neutral only where that costs Tier 1 nothing.
- **Page size is a runtime value.** Linux arm64 runs 4 KiB, 16 KiB and 64 KiB
  pages and Apple silicon 16 KiB; no code assumes 4 KiB.
- **Tier 1 measurements decide.** macOS benchmarks are never authoritative,
  and a Darwin performance regression does not block a release.
- **Correctness has no tier.** Undefined behavior, memory unsafety or a wrong
  result on Tier 2 is a defect, never excused as incidental.

Out of bounds: a generalized portability framework for Tier 2; a slower Tier 1
algorithm chosen for portability; competing implementations kept indefinitely,
allocators included; glibc work; Tier 3 work before a concrete platform exists.

The allocator is the first subsystem held to this boundary: one shared core, a
Linux backend free to use `mmap`, `mremap`, `madvise`, rseq, huge pages and
address-space reservation, and a thin Darwin backend. The 2026-12-20 audit
found the core and the Linux backend compliant, page size read at run time,
and no glibc code. Two parts are unproven: the Darwin backend has never run in a
product, since macOS uses the system allocator, and the 16 and 64 KiB page
geometry is covered by a model and not by such a kernel. The same rule governs
threading, async I/O, process spawning, filesystem traversal, JIT and AOT
compilation, executable loading and sandboxing.

## Packages

The Cargo workspace and its members are listed in `Cargo.toml`. Put a Rust
subsystem in a separate crate when its stable boundary does not depend on XSH
spans, values, diagnostics, or evaluator state. `xsh-net` is the example: its
adapter converts XSH records to Rust requests and turns results back into XSH
data.

The native SSH client is the exception that is vendored whole: `crates/oxish-client`
is ssh-build's `client/` crate at a pinned revision, checked by
`scripts/vendor-ssh-client.sh verify`, and `src/modules/ssh.rs` is the only XSH
adapter. Fix the client in ssh-build and re-vendor it; do not edit it here.

## Filesystem transfer substrate

The internal transfer core for the shell's filesystem commands lives in
`crates/xsh-root/src/transfer.rs` and is re-exported to the `xsh` crate by
`src/modules/fs/meta.rs` and `src/modules/fs/transfer.rs`. It owns the metadata
record (mode, ownership, timestamps, extended attributes, POSIX access ACL
bytes, inode flags), hardlink-group preservation during a tree copy,
cooperative cancellation, and byte/hole progress. Regular-file bytes use the
clone, `copy_file_range`, read/write chain, and source objects are opened with
`O_NOFOLLOW` and checked against their captured identities.

The same module owns staged publication and the crash journal. A transfer is
built inside a private mode-0700 session directory beside the destination and
published with `RENAME_NOREPLACE`; replacement records both objects in the
journal before `RENAME_EXCHANGE` and retires the displaced object only after
capturing and revalidating it. The journal format is the versioned
`.fdu-quarantine-v2-*` protocol (header, stage, retirement and replacement
intent records) with a nonblocking root lock; recovery restores only verified
captures and never replays a publication. It finishes a deletion in one case: a
`mv --replace` within one directory whose destination still holds the published
object. When the destination is another directory, which the record names only by
identity, recovery keeps both files and reports the swapped name. Directories owned by the
journal are `fsync`ed at each record and namespace boundary, and a synchronous
destination parent is available for durable callers. Linux only.

Collision planning (`preflight`, `decide`, `into_basename`) maps `--into`
operands, rejects duplicate outputs, repeated or overlapping sources, and
source/destination ancestry conflicts, and selects transfer, replace, merge,
skip or same-entry before mutation. Merge execution copies into an existing
destination directory and retains its metadata. The quarantine journal is
required by the shell's `cp`, `mv`, `rsync` and `rmrf`, not only by the future
`fdu`; the per-operation record spool is an in-process memory bound whose
durable state is the journal, so no separate receipt spool is retained. The
module has no script-visible contract.

Tree traversal runs a bounded worker pool: a producer enumerates one source
directory at a time and hands leaf work to workers over a bounded channel, so
neither descriptor count nor queued entries grow with tree size. The worker
count is the smaller of the descriptor budget, the remaining address space and
the caller's `Jobs` request; an explicit request above the budget is an invalid
input, and an implicit one that admits no worker fails operationally.

Mount identity comes from `statx` `MNT_ID`. Recursive traversal refuses a
nested source or destination mount unless the request sets
`cross_file_systems`, and the same identity check gates a file that a nested
mount replaced in place. Inode flags that Linux refuses to carry through a
rename (`APPEND`, `IMMUTABLE`) are captured but never set inside staging; the
tree transfer reports them as deferred and publication applies them at the
final name, so a staged object stays renameable until it is visible.

Local sync (`sync_tree`) maps `Exact`, `Into` and `Contents` operands, validates
every mapping by identity before any mutation, and rejects overlaps that would
let a destination redirect a write or delete a source. Regular files are
skipped when kind, logical size and modification time agree; a differing file
is written to a private staging name in the destination directory and renamed
over the target, so a reader never observes a partial update and a failed or
cancelled transfer leaves the previous destination in place with no staging
artifact. `--delete` removes destination-only entries and counts only successful
removals; a denied removal is reported with its path and fails the sync. File
leaves transfer through the bounded worker pool. `durable` synchronizes each
copied file's contents before publication and each destination directory after
it. `dry_run` reports the planned actions for a transfer, merge or sync without
creating staging or journal state.

## The `libxsh` facade

`src/lib.rs` defines the public library surface. `tests/libxsh_api.rs` protects
it. The supported tier is script execution, diagnostics, traces, and the
narrow host adapters in `xsh::host`. Frontend, IR, and process types also serve
first party tools and remain coupled to the implementation. The compiler,
runtime, syntax, checker, and standard modules stay private behind the facade.
A separate core crate or foreign-function interface needs a concrete consumer.

Core command behavior lives in XSH under `core/`; shared XSH libraries live in
`core/lib/`. Standard-module signatures live in `crates/xsh-registry`, host
operations live in `src/modules/`, and operations that need evaluator state
live under `src/runtime/eval/`. Keep command policy and behavior in XSH. Rust
implements host operations and representation; command-specific performance
shortcuts do not move policy into Rust. A native performance exception needs
an XSH implementation and measurements that identify the smallest operation
needing acceleration.

Module resolution is owned by `src/loader.rs` and `src/project.rs`. The loader
searches beside the importing file, then `XSH_MODULE_PATH`, then project module
roots. The executable does not read the rest of the `xsht` configuration.

## Pipeline

| Stage | Main owner |
|---|---|
| Grammar and syntax tables | `src/syntax/grammar.rs` |
| Lexing, CST, and arena program | `src/syntax/lexer.rs`, `src/syntax/cst.rs`, `src/syntax/parser.rs`, `src/syntax/arena.rs` |
| Module loading and project roots | `src/loader.rs`, `src/project.rs` |
| Semantic checking | `src/sema/check/` |
| Lowering | `src/runtime/eval/lower.rs` |
| Indexed schema and verification | `src/runtime/eval/indexed/full/` |
| Execution and stage scheduling | `src/runtime/eval/lowered_run/indexed_run/` |

The parser keeps source structure for tools. Semantic passes use the arena
program and checker facts. `Checker` owns type, signature, and import-binding
decisions; it publishes selected overloads, argument bindings, types, and
effects for lowering and tools. Later stages consume these facts instead of
repeating semantic decisions.

`FullBuilder` encodes the checked program as indexed rows and pools. A
construction gap is a diagnostic. The builder runs `FullVerifier` before it returns a program. Verification checks schemas, ranges, ownership,
IDs, and references, then derives the marks used by the in-place evaluator.
A marked method requires a ground invocation, a name whose registry overloads
all perform synchronous native value operations, and a result that needs no
stream contract. The verifier requires marked operands and enforces the same
128-level height limit as for other expressions. Fallible operations keep their
source spans. Receiver updates retain the assignment continuation that can
transfer the original collection after argument evaluation. Other instructions
use the explicit frame scheduler. Runtime decoders rely on the verified
representation.

A route that declines an expression must do so before dispatching observable
work or consuming a value. In-place execution uses verification marks. Inline
records, conditionals and value blocks use a memoized eligibility proof over
verified instructions before evaluating their children. An inline operand
that exits the expression carries that outcome to its caller. A scalar call
that can decline runs through the current frame scheduler, which retains
completed operands and resumes at the next child. Dynamic calls retain
the callee and evaluated arguments when a scalar body is unavailable.
Serial stage plans separate integer trees from comparisons.
They retain the current item through route selection and deliver arithmetic
errors without reevaluating the stage.

Driver lowering selects immutable input bindings from resolved reads before
reserving slots. Each step allocates a dense frame for those inputs and its
locals; unused known bindings allocate no slot or type-fact row. Every mutable
binding remains available for root synchronization, and signal hooks retain all
known lexical slots. Resolved expression, shorthand, command, and tail reads
preserve binding identity when selecting inputs. Missing binding identities
conservatively retain their slots. The indexed schema and runtime slot checks
use this same dense frame layout.

Immutable driver writer aliases are authenticated iteratively. Each link keeps
its lexical owner and physical input header, and exact type comparison unwinds
after the terminal writer is proved. The shared cycle guard is released on
success and error, so later proofs can reuse the decoder safely.

Driver temporary type metadata supports annotation checks. Generic and callable
contracts require independently authenticated writer evidence. Missing optional
type information does not relax those contracts. Inferred mutable lists with
nested `Any` values carry their closed storage type on their declaration.
Verification checks the initializer and every replacement against this owned
contract.
An explicitly annotated Optional record argument may retain its closed source
type when a null field prevents standalone constructor derivation. Its owned
writer still requires the ordinary producer proof or a complete declaration
validator. The validator runs before binding publication and before the call;
a call's expected result cannot supply this source authority.

Each prepared generic local declaration carries its checked storage type and
an immutable or mutable role, tied to its actual owner and declaration
instruction. The verifier authenticates the initializer before making the
binding visible, checks every assignment against that storage type, and
requires explicit mutable permission. Header and pattern bindings are
intrinsically immutable. Missing, duplicate, foreign, or escaped declaration
evidence is rejected; multiple writers never grant mutation permission.
The lowering slot scope stores one canonical `SchemeType` per resolved binding.
Ordinary bindings use `Ground`; generalized locals retain their published
storage relationship. A ground use-site fact cannot replace an open storage
contract. Field and indexed assignment elaborate checks from that same contract,
so a closed unsigned leaf remains checked inside an open record.

Generic assignment uses the ordinary assignment-path rows. Each selector and
the right side retain their elaboration inside separate lazy value blocks.
Execution evaluates selectors before the right side and commits through the
ordinary update mechanism. Cold verification starts from the actual mutable
declaration, projects each field or collection domain, and proves every selector
and replacement. Compound replacements preserve the storage domain; an unsigned
check cannot substitute for proving the actual operand and target.

An unresolved collection selector retains an `IndexStore` requirement restricted
to List and Map. A separate `StoreValue` requirement relates replacement and
storage without choosing the storage type from the right side. Their source
roles keep selector and replacement obligations distinct from reads and compound
operators at the same source span. Cold verification derives the selected type
from the mutable path and authenticates its assignment fact. Preparation selects
any required unsigned storage check before execution can commit the update.
Fresh map storage holes may close from writes only after excluding support from
parameters, recursive peers, and captures.

Calls collect copied-storage arguments before choosing nullable storage bounds.
Cyclic storage requirements complete their owned input variables together from
the whole cycle's actual arguments and external writes. Dependency cycles finish
before their consumers, and a rejected witness rolls back the whole completion.
An all-null cycle retains `Null`; a nullable witness preserves invariant payload
containers and every selected storage check.

Generic body verification uses an explicit obligation stack and an arena of
lexical frames linked by parent indices. Child obligations finish before a
parent continuation can publish later bindings. The existing indexed return
analysis supplies reachable loop exits, including bare `Unit` exits, even
when ordinary producer demand is absent. Preparation retains no frontend tree
for execution and performs no runtime type solving.

Retained method arguments may establish a receiver type through the selected
registered signature. The verifier reconstructs the receiver from independently
proved arguments and requires exact agreement. Missing template domains and
conversion checks supply no receiver evidence. An authenticated registered `Any`
result stays opaque; using it as a concrete value still requires validation.

Named record constructors in generic bodies reuse ordinary lowering's checked
instance identity, field order, and defaults. Supplied source entries evaluate
before defaults. A prepared constructor schema must match its exact checked type;
cold proof independently derives every physical record field before accepting
the result or its nominal identity. A body result annotation cannot supply that
source evidence or authorize a constructor from another function.
Only checker-selected constructor callees use a static namespace role. Their
arguments and independent module-value reads retain ordinary capture rules.
Checked generic arguments retain exact closed null-bearing shapes through the
existing fresh invocation owner. Ordinary nullable storage seeds still require
non-null payload evidence. A ground checked result context relates to that same
instance before source argument checking through unresolved input variables
bound to actual fresh list literals. Static argument binding selects those
inputs, and only compatible result projections contribute early constraints. Computed arithmetic result variables retain operand-selected
signatures, including when aliased into an input. A checked UInt context constrains
an unresolved intrinsic arithmetic result to Int; existing storage and return
boundaries retain UInt validation. Journaled watcher inheritance follows result
aliases across representative unions before queued operations run. The existing expression completion owner retains the complete result relation
after argument solving and wrapper elaboration. This context does not bind declaration or
recursive-component monotypes. Contextual list literals retain their actual
checker domains as owned producer contexts. A shared context-role classifier admits
closed opaque data only for physical list literals or list builders with an outer
List domain. The literal-argument reader selects that role; other context readers
retain static substitution rules. Cold proof checks actual members, writers,
ownership, and context use before accepting strict generic binder evidence.
Existing Any and Optional widening use checked-value argument elaborations rather than treating
a formal target as the actual producer type.
Guarded record arguments retain their storage contract and a separately proved
read view. The existing optional-read proof authenticates the source binding,
active guards, scope, and intervening mutations before generic call evidence can
use that view. A record literal derives narrowed fields from its effective
writers; a spread proves the original source view while retaining every other
source field. The resulting argument still has an independent ground producer
obligation. Registered unions containing an erased record use the ordinary
erased-record aggregate proof, including extra and overwritten field producers.
Error variant constructors in generic bodies reuse the canonical checked
family, variant, and source-ordered payload binding from ordinary lowering.
Generated default-message and unsigned-check rows retain actual producer types
and immutable scope ownership. Scoped proof authenticates the exact error
identity and complete unique payload against its canonical declaration before
accepting the result; constructor namespaces remain static only at selected
constructor sites.
Constructor instance completion closes schema arguments; surrounding callable
generalization and final fact resolution own the supplied expressions. A closed
constructor field does not close the open row from which its value was projected.
Generic schema applications retain canonical declaration identity and scoped
scheme arguments alongside their actual field contracts. The callable's existing
generalization mapping owns these arguments; phantom arguments without input
evidence remain unresolved errors. Indexed schema metadata uses the same binder
and owner checks as other scheme types. Runtime prepared schemas and validation
targets require closed, reifiable types.
Parametric construction uses the checked-value record-constructor case. Its
fresh scheme-schema root belongs to that exact instruction, including for local
and discarded results. A validated template handle selects one normalized
canonical declaration template per used definition. Existing scheme substitution
links the actual type arguments to that template's field and nominal contracts;
omitted fields retain their canonical literal defaults. The declaration's
canonical nested schema context also retains phantom alias arguments erased by
field-type expansion. Field provenance follows authenticated immutable
initializers and projections, declared parameter schemas, and generic call
return schemas under their actual substitution. A scoped field context without
independent producer provenance blocks lowering. The existing indexed binder-use
census identifies phantom positions before context arguments are visited; only
those positions require exact context equality. Actual field proofs continue to
own ordinary structural compatibility. Cold verification checks
those relationships and the fresh record's actual field producers before
accepting its declared constructor contract. Ground callable return schemas
also retain their canonical checked declaration contract through compact
lowering. Their roots belong to the exact ground function; arguments are
verified under an empty binder scope. A field supplied by a ground call uses
that selected callee's return schema, never the caller's expected annotation.
Ground body verification still proves the actual physical return type and
nominal validation. Phantom arguments absent from that representation remain
part of the authoritative checked declaration contract; indexed ownership
checks do not prove correspondence back to the source declaration. Ground storage and
nominal construction retain their ordinary schema checks. The constructor case
passes through only in verified indexed execution and rejects owned decoding.

Argument expansion shares one source-entry traversal for ordinary `Type` facts
and generalized `SchemeType` facts. Each spread requires a checked finite closed
record. The existing binding map selects destination slots; lowering reads a
borrowed ground or scheme parameter layout and preserves source evaluation order.
Registered argument checks remain attached to their checked source entries.

Generic default expressions join the declaration's existing type, selected-call,
and capture census before generalization. They lower to the ordinary lazy
`DefaultParameter` prefix, including literal defaults. Omitted interior slots
carry the ordinary default token to the callee. Every supplied argument evaluates
before that prefix, and each supplied slot skips its default. Default expression
scopes expose the declaration's captures; formal names enter scope for the body.

Local empty `map.empty()` and `set.empty()` constructors retain their declaration's
actual inference cells in expression and binding facts. Map key and Set element
cells carry the finite `MapKey` requirement defined by `Type::is_map_key`.
Unification journals and propagates that requirement; generalization retains it
on callable type parameters, and every invocation enforces it on the actual
substitution. Imported schemes and callable contracts preserve the same bound.
Cold verification requires it for symbolic Map and Set domains and rejects
missing or malformed parameter metadata. These rows belong to the in-memory
Full IR; they do not define a serialized program format.
Concrete set union and intersection share their result rule between checking
and Full producer derivation: actual set operands retain the left element domain
only when the right operand satisfies its existing storage compatibility. Full
proof derives both operands independently, checks the resulting set against its
consumer, and verifies both sources before execution. A membership predicate
cannot supply the type of a set operation used as its container.

Stream producer error origins use the canonical declaration effect contract.
An inferred producer whose effects are pending retains a pending origin through
the existing effect probe and stream-origin settlement. Only a settled concrete
contract without `error` contributes no error origin; unknown, symbolic, and
fallible contracts stay conservative. Safe mutable reassignment preserves this
proof while existing writer, loop, and capture invalidation remains in force.

Callable application requirements distinguish invocations from known argument
relationships. An invocation owns its actual callee, kind, result and effects.
A known argument relationship retains the real formal layout and the original
argument types in the same scoped worklist and transaction journal. Nullable
formals defer assignability while an input remains unresolved; an independent
field requirement can establish a present record. Remaining relationships
are generalized without changing the input to an Optional. Cold call proof
uses the exact owner and binder and preserves the actual callee's schema and
unsigned runtime guards. Argument relationships cannot supply result, effect,
field-presence or already-validated-value evidence.
Optional destinations use this relationship before binding an unresolved input.
Assignment requirements retain their lexical guard owner and their actual source
span. A distinct source role keeps them separate from calls at the same span.
Annotated optional locals accept symbolic producers through that owned argument
proof. The cold verifier checks the relationship before publishing the local.
Unsigned storage retains its separate physical validation requirement.

Known `FsRoot` receiver calls inside generalized bodies retain their selected
registry signature and source argument-to-parameter mapping. They use the same
receiver-first native operation as ordinary rooted calls, including omitted
optional arguments. The closed receiver, result, effects, resource owner and
native producer contract remain independently checked; no method spelling or
caller supplies the receiver type.

Generic native `json.encode` uses the registry's `JsonCompatible` argument role
for its value. The shared rule checks the actual closed input type with
`Type::is_json_compatible_with`. Wire tags require a retained declaring mapping.
Selected JSON calls retain those mappings once per build. Publication scans the
encoded call census once and preserves existing mapping indices.
Explicit `Any` keeps the ordinary fallible runtime encoder. The optional Boolean
and `Result[Str, Error]` use the existing template relationship. Cold proof retains
every input producer and charges input and mapping traversal.

Pipeline key requirements use `SealedOperation::TypePredicate` in the existing
operation authority. A predicate carries its actual subject type and has no
result, invocation, effect, or computational use-site. `SortKey` accepts `Int`,
`Str`, `Bool`, `Path`, and records of supported keys. `CountKey` accepts `Str`,
`Int`, `UInt`, and `Bool`. These requirements remain distinct from `MapKey`.
Generalization retains the whole subject, including row tails. Invocation
substitution checks every actual field. Cold pipeline proof derives the key
from its input or callback and requires the matching scoped predicate.
Computational operations retain their existing use-site ownership checks.
Sum keeps its Int input and result. Min and Max reuse the existing selection rows
with a distinct `MinMaxItem` predicate on the actual item. That predicate rejects
only outer Any, preserving opaque fields and nested collections under the
ordinary typed ordering behavior. The result retains the item under Result.

Cold generic verification proves actual fixed arguments, rest items and splices
against the selected callable contract. Default prefixes require unique matching
parameter entries, concrete checked parameter representations, actual value and
check compatibility, and independent expression and effect proof. Their lexical
frames exclude formal slots. Resource-bearing default block results use the same
transfer and cleanup authority as other lazy body values.

A generic constant-key projection follows actual immutable initializer
instructions in their lexical creation scopes. It does not infer a key from the
claimed result type. Generalization replaces monomorphic projection residues
with the same canonical scheme-body facts used for other expressions.
Concatenation checks each real operand's payload guarantee before accepting its
result claim; an ordinary complete unsigned check remains a separate boundary.
The checker and verifier share the canonical concatenation validation rule.

Generic constructors reuse the ordinary format parts, list builders, record
entries, and map entries. Format operands retain their individual value blocks;
all constructors preserve source evaluation order. Verification proves every
actual operand, including overwritten fields, before accepting the final
ordered fields or collection payload. Display and map-key domains come from
the checked operand types. Generated set conversion retains the canonical
selected registry method and uses the same native-call proof as a source call.

Inferred pipeline inputs use the existing iteration relationship with a narrowed
container policy. Its five states distinguish ordinary iterable error bounds,
pipeline error bounds, and pipeline error transport. Intersections retain both
the pipeline domain and any enclosing iteration restriction. Full stores the
policy in the existing parameter row and rejects unknown tags or mismatched
error payloads. Pipeline stream transport retains actual source-owner and
producer proofs derived from the physical pipeline instruction.

Generic buffer adapters reuse the ordinary TextLines, BytesChunks, and JsonLines
rows. Their first stage establishes the actual Str or Bytes source and item
type before iterable adaptation. Verification authenticates that source, the
chunk-size expression, stage position, and result under the same function owner;
the ordinary materializing engine retains parsing and cleanup order.
JSON forwarding returns retain the authored `List[Any]` boundary required for
opaque outputs; concrete results such as item counts remain inferred.

Inferred table items use the existing open-row relationship with no required
fields. This constrains only the record head and preserves opaque field types.
The existing table stage rows retain checked column argument mapping, while
cold body proof checks the actual record item and `List[Str]` configuration
under its source owner before accepting the terminal `Unit` result.

Generic shape stages reuse the existing indexed stage rows. Batch derives a
list item, Zip derives both item fields, and Range replaces the item with Int.
Stage configuration follows its checked argument slots and source order.
Range configuration bindings remain visible only to that stage's bounds.
Byte-bounded batches use the existing `Argv` conversion requirement. A disabled
argv limit requires proof of the actual immutable false value before omitting
that requirement. Zip stream transport authenticates its actual side producer
against the same physical pipeline and source owner.

Generic Each and Tee stages reuse ordinary statement blocks. Their immutable
item slot belongs to one callback scope, and the body completes without a value
tail. Named callbacks retain their actual Unit or Result[Unit] return contract;
ordinary statement consumption propagates failures and preserves cleanup.
Typed named callbacks retain their canonical call substitutions even when the
return type is concrete. Concrete item arguments derive from the scoped
pipeline prefix and retain its source and writer proof obligations.

Arguments read from ordinary line loops use the existing iteration-binding proof.
Their item type comes from the actual text or byte source and registered `lines`
contract; source and writer proof obligations remain mandatory.

Generic comprehensions reuse the ordinary qualifier rows and iterable adaptation.
Every source must establish its actual item type before its immutable target
bindings enter a child lexical frame. Filters use the checked control-condition
role. Later qualifiers and the projection see those bindings; earlier sources
cannot read them. Source, filter, key, and value elaboration stays inside lazy
value blocks. Resource-bearing block results transfer through the existing
cleanup mechanism before iteration begins. Cold verification proves every
source and projection, checks propagated error families, and accepts `NonEmpty`
only for the canonical single-source unfiltered mapping.
A fresh list comprehension used as a generic argument derives its closed item
from the actual qualifier bindings and projection. The ordinary argument demand
then verifies the complete source, targets, filters, and projection; an expected
parameter type does not supply the comprehension type.
Guard-bound arguments derive their actual payload from the guard source and
target, including the error binding inside a terminating handler. The canonical
completion query proves that handler cannot continue before a ground payload is
published. Lexical binding, complete writer census, and ordinary argument proofs
remain mandatory.
When a native consumer needs an intrinsic string or path from a generalized
interpolation, the ground producer reuses that exact physical expression's
same-owner body proof. The body checks every actual child against its Display
requirement before producer verification; symbolic children need no invented
closed type. This reuse does not apply to other expressions or output types.
A typed callee retains an actual checked optional-to-callable projection before
following aliases to its original slot. Only a schema-free callable check whose
exact payload and nonnull source are independently proved supplies that callee
type; the call still requires the same complete callable signature identity.

List builders derive their item domain from actual members and list-valued
splices through the same lexical binding and iterator proof. A physical literal
without retained context keeps the existing literal-item argument role; the full
expression proof independently establishes any required nonempty cardinality.
Ordinary data contexts retain their distinct closed-list role. Neither a selected
parameter nor an unrelated slot type supplies a comprehension member's type.

Shorthand fields contribute their resolved binding identities to the same
body-read and capture census as explicit reads. Their checked constructor
context supplies elaboration types; physical slot proof independently
authenticates each read. Static record updates reuse the ordinary indexed
update row and its canonical nonempty/disjoint path checks. Generic field
projection borrows through checked records and materializes only the selected
leaf under the existing budget. Actual replacements must preserve that field's
guarantees; complete typed storage boundaries remain explicit executable checks.

Generic binary operations prove their actual operand domains before accepting
their result facts. Equality retains checked parameter relationships; ordering
uses the same scalar-domain rule as ordinary checking. Membership reuses the
canonical key or comparison contract, and set results require both operands to
preserve their element guarantees. Boolean right operands keep all elaboration
inside a lazy value block.

Indexing and slicing share the journaled sealed-operation lifecycle with
arithmetic. Their requirements retain the receiver, key where present, result,
and source operand form. Inputs determine the domain; an integer key or expected
result cannot choose a list instead of an integer-keyed map. Constant record and
module keys retain the actual selected name. Independently known open records
project required constant fields through the existing journaled row constraint;
a string key cannot establish a record domain. Slice sites prove their ordered
bounds as integers and authenticate which bounds were present.

A leading open-record spread and finite named or shorthand overrides retain a
`RecordOverride` requirement in the same sealed-operation lifecycle. The
requirement owns the receiver, ordered override names and types, result, and a
distinct output row remainder. The output remainder removes overridden labels
from the input remainder. Input rows may contain those labels. Cold verification
proves the actual spread and each ordered value, derives known output fields,
and checks the complete result when the input closes. Duplicate overrides retain
all value evaluations and use the last value's type. Shorthand lowering uses each
source override's type rather than the final record field type. Existing record
rows execute the construction without a new opcode or runtime solver.

A closed record literal's static type is a lower bound for each spread operand,
so a field written before a spread survives only when the operand's checked
record type names it or a later entry writes it again. The ground record
writers, the derived record type and the generic record shape proof reject a
field that precedes a spread without that evidence, whatever claimed type the
IR carries for the result.

The indexed `Index` operand distinguishes an ordinary expression from a nonzero
negative-literal distance. Cold verification authenticates that form against the
owned requirement and actual producer contracts. A generic negative literal
uses the existing invocation substitution to select list-from-end access or a
negative map key before the receiver value is read. Binding-dependent sites and
their ancestors use scheduled execution, preserving the active substitution on
both evaluator routes. At body closure, a registered source operation with a
resolved List receiver publishes its owned negative-literal distance for ordinary
lowering. A closed Map keeps its ordinary negative key. Computed
negative indices retain ordinary evaluation; there is no runtime overload
search or value-tag selection of literal meaning.
The index row retains separate operation and key spans. UInt validation reports
the key span; lookup failures retain the operation span.

Unsigned map keys use the canonical UInt validator and existing lexical
propagation flow. At erased function returns, the authenticated substituted
outer envelope determines whether an uncaught key failure is fatal at a plain
pure boundary or can remain Result data, matching grounded returns without
inspecting payload values. Local capture can handle the failure. Caller capture
cannot waive a plain pure callee's boundary. Other propagated failures, including
upstream stream failures, retain their own propagation rules.
The cold verifier relates the original Int key to its lowered UInt validation
and checks the conditional error contribution against the callable's own return
boundary. A retained method family consumes its checked key directly and uses
the selected receiver to determine whether the check applies. Caller-side
capture cannot replace that callee contract; an already-UInt key has no
validation contribution.

`MapKey` retains the receiver and key relationship independently of a method's
result or a literal's payload. Canonical argument binding identifies the key;
named arguments use their value expression, and named spreads retain their
record expression as the source owner while verification checks the projected
key producer. Pending method selection retains the lexical error boundary until
the selected Map operation determines whether validation contributes an error.
An unrelated method does not create a proc-completion contribution. Capture
reconciliation validates both source owners before comparing fresh equivalent
requirements, and failed comparisons roll back their constraints and watchers.

The focused ordinary/generic UInt-key parity control observes the same outcomes
on both evaluator routes:

| Map item type | Valid `Int` key holding the payload | Negative `Int` key |
| --- | --- | --- |
| `Str` | original string | fatal Schema failure |
| `Result[Int, Error]` | original error payload | Schema error as Result data |
| `Result[Int, Str]` | rejected for an `Int` key | rejected for an `Int` key |
| `Result[Int, Str]?` | rejected for an `Int` key | rejected for an `Int` key |

The last two rows are rejected because any `Int` key can fail UInt validation,
and a Schema error cannot satisfy the declared `Str` error payload. A separately
validated `UInt` key preserves a stored `Result[Int, Str]` error as data.

Pending registered methods constrain their result cell when every viable
candidate has the same closed concrete return type. Receiver selection remains
pending, and no selected call evidence is published until a unique operation
is established.

Finite registered method families retain their receiver, source-ordered
arguments, parameter slots and result in the checked scheme. Each physical
method site identifies its owned requirement; call evidence either selects a
canonical registry member or forwards a caller-owned requirement. Path parent
and normalization retain a separate result binder, solved from the selected
signature after the actual receiver is known. Method dependencies share the
journaled application fixed point and the binder-evidence reachability graph;
consumer expectations do not supply actual result types. An authored Path
return can accept a direct method result binder only when every canonical
member returns Path or RelPath. The same-owner header and returned producer
remain independently verified, including a Proc's Result success payload.
A pending method
result passed to a known formal retains its exact assignability edge until
invocation evidence discharges it. Cold
verification maps source arguments through those slots to the actual physical
operands. Execution replays the selected identity using the existing invocation
substitution and host operation path. It performs no runtime type solving or
value-based overload selection. Lowering evaluates arguments in written order
before arranging their temporary reads in parameter order.

Checked native `Path` host methods lower to `ModuleCall` with the receiver in
the first argument slot. The selected registry method must match the source
name, checked receiver, ordered operands, and result. The executable operation
catalog and canonical native contracts authenticate that physical ABI. Ordinary
method rows forward only when every registered overload shares one executable
native operation and host contract. The native argument handlers preserve the
checked operand layout and defaults. Pure Path transforms retain method rows.
Path line streams keep the existing reader, resource registration, and
cancellation path.

Nullable scheme types use the ordinary boxed physical representation while
retaining their explicit Optional contract and parameter validation. Guarded
postfix lowering evaluates the receiver once and places operand elaboration in
the present arm. The verifier derives null exclusion from actual preceding
patterns and permits a proved payload read to retain a checked Optional type.
Selected native signatures determine the present operation's result before
nullable lifting; an already nullable result keeps its existing envelope.
Result guards prove the success producer and its error relation to the owning
Result boundary independently. Unsigned key requirements retain their existing
checked propagation path.

Branch checking keeps a provisional candidate separate from a required
context. Null supplies no contextual type to the opposite producer; the
checked branch types determine the nullable envelope. The null-envelope rule
is shared with return-shape joining without sharing recursive container or
error joins. Checked value-producing statement tails retain their joined type
in the same generalized tail facts as binding reads. Preparation uses that
type and independently verifies every actual arm. Closed nullable returns
serialize as ground types; unresolved nullable scheme returns use the existing
erased return boundary so a Result payload stays data without runtime type
inspection.
Generic lowering and cold verification share `T` and `null` assignability to
`Optional[T]` with the payload's exact binder identity.

`execution::evaluator::checked_body_contracts` consumes one check, captures its
semantic selections, and prepares the program once without running initialization.
It extracts actual validation rows and parameter and return gates from the verified
program. The opaque result retains checks, schemas, source-role keys, multiplicity,
and their symbol owner, without retaining the AST or prepared program. Comparison
uses the canonical callable instance relation for interface gates; local, creation,
assignment, requirement, and default checks remain exact. Prepared schemas compare
structurally, including conversion order, nominal names, wire mappings, and error
names. Preparation failures retain their original diagnostic.

Inferred return schemas come from checked constructor, requirement, callable,
and immutable binding provenance. Scoped bindings retain contextual schema
expectations separately from the schema proven by their initializer. Checked
expression and tail origins are rebuilt in probes, then carried with the
existing return candidates. Completing branches and early returns must agree
on schema identity; equal record shapes do not supply that identity. The
ordinary proc return envelope places a plain constructor's schema under
Success. Mutable reads without an authenticated origin do not establish a
return schema.

The checker publishes successful binary selections at their executable source
identities. Constant preparation publishes its own successful fold domains,
including the raw result before a storage annotation applies. Body comparison consumes these facts without
folding or resolving operations. It compares operation identity and all operand
and result domains, specializing with the same retained callable-instance
evidence used for the interface. Unchanged schemes use the existing bound-type
equivalence anchored to their declaration signatures. Missing or unmapped
published selections fail capture.

Private embedded-module bridges carry their native callable contract in the
stdlib catalog. Prepared bridge declarations must match that contract and remain
inside their declared module. The decoder derives bridge results from this
trusted host contract. Public native overloads use registry contracts, including
argument types when one operation serves overloads with different results.
Prepared CLI descriptor plans supply the shape the same executable plan returns.
Repeated calls share the plan's derived values and full-result shapes, retaining
that shape's symbol owner for later materialization. Open typed callable parameters retain their declared contract; their argument and
result proofs do not require a caller to supply a concrete function identity.

Closed Result constructor contracts use the existing ground producer proof for
payloads, including contextual collections and lexical writers. Verification
derives producer demand from selected operations, constructor facts, and mutable
storage reads. Its owner indexes and loop analysis share that transient demand.
Context proofs preserve body values, completing tail-less Unit bodies, and
return transfers; noncompleting blocks do not acquire a Unit result. Process
capture proofs share the checker's RunKind result shapes;
a pipeline takes its capture shape from the head segment.

The same bounded producer census authenticates control predicates even when a
body has no generic calls or Result constructors. Source roles distinguish
Bool-or-Status control from strict Bool guards; scalar Bool slots independently
prove their truth-converting storage. Membership shares the checker’s operand
contract: list and set membership compare values, while map keys retain their
checked domains. Scalar literal evidence borrows pooled text and bytes instead
of allocating copies during verification. Scalar producer slots project their
canonical lexical binding; native result projection uses argument shape only
when all compatible signatures agree, while supplied operands are verified
independently.

Quantified destructuring and loop targets use the same projected-target visitor
as ground declarations. Verification proves the source before publishing every
binding with its actual field type and declaration mutability. Loop bindings
live in a child lexical frame. The iterable's actual item type determines those
bindings, including the success payload of one Result envelope. Result iterable
adaptation uses the ordinary lowering decision, while stream error provenance
uses the existing bounded producer walk and the enclosing checked result
contract. All source producers and loop bodies remain mandatory proof roots.

Explicit discard bindings consume values without propagating Result errors.
Static storage annotations use checked-value validation; a failed annotation is
a fatal type error. Explicit schema requirements retain their Result transport.
Module storage checks include the selected callable export contracts.

A constant-key `get` of a declared module callable preserves the callable
signature in both the Result operand and the propagated value. A constant index
retains the same signature. Cold verification checks each physical key against
that receiver's declared export signature.
Runtime module validation checks callable signatures for open and exact
contracts alike; exactness additionally restricts the module's extra exports.

Monomorphic driver and capture reads use one storage proof per binding and
contract. Typed mutable callees use this authenticated storage contract without
requiring one immutable function identity. The proof anchors the contract in the defining writer, then checks replacement and
partial writers across driver steps and functions. Destructuring projects the
binding's contract from the actual source and target. Driver aliases and unused
destructuring outputs authenticate their defining binding identities even without
optional producer contexts. Optional aggregate payloads retain every
field and element proof; their raw shape cannot establish a validated domain.
Direct slot/null comparisons establish an immutable pattern read in an active
`if` branch or `while` body, or after a matching `if` branch that cannot complete,
only when the exact regional binding has no writers. Null exclusion preserves
the payload's unsigned and validated domains. Closed record presence proofs retain
opaque fields at their exact Any type while proving typed fields independently;
a null guard cannot refine an opaque field into a typed domain. Typed optional
carriers use the
exact read site's active branch, short-circuit prefix, and preceding terminating
branch while retaining the original broad storage contract and every writer
proof. Completed structural ownership and return analysis populate the owner census
before callable fact validation. Both that validation and the producer proof borrow
its same charged ordered-prefix query. Completed lexical binding queries belong to
that transient census and retain the executable owner, physical read, and slot.
Census and producer proofs reuse successful exact-site binding identities while
writer enumeration and presence refinements keep their independent proofs. Each
query and retained identity remains charged to the unchanged work bound.
Physical optional carriers require the
presence proof even when their checked-expression facts are absent. Completed
presence evidence belongs to one physical gate in that owner. Reuse rechecks the
schema, source child, type identity, and exact optional payload; failed queries
never supply evidence. Source, storage, and callee proofs remain independent.
Checker null-comparison facts distinguish known replacement types from symbolic
non-null source variables. Symbolic facts retain their binding identity, path,
mutation revision, source read, and comparison through Boolean proof composition.
They establish a private guard-local view without choosing an Optional input.
Callable requirements partition every symbolic type, row, and effect parameter
between the root and one guard scope. A scope can reference the root and its
ancestors; sibling and forward references are invalid. Body facts retain that
lexical scope. Existing root binding and unused-parameter checks remain total.
The wrapper worklist and transaction journal also own guarded read relationships.
A closed source selects its identity type, its exact Optional payload, or Null
absence. Only live scopes allocate local requirement arguments. Null carries no
local payload, row, or effect arguments, and unresolved sources remain pending.
Reads of other ancestor bindings use local identity relationships; sharing a type
variable never transfers another value's non-null proof.
Full retains one callable-local binder census with disjoint root and guard ranges.
Type-graph verification records each node's deepest required guard, so cached
nodes cannot escape through root or sibling references. Existing body fact rows
record guard membership. Cold guard metadata identifies the physical source,
comparison, and identity reads. Each live call packet owns only its local dense
arguments and refers to its authenticated ancestor packet. Null supplies no
local arguments. Root argument evidence remains independently total.
A value-producing conditional with one exact null-comparison branch can retain a
parent-owned output relation. Its live result belongs to the guard; its absent
result and computed output belong to the parent. Actual non-null sources select
the live type, Null selects only the absent type, and Optional sources use the
same canonical branch join as ordinary inference. Compound conditions keep their
ordinary join. Full authenticates the exact comparison leaf, physical branch
producers, and selected prepared output before adding computed binder evidence.
Synthetic branch blocks retain their actual tail's guard membership and undergo
the same independent dominance proof. These value relations do not replace proc
completion or error contribution relationships.
Prepared packets retain the callable identity as well as their guard identity.
Runtime consumers select the verified local packet from the physical instruction's
guard membership; they do not infer bindings during execution. Actual closed
record arguments containing Null use the same owned open-row input protocol as
opaque record data, so a Null field fixes its source without inventing a payload.
Unrelated row owners and recovery values retain ordinary rejection. Closed record input
evidence preserves opaque fields in row data and proves every required typed field
independently. Static row binding still rejects opaque substitution domains.
Every member scheme of a recursive component lists the component's guards in one
order. A member's own rows carry its body sites; a peer's rows carry none, and no
body fact, output, read or local guard call can name them. A recursive call binds
each root slot to the caller's slot of the same index. Full accepts that binding
for a self call only under the identity substitution, and for another target only
when both guard tables have one shape and each callee row, under the call
substitution extended by position to guard-local binders, equals the caller row:
source, view, reads, output, effects, local binder domains, and local requirements
without guard calls. A self call also binds each forwarded guard call slot to the
caller's slot; a peer call cannot forward a guard call. Runtime moves the
enclosing packets into the callee's namespace after rechecking each actual source
classification, and a self call reuses its forwarded guard call packets after
rechecking their origin, parent and classification.
Callable contract comparison preserves each guard's source, view, local domains,
and nested requirements under a separate ancestor-visible binder map. Physical
source positions do not determine contract equivalence. A target correspondence
that carries only root binders rejects distinct guarded packs.
Generic calls retain residual guarded requirements under a distinct call ordinal.
Each residual identifies the actual call or materialization, its checked callee,
and that callee's physical guard or residual call. It reuses the same call's root
substitution; callee-local binders never enter the caller's binder census. Cold
verification follows this bounded chain to classify the actual source and prove
the complete live pack or exact Null absence. Prepared residual packets retain
the caller, lexical scope, call ordinal, and physical source alongside the final
callee and guard. Forwarding checks both origins before transferring a packet.
A call whose root substitution is not closed forwards every guard binding,
whether its source is pending, live, or Null; only a closed root admits a
concrete live pack or Null.
Computed result evidence follows the same authenticated residual call chain.
After the final guard's output and local bindings pass validation, its required
binders are projected backward through those exact call type and row arguments.
Each hop retains its callable namespace. Only the original callable and lexical
scope can consume the resulting evidence; matching numeric binder IDs or closed
types do not permit transfer to another owner. Runtime preparation retains the
existing checked packets and performs no evidence inference.
Pending source relationships rediscover canonical type, row, and effect watchers
through the existing wrapper journal after aliases resolve.
Guarded effect contributions retain an actual local aggregate and a parent-owned
outward effect parameter. Capture masks apply before aggregation. Nested outputs
belong to their parent pack. Known checked calls contribute their actual contract
without a duplicate declaration edge. Guarded pending calls read their actual
target summary and original instantiation through the existing file inference
fixed point. A probe without that summary retains its conservative declaration
edge. Once the actual summary is available, the guard owns its contribution.
A probe never publishes both contributions. The existing effect journal equates a live output
with its instantiated local aggregate. Exact Null absence equates only the
inherited output with empty effects and allocates no local or descendant pack.
Written effect clauses remain upper bounds on the outward contribution and on
the original invocation. Cold proof checks each physical operation against its
local aggregate, follows ancestor outputs to the root promise, and authenticates
live or absent prepared contributions independently. Caller arguments and callee
defaults retain their own execution scopes.
Call generalization selects its lexical requirement pack from the checker's
existing guarded-node ledger. It admits only root, ancestor, and own binders and
restores the root view after each call. Identity reads wait for their actual
sources before projecting into live packs, so a local view cannot borrow an
unresolved caller variable's authority. Full composes ancestor read proofs in
order. Each recorded identity marker normalizes to its exact raw ANF initializer;
an identity used as a later null-test source must name that physical source.
Scope membership proves that the positive condition dominates execution. Every
payload refinement independently proves the actual binding, path, prefix, and
writers. Positive initializer and scope-condition queries belong to the immutable
owner census and retain the physical read or condition, protected binding, exact
field path, and predicate outcome. Reuse never supplies later payload preservation.
Prefix checks include nested condition writes and calls that can mutate
shared captured storage. Immediate shared reads, pure calls, and independent local
copies retain their checked behavior. Capture mutability must agree with the
binding's canonical defining driver payload.
Immutable record destructuring copies prove each field's presence at the source
read before retaining its payload type. Later source writes do not change the copy.
Snapshot reads retain condition and loop evidence while omitting mutation scans
only when the binding has no shared storage or applicable writers.
Every destructuring source and guard envelope is proved, including targets that
bind no values. An optional guard refines the original binding only in
its successful continuation. Its evaluated source, value-block tail, and immutable
temporary initializers prove the same visible binding; the handler retains the
original scope. A mutable local also qualifies when the existing owner and
lexical writer census proves its declaration is its only writer and it has no
shared storage. Captures and written locals receive no snapshot refinement.
This refinement does not change mutable storage contracts.
Generalized record reads in an optional-binding conditional prove every removed
optional field through the same owner, lexical binding, and guard-prefix authority
as ordinary record reads. The physical null-rejecting match and its evaluated
value-block tail identify the guarded field; immutable temporary aliases retain
their exact lexical writer. Closed generic header records supply their actual
type only for the same owner and binding-path prefix. Optional payloads must
match exactly, and all nonoptional fields retain their original types. Mutable
sources retain the ordinary write and capture checks between the condition and
the read. A temporary alias of a mutable source also proves that the source
path is preserved between its initializer and the condition read within the
same statement block; aliases across blocks require a protected snapshot.
The complete condition body still executes and is verified.
Optional guard continuations use that same guard ledger with a distinct presence
role. The actual guard must unwrap an optional and its failure handler must not
complete. The evaluated source and successful continuation preserve the same
binding path; handler reads keep their original scope. Result guards and Boolean
type tests gain no optional-presence authority from this role.
Fresh list and map arguments receive context only from selected
call parameters or physical checked-record fields. Their binding carriers retain
exact owner, source, pattern, and slot identities. Every proposing use must agree
on one concrete source contract. Stored collection contracts remain invariant.
Fresh `NonEmpty` list literals prove a written element or an independently proved
`NonEmpty` splice. Every element and splice retains its item contract proof.
A validated comprehension retains its source validation only through the canonical
single-`for`, unfiltered mapping rule. The actual iterable, target, and body retain
their producer proofs.
Conditional producers derive their contract from independently typed completing
arms, then prove every condition and arm under that contract.
Actual null arms can lift an independently derived concrete arm to an optional
contract. Actual record arms can share an erased record contract while retaining
every field proof. Checked destinations cannot supply either contract.
Initializer-anchored scalar and self-slice storage proves every replacement writer
under the original initializer contract. A null initializer supplies no such anchor.
Direct error propagation from a physical `Err` proves its error payload and cause
without inventing a success contract. Every direct transfer has a mandatory
producer proof, including transfers with no completing return. Uncaught transfers
must fit the function's declared error boundary.
Mutable capture headers require exact equality with the independently derived
storage declaration. Ordinary reads retain their compatibility relation. The
same storage obligation cache distinguishes both relations, and every writer
preserves the declaration type. Producers refresh their identity-bound captures
before every pull and before cleanup of a started body. Unstarted cancellation
drops the frame without executing defaults, body, or defers.

Presence queries retain the exact binding and field path through ordered guards.
They check later fallthrough conditions, completing branches, intervening writes,
and earlier expression operands in execution order. Immutable snapshot aliases
can name an actual null predicate without authorizing shared mutable roots.
Composite predicates retain that snapshot authority. Mutable paths require the
same ordered preservation checks inside each condition.
Completed positive predicates belong to one owner, block, guard branch, binding,
path, and outcome. Reuse retains guard selection, source, writer, and payload proofs.

Every physical record entry retains its producer proof, including overwritten
fields and spreads. Checked storage proves the actual input through intermediate
wrappers before applying runtime validation. Matching record fields can defer
nonnominal predicates to that gate without changing stored collection variance.
Typed callable signatures and nominal payloads retain independent producer proof.
The exact optional-payload carrier preserves the original optional producer for
those incomplete runtime checks. Closed storage-backed parameter and field reads
retain the stored declaration type when flow checking removes only optional
layers. Closed record reads containing typed callables retain their stored
optional type. Ordinary record reads retain their presence carriers. Field
projection proves that an optional receiver is non-null before reading its payload.
A value consumer that needs a stronger record proves each removed optional layer
at the actual binding path, including intervening writes.
Other exact optional-payload reads retain their checked gate, including callable,
nominal, and validated payloads.
Checked expression facts and producer contexts use the same physical read contract.
Guard proofs authenticate each carrier's original binding and field path. Matching fresh collection and comprehension
inputs retain all element, spread, iterable, filter, and body proofs under the
actual checked gate. Every comprehension target proves its record nodes and
selected fields from the actual iterable item, including empty and unused targets.
A comprehension can derive an unannotated local list from its lexical empty-list
declaration and complete append-writer census. Every nonempty append must
independently produce the same closed list type. The proof charges traversal of
that source type and retains every writer obligation. The loop variable uses the
actual qualifier target and source item. Checked slot facts do not establish that
relationship; a present slot-type row for any target slot, read or not, must be a
contract the type projected from the actual iterable item satisfies, and an absent
row makes no claim.
A field read that is a comprehension output needs a contract derived from its
actual receiver unless the comprehension is the direct operand of a ground checked
value for exactly its own contract; a dynamic receiver supplies neither. The
verifier does not authenticate which of several bindings with the same type a read
names, or which of several iterables with the same item type is iterated: that IR
is the IR of another well-typed program. A fresh list receiver can obtain a set
element contract only when the selected registered method returns exactly the
gate's set contract.
Stored collection contracts and nominal validation remain independent.
Generic shared-state restrictions remain separate.
Checked storage authenticates a generated collect accumulator through its fresh
scoped empty-list initializer, inner value block, and matching final slot read.
Every writer must append an independently proved list inside that block; empty
outputs use the vacuous empty-list rule. Runtime predicates remain at the checked
gate, and the inner body's return and effect proofs remain mandatory.
Generalized collect expressions use that same accumulator and lexical writer
contract. The checker retains the nearest collect target across ordinary blocks
and resets it at callable boundaries. A no-result `CollectItem` predicate
checks each inferred single-item substitution; delegated yields retain their
invariant list relationship. Cold verification authenticates the physical
accumulator, writers, items, and owners, including any present predicate. A
single-item yield and delegation of a singleton list can have identical physical
rows, so those rows do not independently certify which source form produced them.
A contextual unsigned collector retains the actual raw writer type until its
whole-list guard runs after inner cleanup. Generic proof requests drain through
the same fresh accumulator proof as ordinary checked storage, including for an
uncalled owner without captures; ordinary unsigned producer demand is unchanged.

The producer census collects pattern and pipeline instructions during its
mandatory instruction scan. Later scope registration visits those candidates
under the same work bound.
Owners without callback or unreachable roots can collect writers and returns from
the complete physical statement index. The index must match the independently
counted statements, with finished ownership, valid ranges, and unique positions.
Other owners retain the full flow traversal. Writer census lookup reuses a completed inherited binding
for an owner-local block and slot only after checking region overrides and earlier
local declarations at the actual writer. Read and presence queries retain their
lexical lookup. The owned operand walk retains each instruction's enclosing
statement, and the charged census copies that metadata beside its parent links.
Owners without expression-region bindings can skip expression-only ancestry.
Owners with region bindings retain the physical parent walk. Exact slot overrides
and ordered declaration lookup still establish visibility. This evidence contains
no type or refinement.

Generic body facts distinguish typed expressions from nonmaterial constructor producers.
Empty lists, empty maps, and closed record wrappers retain their actual physical
instructions and ordered field writers. The cold verifier reconstructs their
producer shapes; an unresolved empty payload must be discarded or overwritten
before the shape reaches typed storage, a call, projection, or return. Constructor
facts carry no semantic type or scheme binder.
A separate `NoCompletion` body fact carries neither a type payload nor a scheme
binder. Completion-only expressions remain outside ordinary value lookup and
require independent physical completion proof before acceptance. Their ownership
and producer demand remain explicit in the existing body-fact framework.
The collector records the role only from canonical whole-expression completion
analysis. Lowering preserves actual callback returns and lowers an initializer
that cannot complete as an existing discard binding when no named read depends
on it. An authored named storage contract remains a real declaration; completion
proof must finish before its declared binding is published to later unreachable
reads. No type is invented for the initializer. The verifier rechecks physical pipeline demand and callback
completion, then verifies every input, stage, callback, return, and effect while
omitting only the nonexistent result-type obligation. The same actual-owner
completion role settles implicit-discard classification without bypassing the
remaining effect checks. Cardinality queries can
borrow the same lexical producer prefix to follow a visible single-writer value
initializer through ANF temporaries. Header and captured storage do not supply
initializer evidence, and cycles retain unknown cardinality. Source cardinality
uses the existing lexical resolver's exact read binding to follow same-callable
immutable local initializers and aliases at their original expression sites.
Shadowed names retain distinct bindings; mutable, header, and captured sources
supply no initializer relationship. Ground callables retain concrete expression
facts even when completion analysis proves that no result is produced. A callback that cannot
complete does not by itself make the entire pipeline noncompleting: a possibly
empty input followed by `count` retains its ordinary `Int` result. Required
callback demand is necessary for the whole-pipeline completion claim, not for
that independent terminal result.

A ground returned value block may carry a coarse `Result` summary without a
success value. Its consumer omits the success comparison only after proving that
the actual physical block cannot complete normally and that its actual error
component fits the required error contract. The existing structural body, return,
error, effect, and resource obligations still run. A normally completing captured
`Err` does not obtain this permission merely from an unconstrained success summary.

Guard queries borrow the exact owner census and visit
only relevant ordered prefix subtrees. Pattern and target write membership streams
through the same borrowed visitors as write collection, charging before allocation
and stopping once an overlapping writer is established. Selected native arguments,
record entries, and match subjects can carry an owned, single-use declared-type
fact into their existing proof obligation. The fact
must match the exact owner and instruction. Contextual hints cannot supply it,
and consuming the fact retains all child, shape, storage, and effect proofs.
Actual parameter derivation can retain its resolved binding in the same fact.
Consumption checks the physical slot before reusing that binding for the original
all-writer proof. Checked-type facts cannot supply this binding witness.

Quantified proc effects must be finite and include each selected callee's
checked effect contract. `FullVerifier` derives ground owner requirements from
physical operations and selected native contracts. Operations with different
overload effects require proof of their actual operands. For dynamic calls through
module fields, `FullVerifier` proves arguments, results, and effects against the
actual module's required export contract. Unknown callee contracts
cannot satisfy finite effect bounds. Callable kind must match the prepared entry
and return boundary. Pure body restrictions remain independent of capability
sets, and captured errors remove only the Error requirement within their actual
runtime boundary.

`CallableType.effects` uses the opaque `CallableEffects` contract. Unknown,
known empty, and symbolic effects remain distinct. Concrete projection rejects
unresolved symbolic terms. Effect expressions retain raw capability identity,
including `io`, while permission and exclusion checks share one implication
relation. `TypeConstraints` owns effect cells, predicates, dependency queues,
and callable-application requirements. Their fresh identities, bindings, levels,
watchers, and queue changes use the same rollback journal as type and row cells.
Application requirements refer to the actual callable type variable and use
the canonical argument binder, preserving authored labels, defaults, and rest
layout through aliases and returned values.
`CallableScheme` owns the bound effect scope and application requirements.
An already-rejected callable application retains its source effect diagnostic
when that same invocation prevents its owner's effect scope from publishing.
The invalid file publishes diagnostics only, with no partial signature or facts;
independent diagnostics and unrelated scope failures remain distinct.
Generalization includes obligation-only result binders before freezing the body
scope. Instantiation allocates one type, row, and effect substitution and retains
the selected argument layouts. An unresolved nested invocation instead retains
a reference to its actual caller-owned application requirement. Ground invocation
evidence still requires a selected layout. Physical verification must compare the
substituted application relationship against that caller requirement independently
of constructor range checks. Declaration-owned requirements remain distinct
from nongeneralizing invocations. Strict `process.command_argv` word requirements
use the same conversion requirements for inference, substitution, and cold body
proof; argv retains an invariant list item binder. Environment overlay entries
use the distinct `Env` conversion, with the same scalar and exact `List[Path]`
domain as concrete environment values. Its bit occupies the existing conversion
set and uses the same journal, generalization and call substitution. The Full
scope consumer proves every owned record field or string-keyed map value against
that conversion; the ordinary expression proof independently authenticates the
actual keys, values and binders. Other context-scope inputs retain their closed
type checks. Nested committed transactions
and speculative trials share the same journal, including fresh scope ownership
and panic rollback.
Direct source applications retain one declaration-and-expression identity across
constraint probes. Instantiated requirements remain separate activations.
A deferred Proc return envelope refers to an explicit application identity and
uses the existing ground Result/error join policy; type-cell equality alone
cannot establish application-result provenance.

Stream return origins specialize a selected callback through its actual
application identity and settled argument layout. Unique formal type identities
locate the supplied argument origins; known callable origins select the target
summary and preserve its exact projections. Equal callable signatures do not
identify a target. Imported normalized application ordinals remain independent
of local pending declarations. Explicitly typed arguments retain their original
expression origins; imported bare formal arguments use the exact resolved
binding and declaring body. Ambiguous or foreign identities fail closed. A
checker-local derived source index shares immutable maps across probes and is
invalidated when resolved bindings change. Mixed or unsupported origins retain
their unresolved relationship. Settled rest layouts prefix individual item
origins once and retain the element projection of spliced lists. Bare splice
arguments use their exact AST operand binding. Omitted arguments use the exact
selected target's checked default origins; missing or unresolved default
relationships leave the application unresolved. Default evaluation stays in its
existing runtime position.

Checked declaration effects use `CheckedEffects` and `CheckedEffectScope`.
`FunctionEffectFact.effective`, `FunctionEffectFact.required`, and the callable
effect projection retain these contracts. Concrete projection returns an unknown
contract separately from a finite set and rejects unresolved bound expressions.
Bound effect ordinals belong to one declaring callable. Graph edges substitute
the actual call's effect arguments before joining contributions from another
owner. Defaults belong to their declaring callable through the actual parameter
expression spans. A semantic body comparison uses the same retained callable
instance as its header comparison. Raw effect-term equality proves only equality
within one owner scope.

A defaulted parameter of a ground callable keeps its actual signature as an
argument producer contract. The canonical default flag and lexical header role
select this proof; the same producer proof checks every incoming argument,
default initializer and subsequent writer before accepting the parameter read.

A ground invocation validates its complete immutable binder substitution once
for its argument group. A private validated token reuses the canonical bound-type
instantiator for each argument; conversion, MapKey and iteration checks still
cover every binder, including binders absent from that argument's type. Every
argument retains its independent physical producer and binder evidence checks.
The shared materialization budget also bounds each instantiated argument type.

`src/frontend_stats.rs` defines frontend inference-work metrics. The counters are
active in measurement and test mode and do not measure CPU time or allocations.

Pending recursive invocation permissions constrain the actual shared effect
cells in their declaration's inference scope before generalization. An invocation
rejected during argument checking retains its owned permission check without
publishing a call instantiation, return flow, or Stream flow. Deferred validation
does not repeat a permission check that already reported its failure.

Indexed schemes retain owned effect binders, expressions, predicates, and call
arguments alongside their type and row substitutions. Preparation authenticates
one scope per scheme and reuses it for physical effect and producer verification.
Concrete projection distinguishes unknown contracts from unresolved expressions;
scoped substitution and retained predicates prove symbolic permission checks.
Capture removes only outward Error inside its actual lexical boundary.

Stored generic callable values retain a finite set of actual function targets
and one complete checked contract. Relationship identities belong to their
semantic table. Full IR maps each target's type, row and effect binders to the
canonical contract and authenticates the physical producer's target set.
Each map preserves separate Root, owned Guard and residual callee namespaces,
including every unused binder and each guard's parent and local result roles.
Equivalent contracts can come from different physical definitions. Preparation
rebuilds their packets with the selected definition's actual parent, guard and
call-site origins; canonical source instructions never become target evidence.
Aggregate storage retains an owned conversion plan with source and destination
contracts. Cold proof validates actual structural paths, callable relationships,
substitutions and complete evidence ownership. Scoped field producers reuse
the completed body proof without grounding opaque sibling fields. Unchanged
subtrees remain shared; conversion visits only affected branches. Checks that
need invocation bindings use scheduled execution on both evaluator routes.
Body facts use cold-validated instruction/kind order for bounded lookup.
Scoped membership requirements retain both actual operand contracts. Cold
verification binds each physical membership to its own selected key check and
operation ordinal, then proves its operands independently. The check occupies
extra payload without growing hot function or parameter rows. Execution reads
only the outer container domain and map key from the same immutable invocation
bindings; it does not clone unrelated record fields. Unsigned keys use the
ordinary Require/Try path after computing the needle and before evaluating the
container. Shared key-validation requirements preserve conditional Error across
Index and Membership captures, forwarding and Proc completion.
Invocation and value materialization retain distinct checked evidence, including
when a factory expression needs both at the same source span. Both execution
routes use the same checked materialization operation. Dynamic value calls have
their own effect authority; direct calls retain their physical target checks.
Imported signatures retain their immutable relationship snapshot. Each checker
rebases imported handles into its own table, and final module publication maps
all checked outputs into one fresh owner. Type, scheme, schema, invocation and
value evidence move together. Cached source snapshots keep their original identities.
Retained-byte accounting includes the relationship pool and counts shared
allocations once within that pool.

Prepared applications retain their actual callee, ordered argument domains,
result, kind, effects, argument layout, and Proc return relationships. A selected
layout can still have pending argument constraints. The solver revisits those
constraints after type or row changes and resolves composite actual arguments
before constraining them. Publication forwards pending relationships through
the caller's existing requirement ordinal. Settled applications retain selected
layouts and must match the actual callable contract. A forwarded application
must match the caller-owned requirement under the same substitution, including
its ordinal and all domains. Argument producers establish binder evidence first.
For a structural callable, an independently supported actual argument can also
establish its matching parameter binders through the canonical argument layout.
The existing argument-evidence rules exclude Null, Any and missing defaults
when they do not establish a payload type.
An application can then establish result binders only after its callee and input
binders are established; cyclic requirements cannot establish themselves.
Fresh empty collection arguments receive a transient closed-domain obligation
from that proof. The existing producer verifier checks the exact physical call
operand, literal family, aliases, and writers before accepting the program.
Capture bodies use ordinary lazy block lowering and independently verify actual
success and error producers after frontend disposal.
Named callable values materialized inside generic bodies retain their actual
target and expression type. Quantified targets require their owned fresh value
instantiation and complete substituted contract. A ground target instead proves
its exact kind and signature against its selected declaration; it has no invented
instantiation. Inferred immutable local aliases use the same materialization
authority. Pipeline descriptors retain the actual callable value and environment,
using a scheme value call or a checked ground signature as appropriate. Their
synthetic invocation evidence remains separate from the source value selection.
Ground and driver Capture/Retry instructions retain required checked Result
contracts, including explicit Any payloads. Scheme instructions use their owned
body facts and prepared substitution. Cold verification joins the actual error
contributions; an empty contribution set does not constrain a declared phantom
error type. Execution normalizes propagated payloads only when the checked outer
error type is Error, preserving nested Result data and existing error identity.

Finite wrapper requirements retain guarded fields, fallbacks, handlers,
captures and propagation consumers. A propagation consumer retains the actual
whole Result source and the authored whole return contract. Its worklist defers
unresolved sources without constraining their error type from the return bound.
Each call checks the actual error against that bound. Cold proof authenticates
the physical `?` child, its success projection and its owner's authored return.
Calls select a checked Optional or Result mode, or forward the exact
caller-owned requirement; execution obtains that mode from the existing type
substitution. Cold proof authenticates actual physical operands and ordered
capture contributions. Dynamic projected binders require evidence from their
exact source projection. Closed fallback envelopes use their actual source
type without a generalized wrapper requirement; Optional fallbacks match null
without unwrapping a Result payload, and Result fallbacks project one layer.
Result constructor arguments derive their selected
payload from actual producers, using owned context only for the absent branch;
the ordinary producer proof also checks aliases and causes. Constructor
recursion observes the existing argument-depth bound before descending.

Generalized bodies retain their actual callable kind for cleanup permission.
An unresolved propagation operand acquires a Result shape through the existing
transactional constraint solver, with fresh children at the operand's level.
The checker, application solver and cold verifier share the inferred Proc
envelope rule: nonempty propagated errors determine the error type; an empty
set retains the default Error. Execution uses the prepared error substitution.
Proc cleanup uses the ordinary deferred-action rows and failure policy; inferred
return envelopes include errors from actual statement and cleanup propagation.
Generic assertions retain lazy message operands. Cold proof checks their Boolean
condition and optional Str message; the separate effect pass requires Error.
Checked `error.fail` calls lower to the existing failure constructor, whose
message producer and Result[Unit, Error] contract are independently verified.
A quantified Proc with an explicit plain or Any return can propagate through
its checked direct Error permission. Cold proof binds that boundary to the
actual owner and scheme, and independently proves the Result operand. Other
callback effect terms retain their separate permission checks. Captured direct
generic calls use the instruction's checked invocation substitution to classify
error flow; Ground calls retain their verified signature authority, including
embedded script calls without an auxiliary target row.
A terminal Proc command completes with Unit through the ordinary Result envelope.
A Guard handler must diverge before success bindings become visible. The body and producer verifiers preserve these same
regions. Argument queries sample actual checked guards and closed conditional
arms; incomplete runtime guards still require independent proof of their inputs.
A closed List type from an actual arm can supply another arm's missing producer
context, including erased record items. The producer proof still authenticates
every arm, condition, and writer.
A plain Result consumer can check a fresh `Err(...).context(...)` through its
verified argument bindings. Its proof authenticates the registered
method, error payload, cause, and context arguments; it publishes no success
type for the absent payload.

Generalized captured runs, retry attempts, error contexts, and restored context
scopes use the existing command and scoped-block executor. Retry preserves an
actual Result body and wraps other completing values; its delays remain outside
the attempt's error boundary. Error contexts preserve the body's value type.
An imperative retry that cannot complete normally retains only its actual closed
error contract in the existing checked-expression table. This purpose is not an
expression type or producer context. Full verifies the physical retry, complete
noncompletion proof, delays, error provenance, and owner; runtime reads that
error domain only to normalize captured errors. No success type is published.
Context scopes wrap the body in Result without flattening nested Results. They
retain the ordinary static escape rule and check symbolic values before resource
transfer and context restoration.

Generalized Proc `tempdir` scopes use the ordinary `MatchExpr` and `ValueBlock`
rows and deferred cleanup. They retain the `fs` requirement and the `error`
requirement for failures that are not lexically captured. Entry failure arms
reconstruct `Err` from the actual filesystem error payload. Generated
expressions and immutable locals carry owned type facts. Body returns and
errors keep their ordinary destinations.

Selected native calls retain their registry identity, argument layout, and
ordinary effect contract in generalized bodies. Native selection does not imply
purity: every owner still proves the operation's actual effects and invocation
permission. Equality reads resolved operands from the same constraint problem
before applying the ordinary compatibility rules; this does not change invariant
storage writes or nominal error identity.
An equality counterpart can supply closed context for phantom `Ok` or `Err`
constructor holes. The checked constructor, creation span, and lexical guard
authenticate each hole; input-supported roots remain excluded. Context projects
only into those fresh holes, while operand compatibility remains a separate
requirement.
Immutable alias provenance stays within its callable, or within one source file
at file scope; nested tests and callable captures do not inherit file aliases.

Each invocation retains the checked application layouts selected by its canonical
call substitution. Forwarded entries share the caller's actual layout instead of
building a chain of unresolved applications. Argument evaluation retains source
entry boundaries through splice expansion. After all supplied entries finish,
those layouts place values and actual declaration defaults in formal slots. The
runtime consumes prepared slot indices and preserves actual callee header checks.
Declaration-derived callable signatures retain defaults and rest metadata; typed
call verification checks their layout and every argument against both the callable
contract and its actual target writers.

Proc application returns retain their actual owner, return instruction,
application ordinal, and return-envelope ordinal. The body verifier traces the
actual immutable producers and all completing branch values before accepting
that descriptor. During Proc return inference, terminal statement `if` and `match`
arms and structured `return if` and `return match` arms retain separate raw
completions. Their control nodes have no material type; conditions, guards, and
value leaves retain their checked facts. The checker normalizes those completions
after collecting the body's propagated errors. Lowering emits one return per arm
with its authenticated envelope. Ground defaulted procs use the same arm-value
completion rule when their checked return has non-Unit success; statement-only
Unit bodies retain ordinary fallthrough completion. Bare procedure returns use an actual Unit producer and the same authenticated completion boundary as value returns. Generic fixed-field projections derive their result from the actual closed receiver through the canonical fixed-field relation; records retain their declared field map. When a structured return has no material control
fact, resource transfer requires the checked facts of every completing value leaf.
Missing leaf evidence blocks publication. Values checked against settled return types retain their contextual
facts, schemas, and ordinary joins. Branches used as values keep their raw type join. A shared descriptor must
prove the same raw result and normalized return contract across those branches;
its representative is the minimum actual application ordinal.
Invocation bindings project the result's outer constructor from the same checked
type substitution to select wrapping or preservation. The executor does not
inspect the returned payload to select an envelope, and formal values keep their
ordinary data wrapping.

An inferred Proc completion group retains each returned callable application's
raw result type. A `Result` source contributes its error type to the owner join.
The cold body verifier ties that source to the application's result row at the
owning return. The deferred application envelope receives the owner join and
supplies the Proc return directly, so lowering does not wrap it again.

Proc completion normalizes a non-Error outer failure only when the checked
return contract requires `Error`. Ground functions derive this from their
checked return and signature. Scheme functions retain a defaulted-Proc flag
in existing metadata and consult the actual prepared invocation substitution,
including application-result parameters. Cold verification authenticates the
flag against the scheme and limits callback error evidence to actual owned
return sites. Normalization preserves existing structured errors and updates
only a matching pending traceback's error identity, retaining its source span
and frames. Nested Result values remain data.

Checked callable contracts and aliases retain the canonical `CallableKind` in
`TypedCallable.kind`. `Type::Function(kind)` represents an opaque callable.
`Type::Stream(item)` represents a produced stream.
The semantic codec retains the kind for opaque and typed callables and rejects
invalid kind tags. Authored callable annotations retain the existing Pure and
Proc syntax. Stream callable contracts have no authored annotation syntax.

The public Rust module export contract uses
`ModuleExportType::Callable { kind, sig, optional }` for ground Pure, Proc, and
Stream declarations. `GenericCallable` identifies contracts with type, row,
or effect binders. Callable-valued exports retain their actual lexical binding proof.
Calls through imported callable aliases publish their actual static module
receiver contract before lowering. Typed-callee projection derives the export's
canonical invocation signature from that registered module contract; producer
verification retains the physical receiver and its defining import proof.
The compact export codec records the canonical kind and rejects retired tags,
reserved bits, foreign owners, and missing signatures. Runtime module contracts
use retained executable signatures or checked load-time signatures. A callable
kind alone does not establish a Stream signature.

A generic body may borrow a root-owned immutable static import namespace to
read a nonoptional callable export. Ground declarations and callable-valued
exports retain their registered signatures. Generic declarations retain their
owned callable relationship and fresh invocation evidence. The namespace keeps
its original root import lifetime and cannot escape as a value. Cold body
verification checks the physical field read, immutable writer, and capture
binding. Producer verification follows the import's actual export storage or
child-owned declaration and matches the selected target. The selected target
cannot capture mutable or resource state. Resource-valued module exports remain
rejected. Unselected callable exports retain their existing root resources and
shared state. Calls preserve the real callable environment, defaults, kind,
and canonical invocation effects.

The public Rust `Value::Callable` variant carries an opaque `CallableValue`
with the canonical `CallableKind`. Named values require an explicit kind, and
prepared values derive it from the authenticated executable target. Declaration identity remains available through `identity()`.
Equality compares kind and identity, excluding invocation evidence.
Prepared invocation context belongs to the callable's executable program and
remains private. Function references and typed calls encode the three kinds
strictly; a stream factory is distinct from its produced stream value.
A lazy producer owns the same checked invocation bindings at creation, first
pull, default evaluation, suspension, and cleanup. Declared creation effects
remain charged at the call site; executing defaults and the body waits for the
first pull. Extracting a declaration name provides no
substitute for checking the actual target and its call-site substitution.
Each contextual reference or immutable alias read retains its own checked
substitution; materializing one use does not specialize the stored declaration
for later clients. Materializations prove their actual producer and signature
without counting as invocations. Only an authenticated Pure target projects its
top-level invocation effects to empty; nested callable contracts retain their
own effects, labels, schemas, defaults, and rest layout.

Prepared invocation bindings retain the complete closed type, row, and effect
substitution using the same bounded decoder as cold verification. Opaque host
calls validate supplied values against those instantiated parameter contracts;
nested callable checks use the actual executable target and the canonical
callable compatibility rule. Cache lookup follows this validation. Cache keys
retain the executable program, target, normalized substitution, checked layouts,
and argument encoding. The retained program prevents address reuse from merging
unrelated executions, while equal substitutions share entries across call sites.
These runtime-owned bindings do not add static frontend evidence nodes.

Stream item evidence retains the owning program, actual script declaration or
checked factory instruction, and the same closed invocation substitution. It
survives storage, aggregates, and clones without pulling the producer. Ground
script headers are checked against actual yields and delegated item producers
through the existing producer proof. UInt item boundaries retain their runtime
check at first pull; a positive signed literal alone cannot certify a UInt
producer contract. Native factory facts must agree with the actual selected
operation's solved result before they can supply stream item evidence.

Bare `range` checks its bounds and produces items through a live Stream. The
pipeline Range stage materializes its values. Range and captured Stream-result
facts activate the existing producer proof for bounds, writers, success values,
and captured errors. Callable declaration kind decides
whether a call suspends a producer; a Pure function returning a Stream executes
its body immediately.

Environment path reads retain owned snapshot entries with sealed provenance.
The public Rust `Value::EnvPathList` variant carries an opaque
`EnvPathListSnapshot`. Runtime-to-lowered conversion and clones retain that
provenance; an ordinary path list cannot supply an internal
checked view contract. The native zero-argument operation returns this checked
view, while the one-argument `env.path_list` operation returns its ordinary
`Result[List[Path]]` contract. Actual arity selects the native contract.

Language type tests and `.require` observe snapshot entries as material list
data, independently of internal view authentication. Successful list validation
materializes an ordinary list, and validated list consumers use the same
one-way projection. Membership and equality read captured entries; environment
mutation methods evaluate their receiver and change the active environment.
Snapshot values remain runtime-owned and cannot enter the prepared constant pool.

`FullVerifier` proves spawn and wait result envelopes from actual handle and
command operands and checks command options against canonical registry contracts.

Indexed IDs refer to program-owned tables. `SymbolOwner` owns dynamic names.
The installed program retains its source map, but not the CST, arena program,
or checker output. Source snapshots share immutable file text and line indices.
After verification, dynamic module preparation releases its compact checker body
tables. The module cache keeps the signatures, schemes and contracts needed to
bind exported values.

The prepared cache relies on the cache directory's owner and mode to keep
images from being substituted. Verification does not detect substitution.
Every hit runs the structural verifier, which re-establishes each invariant an
`unsafe` read of prepared IR relies on, so memory safety never depends on cache
contents. A unit test fails when an `unsafe` site in `src/runtime/eval` names
no structural invariant. The first hit of an entry, module or unit image runs the full verifier
and stores the semantic proof it derives beside the image, bound to the proof
format, the executable's BLAKE3 and the image's BLAKE3. Later hits check that
every row, block, statement, instruction, node, branch, arm, lazy row, range and
string index of that proof lies inside the program and that every slot is below
the largest slot count of any function or driver step, then install it instead
of running the full verifier. A refused proof is replaced by the one the hit
derives, except a proof of another executable or proof format, which stays: two
executables with one ELF build-id and different bytes share entries and would
otherwise replace it on every hit. `XSH_PREPARED_CACHE_VERIFY=full` keeps the
full verifier on every hit, and `XSH_PREPARED_CACHE_ORACLE=1` compares each
trusted or derived proof with the full verifier's. Linux and macOS bind a
proof to the BLAKE3 of the running executable, read from `/proc/self/exe` and
the executable path and memoized by its stat stamp; on a platform without a
qualified digest every hit keeps the full verifier. A trusted module or
unit is still held to its source and its importers: every hit derives the
contract of each function from the parsed declaration and the program's own
signature and schemas, both fixed by the image bytes the proof binds, and
compares each link's contract before installing it. The hit that derives an
entry's proof also parses the entry source and holds the script driver and the
command line to it. Both the driver and the digest of that source are image
bytes, so a hit that trusts the proof does not parse the entry again; the oracle
still does.

The full verifier guarantees that running a program cannot break an evaluator
invariant: memory safety, slot and value types, effect and contract checks at
`.require`, and nominal construction. A cache writer can make a trusted hit
violate the semantic ones. A slot past the frame of the function that owns it
reaches only a checked read, and nothing checks the proof's nodes and rows for
cycles, so a forged proof can end in a panic, an abort such as a stack
overflow, a run that never ends, or a wrong result, all in safe Rust. That
grants nothing beyond the substitution the writer already has: a substituted
image can still run a different valid program than its source.

An entry image's command line binds to the parsed entry. It has one command for
each `cli main` statement, in order, with that statement's span, function name
and path, and with each parameter's name, rest flag and whether it has a
default. Each command the image prepared names a lowered procedure with a
ground contract whose verified parameters have the plan's parser types and
carry the runtime validation their types require, as a script `main`'s do.
Every stored `form` passes the spelling and type checks a fresh build applies,
and an entry that other entries extend takes no parameters or one rest
`List[Str]`; the checker and the verifier call the same functions for both
rules. The checker's other form rules (required positionals before defaulted
options, an option form for a non-defaulted `List`, a `min` bound only on an
integer) are not run again: a stored form that breaks one changes how
arguments parse, never the type a parameter receives. Decoding prepares
each command's parser again, which refuses a repeated parameter name and a
default that does not fit the parser type. A prepared `cli.parse`,
`cli.applet`, `cli.parse_full` or `cli.commands` plan is stored as its
descriptor and normalized again on decode, so a decoded plan is one a fresh
build produces. A decoded `Path` holds no NUL byte, as a value or as a set or map key, and
a pattern that occurs more than once in an image is compiled once. An automatically invoked
`proc main` has a ground contract, and a function with a scheme contract has no
ground signature. Anything else is a miss.

Decoding an image costs no more than a fresh build of a source of the same
size. Work a fresh build does on the same descriptor, such as normalizing a
stored CLI plan or compiling a stored regex once under regex-lite's default
size limit, is not an image defect. A decode bound linear in image bytes was
rejected: its shared regex budget refused honest images with several large
patterns. Payload scans charge a word budget and
refuse named shapes nested deeper than twice the parser's nesting limit, and
decoders that recurse do so through a depth-limited reader or a loop.

Some stored fields are installed as read, because no forgery of them yields a
value of the wrong type or a panic. The run state's tag variants and error
families are never read by execution. A command line's descriptions and
summaries, its name and help text, a computed default's source text and the
value of a stored default change only help output, the `help` word, or a
default within the parameter's parser type. A parameter's `min` bound only
narrows the integers the parser accepts.

A dynamic module hit parses the source for its
exported names, export forms and implicit `pure` effects. It derives each
exported function's signature from the verified program, and each callable
`export let` from the value it evaluates to and that value's verified signature.
A hit whose interface does not bind runs the checker. It is a miss unless each exported
function's checked signature equals the verified one, or the function is
generic; the verified program checks each generic instance when it is bound. It
is also a miss when the image lacks an exported function of its source, generic
or not.
A bound hit derives each ground function's checked contract and
each exported qualified scheme from the verified signature and schemas and the
parsed definition, through the checker's own declaration and generalization
steps. Every function in the image must be a top-level definition of the
parsed closure whose parameter names, defaults and rest markers, annotated
types and effect clause equal the verified ones. It binds only when the parsed
annotations imply the same parameter and return schemas, so an inferred return
schema that is not vacuous does not bind, and when each named schema's
identity, derived from the parsed declarations, equals the program's own; a
wire enum whose values are not literals does not bind. A closure with a
generic function does not bind, and neither does a module that declares a
`test` itself; a `test` in an import is pruned from the image and does not
prevent binding. The checker publishes
no vacuous inferred return schema, so the verified program, which stores only
schemas that constrain, determines that fact.

A dynamic load links each imported module whose closure has no module state
(no top-level `let` or other run code) instead of copying its functions
(`src/runtime/eval/lowered_run/units.rs`). Such a module is lowered and
verified once per process and load workspace as a unit: a program holding the
module's functions, keyed by the text and import resolution of every module in
its closure, and stored in the prepared cache as a `.unit.xshprep` image.
Building a unit reads the module, the imports it copies and its linked imports,
not the modules below a linked import, and its image lists the modules the
program names, so a chain of units costs its length. The roots of one
`xsht check` share units the same way, without the prepared cache: a module's
functions are lowered in its unit, a module that has none is lowered whole in
every root that loads it, and a root whose linked build fails is lowered again
with its own copy of every import, so its diagnostics are those of that build. A
unit is obtained only for an import the importer calls into, and only when
the checker's declaration of every function it calls there could be offered
and the importer's reachable code never names the module as a value, such as
a function value or a variant constructor the module declares. The pass that
finds the functions the importer reaches decides which imports it links, so
no unit is built or stored for an import that is then copied; a call with
named arguments links like any other.
The importer calls a unit function through an external call that names a link
row holding the callee's verified signature and the schema expectations of its
parameters and result, interned in the importer's own pools. The verifier
types the call, its error flow and its result's schema provenance by that
contract, and proves the call's arguments against its parameters, exactly as
it would from the inlined callee's verified header (a link row alone demands
that producer proof, so a program needs no other trigger for it);
installing the importer resolves every link to a direct handle on the unit's
function after comparing kind, signature and schemas with the unit's verified
ones, and the identity both programs record for each schema those name. Both
programs lower from one parsed workspace, and an image names a schema
declaration by its position in the digest-pinned text of its closure, so equal
declaration ids are one declaration and the comparison covers its fields,
defaults and validation. An unresolved or differing link makes the importer
image a miss. A unit offers only ground exports whose contracts hold no
callables, streams or resources, and only at the contract their declaration
derives, as a warm module is held to its source. A contract may hold `Any`:
neither program assumes more of such a value than it checks at run time, and
the value crosses the link as it crosses any call between programs, with its
record keys owned and its callables holding their programs. A unit lowered in the
process takes each contract from its checker and derives it as well only when
the unit is stored. A unit decoded from an image
must derive every such export and record the identities its source derives for
the schemas it owns; one that does not is a miss, rebuilt from source and
stored again. An importer links a function only where the contract its own
checker gives the callee equals the unit's, and a process that refuses a unit
at either comparison or at installation copies that module into every later
importer. An importer that calls any other function of a module, or names one
as a value, keeps its own copy of that module. A unit shares code and verified
facts, never state: its closure declares no top-level `let` or other run code,
and no function its program executes calls `utils.cache`, whose memo is keyed
by the calling program. Only module and unit programs carry link rows; the
verifier refuses them in an entry program and a link named like a function the
program defines, and a call through a link that is not installed is an
internal error, never a lookup by name.

`src/stdlib.rs` embeds script-backed standard modules at build time, so an
installed XSH does not read a stdlib tree at runtime. The loader selects modules
required by source use and sends them through ordinary checking and lowering.
The registry can also bind an entry directly to a native runtime operation.
Loaded modules link script-backed calls to the loader's prepared implementations.
Verification resolves each external callee's reserved module identity and member
against the registry; all matching bindings must agree on purity and effects
before that contract can justify a finite caller's permissions.
Reserved implementation declarations must satisfy that same contract before
they can execute locally or be published to another prepared program.

Checked-type canonicalization reuses record fields that need no error-type
canonicalization. Semantic pools are mutable during building and rewind, so a
pool-index cache would also need invalidation and preserve the decoder's
materialization budget.

## Invariants

- Verify the indexed program before installation or execution. Malformed or
  unsupported data fails preparation.
- Make each semantic decision once. Routes that must agree share an
  implementation or have parity coverage. Lowering consumes checker facts.
- Preserve order visible to XSH programs, error kinds and spans, cleanup,
  status, and trace events through lowering and runtime routes.
- Give each construct one core meaning. A sugar form has one core expansion.
- Keep host effects at their boundary. The evaluator interprets structured
  host outcomes as XSH control flow.

## Adding a language feature

1. Define observable behavior in the SPEC template and its snippets. Follow
   [`TESTING.md`](TESTING.md) to regenerate derived documentation.
2. Add syntax in `src/syntax/`. Preserve the CST, update the exhaustive
   `AstArena` child enumerator, and update traversals that depend on binding
   order, callable edges, command boundaries, or scope transitions.
3. Add checker behavior in `src/sema/check/` and publish the facts later stages
   need.
4. Add indexed rows in `src/runtime/eval/indexed/full/schema.rs` when the
   feature needs a new representation. Implement lowering, verifier checks,
   and evaluator behavior.
5. Update `crates/xsht/` tools that handle the new form. Add focused language
   and verifier coverage, then run the narrow gates in [`TESTING.md`](TESTING.md).

## Adding a sugar form

A form is sugar only when existing core forms provide its complete meaning,
including evaluation order, effects, and failures. The parser retains the
written operands and a core expansion. Semantic passes use the expansion;
source-aware tools use the operands. A form that binds in the enclosing scope
or owns resource cleanup stays core. See [`DESIGN.md`](DESIGN.md) for the
syntax rationale.

## Adding a validated type

`src/sema/validated.rs` owns validation identity and base-type rules.
Value-based validators such as `IntRange::contains` and `is_rel_path` are
shared by literal, constant, and runtime checks. `src/runtime/eval/validated.rs`
uses the runtime value view. `FullVerifier` checks the indexed type and schema.
The SPEC owns the observable behavior.

## Runtime design

The evaluator owns values, scopes, result propagation, cleanup, resource
handles, and trace parentage. `src/runtime/process.rs` and
`src/runtime/run.rs` own process creation, process groups, terminal handoff,
waits, cancellation, and detached reaping. `src/runtime/signal.rs` records
signals in the handler; the evaluator interprets them at checkpoints. Process
groups are the unit of cancellation.

The binding store owns the value of every script variable. A frame that names
script variables (a top-level statement, a signal hook, a function or a
stream producer) binds them to its slots through one table, and each slot
shares the stored value. An assignment to a bound slot writes the store
before the next instruction, including cleanup or unwind. When another frame
has written the store, the running frame refreshes its slots before resuming.
Before a frame calls a `proc` or pulls a stream, it gives up the
collections its slots share, so the code it runs can change them in place;
the store stays complete, since a cancelled stream or a `defer` can read it
at any cleanup. A signal hook snapshots bindings at registration. Workers and
dynamically loaded modules start with a shared binding map and copy it on a
write.

`s = step(s)` hands the callee the only reference to `s`, also when `s`
is a script variable. The binding then has no value until the assignment, so
`hand_over.rs` allows this only where nothing can read it in between: no
function captures the variable and the script registers no top-level
`defer`. An interactive session never does it.

A root list assignment keeps the evaluated prefix alive while its arguments
run. A self-append computes the suffix through ordinary list dispatch and
joins it to the prefix when the assignment commits. The store holds the
complete previous list until that commit. With exclusive access to the
binding map, the writer can release the frame's share and append directly to
the stored list. An alias or snapshot keeps its original contents through
copy-on-write. The prefix already belongs to the binding's scope. Only the
suffix needs a resource transfer. When callbacks require an external lease in
the frame and an internal namespace edge in the store, the two lists each
receive their own suffix. Only incoming callbacks add namespace edges.
Publication detaches a byte or string view when its backing is at least
64 KiB and its selected bytes occupy at most one eighth of the backing.
Each byte copied can then release at least seven bytes of unused storage.
Nested values follow the same rule. Reads share the published value.
Contexts, hooks, tracing and concurrent worker restrictions retain their
ordinary assignment checks.

Each binding carries a write revision so refresh detects a replacement even
when the old and new values compare equal in XSH. The root frame caches the
store index and write revision for each bound slot. A store key change
invalidates cached indices. Writes through scope notify the root to check its
bindings before resuming. Refresh consumes the pending scope revision even
when a binding cannot be loaded. The affected slot becomes unavailable. A
refresh reports the first new fault to the caller and reports other new faults
through cleanup diagnostics. A missing binding stays failed until it returns.
A change to an incompatible binding's write revision raises a new fault.
Successful hydration or root assignment clears the slot's fault.

A damaged root unwinds. A defer that references an unavailable slot fails
before its body executes. Independent defers still run and can read healthy
slots. The indexed instruction schema checks deferred expressions for slot
references on this failure path. A refresh error preserves an earlier checked
error as its cause. Root assignments update slot and store together.

Publication converts compact statistics records in place, including those
nested inside containers. Views that exceed the lowered offset range also
use the ordinary owned value. Converting one field preserves its siblings. A record crossing
between executable programs owns its dynamic field spellings so releasing the
source module cannot rename a field in a retained value.

Linux post-fork setup applies a plan prepared in the parent. Child setup uses
async-signal-safe operations and performs no allocation or locking. Keep XSH
code out of the signal handler and the post-fork child path.

Resources belong to their creating scope until transferred to an enclosing
scope. Scope exit stops owned activities before user defers; handles remain
usable during defers and are released afterward. Explicit `close` and `unlock`
results flow to the script. Automatic cleanup does not replace the script
result with a release error.
Resource scopes register their release operations as deferred `Result[Unit]`
values. The existing defer consumer handles those results without synthetic `?`
operations adding caller error requirements. Their outer cleanup defer has a
verified managed-release purpose: its failure is secondary to an abrupt body
exit. Normal completion transfers release into the scope's capture, where the
first failed release determines its Result. Ordinary user defers retain their
existing failure priority. The defer purpose shares the packed registration
word with its bounded instruction index.

A fast route decides whether it can finish before it evaluates any child.
Abandoning it after a child ran and restarting on frames would repeat that
child's effects. The answer is stored once per verified instruction, because
walking the expression on every execution cost the JSON workloads 8 to 10%.

Network workers receive plain Rust requests. They do not own evaluator values,
source spans, or trace buffers. The evaluator owns job lifetimes and trace
events.

The serial pipeline pulls one item at a time. Materializing stages and
`par-map` cross into the evaluator's stage engine. Stages resume through
continuations, and yield delegation and cancellation stay iterative so producer
depth does not become native stack depth.

Before adding a host integration, name its owner, checkpoint behavior, cleanup
responsibility, signal interaction, result shape, and trace evidence.


## Structured data boundary

The Deser packages own codec syntax and emission. XSH consumes the
`laputa-deser*` packages that the
[laputa-systems/deser](https://github.com/laputa-systems/deser) fork publishes
to the `mycrates` registry; their tests run in that repository.
Language decoding constructs runtime values directly; borrowed views emit runtime
and lowered values without creating a second dynamic tree. The codec boundary
owns representation checks, duplicate rejection and fixed resource budgets.

The accepted Deser cutover illustrates the cost of that boundary. This compares
pre-cutover `9d893e0075d2` with `ad126a1e8` and the current owners; it does
not include experimental inline or XZ work.

| Responsibility | Before and after |
|---|---|
| Syntax and emission | JSON used `miniserde`; `src/modules/ini.rs` owned an INI parser, intermediate `IniData` and renderer. Those INI routines, JSON tree conversion and the custom JSON tree/text sinks were retired. Deser, now consumed from the laputa-systems fork, owns codec syntax and emission: that library and its maintenance are moved responsibility, not deleted complexity. |
| Runtime operations | Existing JSON and INI operations remain in `crates/xsh-registry/src/runtime_op.rs`; generic codec operations and CSV, YAML and TOML operations were added. `src/modules/codec.rs` and its `config`, `table` and `sequence` modules own dispatch, error attribution, resource limits and format-specific constraints. This is an expanded capability, not a one-for-one replacement. |
| Values and conversions | JSON previously parsed a `miniserde::json::Value` tree and recursively converted it to XSH values; some encoding built a second tree. `DecodeValue` constructs runtime or lowered values directly, and `BorrowedValue` emits from either representation (`src/runtime/eval/json.rs`). The separate runtime and lowered representations remain for execution; the `deser_value::Value` host DOM remains for Rust tooling, not language values. |
| Invariants | The codec adapters enforce XSH value compatibility, limits and format restrictions. Registry signatures and indexed verification still authenticate operations and checked schema obligations (`src/runtime/eval/indexed/full/verify_schemes.rs`). These checks protect different boundaries and are not candidates for deletion merely because they overlap. `tests/xsh/stdlib/config-codecs.xsh` exercises cross-format conversion and rejection. |
| Dependencies | The root moved from `miniserde` to `deser` and its JSON, YAML, TOML, INI, CSV and value crates, published as `laputa-deser*` with their library names unchanged; `crates/xsht` also consumes Deser. `Cargo.toml` and `Cargo.lock` own the complete graph. |
| Consumer | `core/lib/btop_replay.xsh` decodes JSON observations, validates `ReplayMountCapacity` with `require`, then checks frame order and sequence. `core/tests/test-btop-replay.xsh` covers replay and invalid ordering; codec parsing does not replace the consumer's domain checks. |
| Product cost | No same-profile pre-cutover/current pair for product size and startup is established here. The `fcdae517e` x86_64 musl O2 distribution inventory in [Release engineering](RELENG.md#where-the-size-goes) attributes about 0.6 MB of code to Deser codecs, not an incremental cutover size. Current-source S6 size and startup qualification remain open. |

The concrete simplification is removal of the bespoke INI parser and JSON
intermediate tree and sinks, while keeping schema and execution boundaries.
More formats, glue and a substantial vendored library make the overall ownership
larger; this is not evidence of a net reduction in all code or product cost.

Rust tooling uses `xsh::host::json::{Value, parse, encode, encode_pretty}`.
`Value` is the Deser host DOM and retains the full u64 domain; parsing and both
renderers return `Result`. Callers use its normal constructors and accessors.
This DOM is for host documents and does not represent language values. Locale
and witness structures use Deser derives for their Rust-owned schemas.
