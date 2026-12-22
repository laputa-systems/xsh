# XSH-530: Scoped handlers for the built-in host effects

Status: rejected 2026-12-22 by its own [consumer gate](#consumer-gate-result-2026-12-22)

## Summary

XSH code could run a block under a handler that gives the built-in host
effects (`time`, `env`, `fs`, `net` and `process`) a different meaning,
such as a fixed clock, an in-memory file tree, an intercepted command or a
recorded session. A handler clause either returns the operation's result,
after which the block continues, or ends the block with an error. It never
captures a continuation. An effect that a handler fully covers leaves the
block's inferred set, the same way `error` leaves a capturing `try`.

These handlers are the first stage of general algebraic effects, built in
stages after stabilization ([Stages](#stages-toward-algebraic-effects)). Each
later stage needs its own consumer evidence.

This RFC is design only while the stabilization freeze holds. It exists now
so that the [native compilation](../roadmap.md#campaign-native-compilation)
IR can lower handlers from its first design and not as a later retrofit.

## Motivation

Effects today describe and bound what code touches ([SPEC 9.6](../SPEC.md#96-effects)).
They cannot change what touching it means. Consumers rebuild that by hand:

- Stuff tests its GitHub merge policy by spawning `xsh/repomod/merge_fake.xsh`,
  an HTTP server, from `xsh/repomod/merge_test.xsh`.
- `repomod fix` passes a `dry_run: Bool` through its code
  (`xsh/repomod/fix.xsh`).
- Tests that depend on the clock wait on real time.

Each consumer reinvents an interpretation of one effect, and the checker sees
none of it. A handler gives these cases one mechanism, checked like the rest
of the effect system, and gives the fleet a reason to prefer XSH beyond
consolidation.

The timing argument is separate. How handled operations dispatch decides how
calls are represented in compiled code. If the native IR is designed without
handlers, adding them later means changing that representation.

## Design

### Operations come from the API classification

`moduleCallRows` and `methodRows` in
[`ApiClassification.lean`](../../formal/Xsh/Effects/ApiClassification.lean)
already name the effect of every standard-library call and method. Those rows
become the operation signatures: a handler for an effect implements some or
all of that effect's operations, with the signatures the rows give.

The language forms that are not in the table yet (`run`, `spawn`, `wait`,
handle cancellation, `exit`, `cd`, a delayed `retry` and `wait until`)
need operations of their own before they can be handled. The `process`
operation for `run` is the most valuable one, because fleet automation
mostly drives `git`, `gh` and `cargo`.

An operation the handler does not implement goes to the enclosing handler,
and finally to the host.

### Clauses return or abort, and never resume later

A handler clause returns a value, which becomes the result of the operation
at the call site, or returns an `Err` that ends the handled block. There is
no `resume` and no captured continuation.

Three things follow from that restriction:

- Handlers compile to evidence passing. Entering the block installs a handler
  frame, and an operation calls the nearest frame's clause. When the handler
  is known statically, the operation becomes a direct call.
- Code with no handler in scope keeps a fast path: the runtime checks for an
  empty handler stack, and native code specializes the check away.
- Cleanup stays as it is. A block ends by returning or by an error, both of
  which `defer` and handle cancellation already cover. No continuation can
  copy a process, socket, file descriptor or lock.

Streams, `spawn` and stages already provide the generators and concurrency
that general continuations usually supply.

### Accounting removes only fully handled effects

[`Capture.lean`](../../formal/Xsh/Effects/Capture.lean) removes `error`
from what crosses a capturing `try`. The handler rule generalizes it: a
handler removes an effect from what crosses its block only when it implements
every operation of that effect, and the handler's own clauses add their
effects at the handler site.

Removal applies to the closed set. `io` implies `fs`, `net`, `process`
and `env`, so a block that requires `io` and handles `fs` must leave
`net`, `process` and `env`, not `io`. Otherwise closure would restore
`fs`. The `capture_commutes_with_effect_closure` property does not carry
over for host effects. The Lean extension states the closed-set rule and
proves that removal is idempotent, keeps unhandled effects, and leaves the
result closed.

A declared clause on a proc still states what the proc requires. A handler
at a call site changes what the caller requires, not the callee's contract.

### Handlers cannot reach into child processes

A `process` handler intercepts `run`, not what the child does. An `fs`
handler does not change files a child reads. A test that needs both handles
`process`. This is the same limit `without net` has today, and the
documentation has to say so plainly.

### Syntax sketch

The following is illustrative only. The syntax is an open question.

```xsh
handle process {
  run(argv) {
    if argv[0] == "gh" { fake_gh(argv) } else { process.run(argv) }
  }
} {
  merge_ready(pr)?
}
```

A standard library of handler values (a fixed clock, an in-memory `fs`,
record and replay) follows the core mechanism. It is not part of the core.

### Stages toward algebraic effects

Stage 1 is this RFC. Each later stage reuses its mechanism and starts only
when consumers show a need:

1. **Handlers for the built-in host effects**, with clauses that return or
   abort.
2. **User-defined effects on the same mechanism.** A declaration such as
   `effect Pkg { install(name: Str) -> Result[Unit] }` adds operations that
   handlers implement and the checker accounts for like built-in ones. The
   compiled form is still a scoped lookup, so the cost stays close to stage
   1. This stage lets Laputa, Buildlib and fleet tools swap out domain
   boundaries in tests without passing parameters through every signature.
3. **One-shot resumable continuations**, only for a use that streams,
   `spawn` and stages cannot cover. The interpreter can capture one cheaply,
   but native code needs segmented stacks or a state-machine transform, and
   cleanup and `defer` have to be specified for a continuation that is
   dropped without being resumed. Multi-shot continuations are out of scope.

Stage 1 must not close off the later stages:

- Its syntax and typing must extend to user-defined effects without a
  second form.
- Its Lean rules are stated over effect labels in general, with the seven
  built-in effects as instances, not over a fixed list.
- The native compilation IR must not rule out capturing a one-shot
  continuation later, even though stage 1 never captures one.

Two costs grow with the stages. User-defined effects need effect
polymorphism for higher-order functions: a callback's effects must flow to
the function that takes it. XSH has effect variables and unary callback
specialization ([`ProducerCallback.lean`](../../formal/Xsh/Effects/ProducerCallback.lean));
generalizing them is the hardest type-system work here. And richer effect
types risk more static rejections, which are already the largest cause of
XSH's first-shot loss to TypeScript in `bench/codemode`. Effects stay
inferred by default, and handlers are opt-in.

### A consumer gate decides whether to build it

Before an implementation is proposed, rewrite three consumers on paper and
count what each deletes:

1. Stuff's merge policy test and its fake GitHub server.
2. `repomod fix` and its `dry_run` flag.
3. One XSH test that waits on the real clock.

If the rewrites do not remove real machinery, reject this RFC.

## Alternatives considered

- **Full algebraic effects in one step (Koka, Effekt).** Designing
  user-defined effects and resumable continuations together front-loads the
  hardest work: effect polymorphism and native continuation capture. The
  built-in effects carry most of the fleet's value, so the
  [stages](#stages-toward-algebraic-effects) build the same end state
  incrementally, each gated on consumers.
- **Keep faking by hand.** Fake servers, PATH shims and `dry_run` flags work,
  but every consumer builds its own, and the checker sees none of them.
- **Pass dependencies as parameters.** A clock or file-system record passed
  as an argument works today without a language change. Every signature on
  the path has to carry it, and standard-library calls cannot be redirected.
- **Capability values in place of ambient authority.** A much larger language
  change. `linux.run_confined` already provides the enforced boundary for
  child processes.
- **Fine-grained compiler effects (regions, allocation, blocking).** These
  are a separate concern that the native compilation campaign owns.

## Open questions

- The syntax, and whether handlers are first-class values.
- Whether a partial handler needs an explicit way to forward, or forwarding
  is implicit for unimplemented operations.
- How a handler interacts with an enclosing `without`. The likely rule
  checks clause bodies against the bound at the handler site.
- Whether a handler applies inside `spawn`, `par-map` and stage bodies
  started in its block, and how it crosses into the stage engine.
- The operation signature of `run`, covering argv, environment, working
  directory, standard streams and status.
- The cost to the evaluator's fast paths when a handler is in scope.
- How far effect polymorphism must generalize before user-defined effects
  are usable with standard-library higher-order functions.
- How to measure the agent-authoring cost of each stage in
  `bench/codemode` before it ships.

## Consumer gate result (2026-12-22)

Three consumers were rewritten on paper against Stuff `3cbc1dc7`. The line
counts are estimates, since no checker accepts the syntax.

| Consumer | Deleted | Added | Machinery removed |
| --- | --- | --- | --- |
| Stuff's merge policy test, coverage kept | 8 | 44 | none |
| The same, every user moved in-process | 64, and 16 lines of CLI checks | 76 | one server entry point |
| `repomod fix --dry-run` | 6 | 10 or more | none |
| Stuff's todo sync retry test | 2 | 5 | none, about 6 s of sleeping |

1. **Merge policy.** The fake server stays, because two checks run the CLI in a
   child process that a handler cannot reach. The fake GitHub routes stay in
   any case; they are the domain simulation and most of the file.
2. **Dry run.** This RFC was wrong that the flag is passed through the code. It
   is one early return after pure selection. A dry run by handler is also
   unsafe: an operation without a clause reaches the host, so a new write would
   be performed.
3. **Clock.** A `pace` field on the GitHub client gives four tests the same gain
   with about 8 changed lines.

This RFC also overlooked `test.mock`, which already replaces `net` and `dns`
calls in native tests, and iac's lifecycle tests, which have a virtual clock by
passing functions in a record.

The strongest argument for building it remains the timing one: a handler
redirects calls without changing signatures, and adding dispatch after the
native IR settles costs more. So that IR should not rule handlers out, but need
not implement them.

Reopen with a consumer that handlers make smaller while its coverage stays. A
new proposal must refuse unhandled operations in a dry run and define handlers
inside `par-map` and `spawn`.

## Decision

Rejected. The owner approved the test and its rule on 2026-12-22: if the
rewrites remove no real machinery, reject.
