# Checker inference review and repair

The checker repair remains isolated. Full successor qualification is open.

## Source and review scope

The review compares isolated inference `ff5a21f81a55f4757e7deb9d17fe5a69625a4c06`
with consolidation base `0dc9cff7c2b16e4c201adb3abca11d7ebda8e1f4`.
The repair worktree is `.work/wt/typing-checker-repair`, on
`campaign/typing-checker-repair-20261017`.

The review covers `src/sema`, parser parameter annotations, module checking,
scheme publication, the loader handoff, and XSHT consumers of changed types.
It examines generalization and instantiation, record rows and lacks sets,
recursive monomorphism, mutable captures, export identity, generic module
member restrictions, and absent Result arms. Full IR, lowering, verification,
and execution have a separate reviewer. No additional checker defect was
confirmed beyond the findings below. This is a source review with focused
checks, not a complete language soundness proof.

## Confirmed findings

1. A constant module index inherits restrictions from unrelated exports.
   [`index.xsh`](index.xsh) selects the concrete `answer` export from
   [`shared.xsh`](shared.xsh). At `ff5`, it fails with `check.module-member`,
   while [`field.xsh`](field.xsh) checks successfully. The unconditional
   dynamic-key fallback in `check/expr.rs` rejects any index into a module
   that contains a generic export. Constant keys must select their own member.
2. Recursive calls can precede the callee's parameter inference.
   [`recursive.xsh`](recursive.xsh) passes a string to a recursive parameter
   whose body requires `Int`, yet `ff5` accepts it. `function_sig_arena`
   initially stores `Unknown`; `infer_checked_parameter` allocates the
   variable only when that body's check begins. Earlier calls therefore
   miss the eventual constraint. The approved contract requires shared
   provisional monotypes throughout a recursive component.
3. Callers can supply missing recursive declaration evidence.
   [`scc-unresolved.xsh`](scc-unresolved.xsh) and
   [`scc-reversed.xsh`](scc-reversed.xsh) check successfully at `ff5`.
   [`scc-call-first.xsh`](scc-call-first.xsh) instead fails with
   `check.local-inference`. The bodies leave the parameter undetermined.
   Declaration inference must finish before callers, regardless of ordering.

The adjacent `stdout` and `stderr` files retain the integrator's `ff5`
ordinary-product reproductions. No runtime execution of recursive witnesses
is needed to establish these checker defects.

## Repair and regression checks

`d6a7a2879` adds three Rust regressions before the repair. The first two
[`red`](index-red.log) [runs](recursive-red.log) fail against `ff5` production
code with the initial test-only additions. The third
[red run](caller-evidence-red.log) uses the complete test source committed as
`d6a7a2879`. Every red selector runs one test and fails for its intended case.

`d0727783c` allocates required omitted pure parameter variables at declaration
collection, preserving level 1. The dependency walk returns recursive
components. Their bodies share those variables, and their parameter types
are finalized before any caller can supply evidence. Undetermined parameters
use the existing annotation diagnostic. Solved recursive signatures remain
monomorphic. Pure body checks preserve lexical capture visibility.
Constant index rejection now uses the dynamic fallback only for unresolved
keys. Selected generic exports and dynamic keys remain rejected.

The Rust regressions cover valid and conflicting recursion in both declaration
orders, four caller/declaration permutations for undetermined recursion,
concrete module indexing, concrete `get`, selected generic indexing, and
dynamic indexing. Four native regressions and the SPEC/template clarification
are included but await combined-source native qualification.

`6c0122510bd42f76b4707b6d01583dc0c4b131c8`, tree
`ff6db821a03784a19d964e76a17d72fda27d568a`, corrects an existing wrong test.
An empty list has an unresolved element type. The test previously selected
the first inference diagnostic and expected a recovery-type error. The
[`ff5` diagnostics](empty-list.stderr) contain an annotation error followed by
the precise generic-call unresolved-type error. The corrected test selects
that generic diagnostic and asserts its exact message. Rejection is retained.

The [initial wider checker run](checker-green.log) retains that test failure
and a read-only scratch-mount failure. The latter
[passes with writable scratch](cache-trace-writable-scratch.log) without a
source change. The final pinned harness uses the pinned `3b8b0133` Linux musl
image, kache, mold, an exclusive target directory, four CPUs, and 8 GiB.
The [build command](build-lib.sh), [Cargo output](build-final.stdout.jsonl),
and [compiler output](build-final.stderr) are retained. Cargo reports
`fresh: false` for the rebuilt test harness. No formatter, workflow,
dependency, or nightly changed.

The three exact green runs use repair source `d0727783c`, before the
test-only diagnostic correction:
[index](index-exact-green.log), [recursive arguments](recursive-exact-green.log),
and [caller evidence](caller-evidence-exact-green.log). Each selects one test.
All three run again inside the final checker group below.

Final source results are 172 distinct passes:

| Selector | Pass | Ignore | Evidence |
| --- | ---: | ---: | --- |
| `sema::check::` | 113 | 1 | [checker](checker-final.log) |
| `sema::constraints::tests::` | 49 | 0 | [constraints](constraints-final.log) |
| `sema::schemes::tests::` | 10 | 0 | [schemes](schemes-final.log) |

The ignored checker test is the existing manual resource attribution probe.
The [corrected generic selector](generic-unresolved-final.log) also passes
individually and is already counted above. The checker group includes the
three new regressions, generic identity and open-row schemes, independent
importer instantiation, and mutable monomorphism controls.

Production changes add 208 lines and remove 155, net 53, excluding tests and
docs. The retained decision is declaration-owned inference; callers only
instantiate finalized schemes. No production decision moves into runtime.

No full native suite, combined runtime/checker build, production warnings
gate, canonical or corpus gate, memory or binary-size gate, or timing gate
is credited here. The combined-source integration owner must qualify those
boundaries before acceptance. No speedup or overall merge qualification is
claimed.
