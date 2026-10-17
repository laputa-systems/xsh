# Host call facts after late parameter anchors

The bounded repair accepts the supplied replacement and nested-split witnesses
without restoring parameter annotations. Ambiguous receivers remain errors.
This evidence does not close Phase D or successor acceptance.

## Cause and repair

In each reduced witness, `anchor(text)` independently requires `Str` inside
the declaration body. The checker first visits the earlier host call with an
unresolved receiver and returns `Unknown` without publishing its registered
operation facts. The later anchor solves the parameter, but final type
resolution cannot reconstruct missing operation or nested-loop facts.
Lowering consequently rejects `text.replace` or `line.split`.

`collect_callable_local_constraints` already owns a cloned declaration
precheck that retains substitutions and local seed identities before ordinary
checking. It previously ran only for local empty-container or nullable seeds.
The repair also runs that existing precheck for unresolved required pure
parameters. `infer_checked_parameter` then reads the solved substitution before
ordinary checking creates parameter bindings. The existing registry selects
and validates the host operations, argument slots, effects, and loop item types.
No checker authority moves into lowering or execution.

The precheck remains guarded once per body in each checker. It copies substitutions, not
speculative operation facts or diagnostics, into ordinary checking. There is
no repeat-until-stable body loop or method-specific fallback. No public API,
type, error variant, parser rule, generic-proc contract, or dependency changes.
Type-depth exhaustion uses the existing `check.local-inference` boundary;
a foreign solver variable remains an internal ownership invariant failure.

The precheck adds real work for every unresolved pure parameter, including
identity functions. `function_body_check_entries` counts only the final
checker, excluding the cloned precheck and other checker probes. The focused
value of two proves deterministic final-checker entries, not two total checks
or one traversal per declaration. Phase E must measure the additional body
work. No speed, memory, or overall scaling claim is made here.

## Source qualification

The lane starts at `ac4e04219fc8a822d379463cd14f67671e6002a2`.
The [earlier byte ambiguity evidence](../README.md) remains valid.

| Source | Role |
| --- | --- |
| `b1799b93f` | Minimal failing tests, before production repair |
| `b8a6deca5` | Shared precheck and solved-parameter repair |
| `92248b13172d809ce38fbced5f606e6c0a719709` | Qualified final code and error-category distinction |

The final code tree is `0e861260efa0a93ee6d4f26125911793f6e4f7df`.
The [before](build-products.source.before) and
[after](build-products.source.after) source seals match and contain no dirty
paths. This proof commit changes evidence only.

## Red and green checks

Both minimal red selectors run one test against `b1799b93f` and fail at the
intended lowering blocker:
[replacement](replace-red.log) and [nested split](nested_split-red.log).
Each test first accepts its annotated control. The reduced form then fails.
The [red build output](build-red.stdout.jsonl) and
[compiler output](build-red.stderr) are retained.

The [exact selector script](run-exact.sh) runs twelve distinct tests on final
code. Every selector reports one pass, with no failed or skipped tests:

- Both new Full IR regressions prepare through the ordinary loader and checker,
  return `FullProgram` after frontend values leave scope, verify it, and execute
  the annotated and inferred forms through both indexed invocation routes.
  Replacement returns `"a b"`; nested splitting counts three words.
- The new checker fact test checks the selected `TextReplace` and `TextSplit`
  operations, concrete argument types and slots, the nested `line: Str` fact,
  and deterministic final-checker entry counts.
- The new negative test retains ambiguous `byte_at`, wrong argument, pure
  effect, fixed return annotation, and explicit `Any` rejection.
- Existing exact controls cover frontend-disposed generic calls, repeated
  generic call facts, both recursive declaration orders, recursive independence
  from caller evidence, mutable monomorphism, frontend statistics, and the
  solver's depth and foreign-variable error categories.

The adjacent `*-final.log` files retain every result. The
[debug build command](build-lib.sh), [Cargo output](build-lib-final.cargo.stdout.jsonl),
and [compiler output](build-lib-final.cargo.stderr.log) bind these tests to
the final source. No harness group or full native suite runs.

## Verification products and ordinary execution

The [product build](build-products.sh) uses the pinned Linux musl image
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`,
an exclusive target directory, four CPUs, 8 GiB with no additional swap,
offline dependencies, kache, mold, and `-D warnings`.
It builds only verification-profile `xsh` and `xsht`, without release or LTO.
The [Cargo output](build-products.cargo.stdout.jsonl) reports `fresh: false`
for both products, and the [compiler output](build-products.cargo.stderr.log)
records successful completion.

The qualified pair lives under
`.work/wt/typing-host-anchor-b235/.work/target-typing-host-anchor-b235/x86_64-unknown-linux-musl/verification`:

```text
xsh  96fef96bb1443ffec2d621bb14c2d693e930ad1511d92aa6d8fa00a55e0304ef
xsht 687ef44beda59d9395ccaacc35b63c247bc906629602e796f9fd24351ef44cb6
```

[Build hashes](build-products.products.sha256) match
[post-execution hashes](products.after.sha256). The assigned predecessor
products also [retain their hashes](baseline-products.after.sha256).

The [ordinary CLI script](run-cli.sh) checks the four supplied paired inputs
unchanged, then executes copies with explicit assertions on the replacement
and split results. Both annotation variants check and execute with status zero.
Annotated `Bytes` and `Str` byte controls also check and execute correctly.
Five negative controls reject with status two and the intended diagnostic
codes. The [status output](ordinary-cli.status), input sources, assertion
copies, and raw `*.check.*` and `*.run.*` outputs are retained here.

## Limits and handoff

Production changes add 27 lines and remove seven, net 20, excluding test
modules. `src/runtime/eval/indexed/full.rs` changes only regression tests.
The compiler changes are confined to `check/local_inference.rs` and
`check/infer_param.rs`. Existing explicit annotations and registry ownership
remain authoritative.

The integrator accepted this bounded repair into isolated corpus source
`be4751b83e60182b2d00eba31772a98cbc1a81a6` after comparing the compiler and
build scope with the qualified source. The new pair is available read-only
for a coordinated joint corpus trial. That trial and native qualification
are separate work and have no acceptance credit in this proof.

The independent row/`items.push(item(row.value))` witness remains subject to
the current executable generic-body restriction. This repair does not lift
that gate or qualify broader contextual inference. No 907/53 rerun, canonical
or full native suite, corpus-wide acceptance, memory or binary-size gate,
timing gate, or main promotion is claimed. Main and frozen b235 are untouched.
