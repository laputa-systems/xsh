# Porting Python to XSH

Use this living guide before porting a Python tool. Port the observable
contract, not the Python object model. Use the [tour](user-tour.md),
[agent context](agent-context.md) and `xsht api` for syntax and signatures on
your target XSH version; this guide focuses on what to carry over and what to
verify.

## Pick a slice and keep Python as the reference

1. Pin the XSH runtime and toolchain. Write down the slice's inputs, stdout,
   stderr, exit or signal status, filesystem effects, and ordering guarantees.
   Identify the entry point and the fixtures that make those behaviors visible.
2. Start with a read-only slice or a pure transformation. Put domain logic in
   imported modules, with a thin CLI or fixture driver for argument parsing,
   I/O, and exit status translation. Keep the Python entry point available
   until the consumer contract is qualified.
3. Record what's covered, partial, or unsupported. Reject unsupported requests
   before side effects; don't silently fall back to Python or turn a missing
   observation into a successful empty result.

[Stuff #306](https://github.com/laputa-systems/stuff/pull/306) applied this
split to the repomod fleet authority: it ported intent validation, snapshot
projection and offline/cached observations behind the v1 interface, while live
observations that weren't collected were marked incomplete. Python stayed the
writer: XSH could report revision conflicts and no-op applies, but refused
mutating requests without writing the catalog.

[usr's sync executor](https://github.com/joshuarli/usr/blob/52ae93bc9e18eea444fb7bd0fe7b2d41ed140384/docs/roadmap.md#campaign-xsh-sync-executor)
shows a later adoption stage: a pinned, opt-in XSH executor with Python as the
default, reference, and rollback. Test the operational launch chain separately
from Python-based test tools. A passing fixture or scratch-home run doesn't
establish parity on other platforms or live services.

The full buildlib port is planned for later work. Use the spike's
[parity register](https://github.com/laputa-systems/buildlib/blob/afa269e2e7376e750132afca273db38580b61def/benchmarks/xsh/readiness-parity.json)
as a starting point, not as evidence that buildlib is ready to switch. The
[0.10.0 release](https://github.com/laputa-systems/buildlib/pull/79) shipped a
Python wheel independently of the spike.

## Translate the idioms

| In Python | In XSH |
| --- | --- |
| Dataclasses and dictionaries with fixed fields | Use a named record, e.g. `type Row = {name: Str, enabled: Bool}`, when the shape is known. Use `Map[T]` for dynamic string keys, and name record types before using them in a collection or optional. |
| `json.loads`, then validate or construct domain values | Decode at the boundary, then use `.require(Row)?` or `.require(List[Row])?`. That checks shape and types, but permits extra fields: validate unknown keys and domain invariants separately if the Python contract does. For genuinely open wire objects, keep `Any` at the boundary and narrow it before use. |
| `raise`, `try/except`, and `None` | Return `Result[T]` for failure and use `?` to propagate it or `match` to handle it. Use `T?` for absence. Use `??` only when the contract really calls for a fallback, not to convert failed I/O into absence. |
| List comprehensions, filtered loops and `dict` iteration | Use comprehensions, `collect` with `yield`, or pipeline stages. Maps iterate in key order, not Python insertion order. If declaration order matters, keep an explicit list of keys; for TOML, look up `toml.declared_keys`. |
| `pathlib.Path`, `TemporaryDirectory`, and `try/finally` | Use `Path`, `p"…"` and `fp"…"`, `tempdir` and `defer`. Host predicates such as `file.exists()?` can fail. Use `write_atomic` for atomic file replacement, not as a substitute for a lock or a lossless config editor. |
| `subprocess.run(argv, check=True)` or `capture_output=True` | `run` and `run.text` fail on nonzero status by default. Use `run.capture --text` to inspect status and both outputs, and `try run.capture --text` if you also need to handle launch failure in place. Splice a bound argument list with `@argv`; values aren't split or globbed. Use `cd` and `env` scopes for cwd and environment. |
| Importable library with an `argparse` entry point | Use `pure` for host-independent work, `proc` for effects and `use name` to import a sibling module. Use `cli` when its generated arguments match the old interface; otherwise parse `args` explicitly and test the existing flags, defaults, and usage errors. |

For example, this script validates a decoded list, projects sorted names, and
passes them to a command without splitting a name that contains a space:

```xsh
{{.guide.python_port.source}}
```

```text
{{.guide.python_port.output}}
```

## Keep compatibility at the boundary

- **Process status is more than a number.**
  [Buildlib #78](https://github.com/laputa-systems/buildlib/pull/78) found that
  on its pinned runtimes an unwrapped run could leave a descendant alive after
  the leader exited, and interruption could exit with status 3 instead of
  terminating by signal. Buildlib kept the behavior in an imported
  [lifecycle shim](https://github.com/laputa-systems/buildlib/blob/e9c8a2524fa8431a934c871e8b625ed8bfb5eeeb/xsh/lifecycle.xsh):
  own the child session, clean up its process group, and re-raise interrupt
  signals after cleanup. Compare raw wait status and descendant cleanup for
  success, timeout, and interruption. Retest against your pin rather than
  assuming either the old gap or the shim is needed today.
- **Data equivalence doesn't imply write compatibility.** When Python
  takes a `flock` on a directory, use `fs.lock(directory)` on that same
  directory; a new lock file would not coordinate. Keep the original TOML
  text beside the decoded value and pass it as `source:` to
  `codec.encode("toml", updated, source: original)` to retain comments on
  surviving entries. Check contention and source preservation before
  moving ownership. Compare canonical bytes as well as parsed values when
  hashes or revision IDs are part of the interface.
- **Treat TOML calendar values as strings at the boundary.** Unlike
  Python's `tomllib`, XSH decodes dates, times and date-times as normalized
  strings. A civil date such as `2027-01-31` is not a timestamp, and local
  times acquire no offset. Source-aware encoding retains an unchanged
  calendar literal; fresh encoding of the string quotes it.
- **Keep optional record observations explicit.** A typed binding such as
  `let observed: Rows? = if offline { null } else { rows()? }` works even
  when `Rows` contains dynamic fields. This keeps absence distinct from
  an empty record and still propagates errors from `rows()`. Test both
  branches before replacing a mutable null-seeded binding.
- **Test recovery across both implementations.** usr used the same writer
  lease and ownership records for both executors. Its
  [contention and recovery tests](https://github.com/joshuarli/usr/commit/6879a2b882cb46b4a0ae82f4e8d9c91eb92b4086)
  killed each executor at known checkpoints, then exercised recovery with
  either executor and compared the final state to an uninterrupted run.
  Also compare filesystem metadata, not just file contents: on Linux,
  [usr found](https://github.com/joshuarli/usr/commit/884fc40edb666d9f1595bf20c9a9e889c663f272) that creating
  a directory and then setting mode `0700` cleared the set-group-ID bit
  inherited from its parent, unlike Python's `mkdir(mode=0o700)`.
- **Keep the seam narrow.**
  [Buildlib #81](https://github.com/laputa-systems/buildlib/pull/81) injected a
  fetch callback to exercise locked cache installation offline. It verified
  payload size and digest, staged beside the final cache location, and
  published without replacing another install. This covered flat, single-tool
  `tar.xz` payloads, not paired layouts like kache. Likewise, the imported
  probe/apply/verify callbacks in
  [#82](https://github.com/laputa-systems/buildlib/pull/82) matched the scoped
  reconciliation journeys, not general scheduler behavior: XSH ran
  resource-disjoint batches, while Python used rolling dispatch. Buildlib
  [later adopted XSH work lists](https://github.com/laputa-systems/buildlib/blob/abbf568a373f9617c9571dc0a86be0f9000a54bc/docs/roadmap.md#xsh-216-work-list-reconcile)
  and added a rolling-dispatch parity case.

## Prove parity before comparing speed

- Run `xsht check`, `xsht lint`, and native `xsht test` on the port. Add a
  differential runner that invokes both implementations with the same
  fixtures, cwd, environment, and cache state. Give subprocesses a bounded
  timeout. Compare structured output, relevant text, statuses, and resulting
  state. Normalize only genuinely variable fields, and test deterministic
  IDs with frozen inputs rather than ignoring them everywhere.
- Include negative controls: malformed data and unknown keys, reordered
  inputs, stale or missing cache, rejected operations with unchanged files,
  and relevant process lifecycle cases. Stuff used frozen conformance fixtures
  (including exact snapshot IDs) alongside real-catalog offline checks; its
  live mutations were not part of the test. Buildlib recorded explicit
  covered/partial/excluded cases and retained replayable controls. Pin the
  actual executable and include imported sources in benchmark provenance.
- Time matched workloads in fresh processes with the same setup and report
  startup and work separately where possible. Stuff reported warm median
  wall times on its catalog of 0.33 s vs 0.015 s for Python vs XSH validation,
  and 0.265 s vs 0.04 s for offline brief. By contrast,
  [Buildlib #80](https://github.com/laputa-systems/buildlib/pull/80) beat Python
  on only 3 of 10 rows in exploratory VM runs. Its untimed closure profile
  spent 206 ms recovering TOML declaration order versus 55 ms running checks.
  The later adoption of `toml.declared_keys` removed that source scanner.
  usr's macOS shootout found that the prepared-program cache changed the
  comparison materially, while fresh link installation was still dominated
  by durable writes. Measure cold, warm and invalidated caches separately
  when your port uses one. Investigate ordering reconstruction, startup,
  subprocess and durability costs before attributing a result to the
  language. These results apply to those workloads and pins, not to Python
  ports in general.
- Use `xsht runtime-stats` to separate preparation and execution, and
  `xsht profile` to attribute calls. Use an uninstrumented release binary
  and the same output oracle for the actual timings; a debug or profiled
  run isn't a speed comparison.
- Decode URL escapes with `value.percent_decode()?` instead of slicing
  a string and collecting an intermediate list of bytes. Use
  `value.percent_decode(plus_as_space: true)?` for form-encoded query
  values. Each call decodes exactly one layer and leaves malformed
  `%HH` escapes literal. Invalid decoded UTF-8 is an error, unlike Python's
  default replacement behavior; use strict UTF-8 when comparing with Python.
- Validate decoded inventory rows once at the JSON or TOML boundary. Give
  fields the types the graph traversal actually uses (for example, `Str?` for
  optional text) and use typed field access in the loop. Stuff's upgrade
  planner repeatedly looked up string keys in `Map[Str, Any]` and ran
  `.require(Str)` on each result. Faster checks still leave a lookup and
  validation on every read; validating once also reports malformed data closer
  to its source. Normalize missing fields at the boundary if the Python
  implementation treats them as null or empty.

## How to update this guide

When you finish a port, add a reusable lesson here: the Python behavior, the
XSH idiom or remaining gap, the version and platform tested, and a link to the
PR and its test or measurement. Replace stale advice when a producer fix lands
and is verified. Edit [the template](templates/python-porting-guide.md) and
[checked examples](snippets/guide/), then run `make docs` and
`make docs-check`.
