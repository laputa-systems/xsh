# Performance guide

Practical guidance for keeping hot XSH code allocation-light. The numbers
below come from `xsht runtime-stats` on macOS aarch64 (dev profile,
`XSH_PREPARED_CACHE=off`, per iteration) unless another workload is named;
re-measure on your own tree before acting on a small difference. The runtime
changes that produced the large wins are described in [Runtime
performance](#runtime-fixes-behind-these-numbers) at the end.

## Measure first

```sh
XSH_PREPARED_CACHE=off xsht runtime-stats --json out.json script.xsh -- args
```

`out.json` splits preparation from execution: `execution.alloc_bytes` and
`execution.alloc_count` divided by the iteration count give the per-iteration
cost; `cpu_time_ns.execution_exclusive` gives the CPU time. To confirm a hot
function's cost is per call rather than a constant, run the loop at two sizes
and subtract. `xsht profile script.xsh` attributes time to sites. The forced
frame route (`XSH_INTERNAL_TEST_FORCE_FRAMES=1`) is for checking behavior
parity, not for measuring the optimized route.

## Records

Records are value types with shared (copy-on-write) storage. A field write
on a record that another binding can still observe copies the record once;
a write on a uniquely owned record updates it in place.

- **Unique local field writes are nearly free.** `s.field = v` on a local
  record with no other holder costs 0.5–0.8 B / 0.01 allocations per write
  (64-field record; the same at 1, 4 and 8 fields). Before the in-place
  assignment path (this change) the frame route allocated one small
  assignment-path state per write: 152.8 B / 1.01 allocations.
- **Shared records copy on write.** A write after a snapshot is taken costs
  a full copy: 2,600.9 B / 2.01 allocations per iteration for a 64-field
  record. `var copy = base` of a module `const` record is shared with the
  constant until its first write (2.18 B / 0.01 allocations per write before
  the copy, 154.2 B / 1.01 before the in-place path).
- **Spreads build a new record.** `s = {...s, f0: i, f1: i, f2: i, f3: i}`
  costs 3,240.8 B / 6.01 allocations per iteration on the same 64-field
  record; the whole record is copied once per spread. Batching several
  writes into one spread wins over several sequential writes when the
  record is shared (reported break-even ≈ 3–4 writes on a 57-field record),
  and loses when the record is uniquely owned.
- **Keep loop-carried state narrow; nest the rest.** A record that is
  written every iteration copies its full width when shared and pays per
  field for every write. Moving rarely changed fields into a nested record
  and touching only the nested record when needed was the largest single
  win in the XTS scanner: splitting a 67-field cursor into an 11-field
  cursor plus a nested 57-field context (`cursor.context.field`) cut
  preparation allocations from 46,533,204 / 7,909,356,996 B to
  18,482,634 / 3,768,066,678 B (−60.2% allocations, −52.4% bytes), and
  execution allocations on the `emit` workload by 3.05% count / 10.17%
  bytes.
- **Do not hoist per-call starting state into a module `const`.** A const
  record is shared, so the first write copies it; an inline per-value
  construction is cheaper when the value is about to be modified. XTS
  measured a shared `CursorContext` const as +237 KB on `emit`.
- **Construct once, at the end.** Computing in locals and doing one record
  literal at return was faster than `var s = state` followed by several
  field writes: a 11-field literal cost fewer allocations than 6 field
  writes and avoided copying the starting value.
- **Pass a record holding an enum, not the enum payload by value.** Passing
  a record with an enum tree is a handful of allocations (~16 per argument
  pass in XTS); moving a large payload enum value through a call or binding
  can copy the payload tree.

## Enums

- **Dispatch with one `match`, not a chain of tests.** In earlier builds a
  failed `if let` / `is` / `==` test on an enum copied the value including
  its payload, so a chain of N failed tests cost N × payload size. Convert
  chains of `if let .A(..) = e { return … }`, `is .B` and `e == .C` over
  the same value into one `match` with `|`-grouped arms. Measured on the
  XTS workloads (pinned `b2930301`): the full name-walk conversion to one
  match per node cut execution allocations by 46.3% count / 27.9% bytes on
  `voxl-bundles` and 39.6% / 23.8% on `stuff-worker`, with identical
  output; `emit_lines` + `clause_kind` alone was −2.33% / −0.54%. The
  opt-in `lint.enum-test-chain` rule reports consecutive pattern tests on
  the same enum value; turn it on with `enum-test-chain = true` under
  `[lint]` in `xsht-config.ini` or with `xsht lint --only
  lint.enum-test-chain`.
- **Fieldless variant values are shared.** Since the immediate-driver work
  (#1703), constructing a fieldless enum variant returns one shared value;
  comparing or matching it allocates nothing. XLD's reduced benchmark
  (`dev/perf-frame-repro.xsh`, 20,000 iterations) before and after:

  | shape | before | after |
  |---|---|---|
  | `enum-match-bool` (`match e { A => true, B => false }`) | 2,369.1 B / 11.01 allocs | 1.1 B / 0.01 allocs |
  | `enum-match-or` (`A => x == 1 or x == 2`) | 2,209.2 B / 9.01 | 1.1 B / 0.01 |
  | `match-or-inline` | 153.1 B / 3.01 | 0.6 B / 0.01 |
  | `early-return` helper | 73.1 B / 1.01 | 1.1 B / 0.01 |
  | `enum-match-payload` (payload variant) | 193.2 B / 3.01 | 65.3 B / 1.01 |

- **Payload variants still allocate their tag.** A variant with fields
  constructed per iteration costs 65.3 B / 1.01 allocations (one tag
  allocation); pass it as a parameter or store it once where possible.
- **A helper call inside a match arm still runs on frames.** `match e { A =>
  g(x), B => false }` where `g` is another proc costs about 2,008.9 B /
  6.01 allocations per evaluation, because an expression-position call is
  not yet admitted in place. Bind the value first (`let v = g(x)`) or
  inline the call when it is in a hot loop.
- **Enum equality in a condition** (`if kind == .Word`, `return x when a ==
  .B`) used to allocate per evaluation (~2.2–2.6 KB / 6–7 allocations per
  guard on earlier builds, 7 allocations / 2,712 B for a five-comparison
  guard helper). With #1703 the fieldless forms are free; keep chained
  comparisons in a `match` where possible.

## Collections and closures

- **`collect { … }` allocates a closure**, and its per-iteration cost is
  higher than an explicit list and push loop in hot code. Converting 14 hot
  `collect` blocks to `var out: List[T] = []` plus `out += [value]`
  (including `while s.diagnostics.is_empty()` loops that `yield`) cut
  tinyspy-emit execution allocations by 2.05% count / 2.70% bytes and mitt
  by 1.97% / 2.25%. A `collect` with zero iterations is cheap; an
  early-return guard around one measured neutral. Note that the
  `lint.prefer-collect` and `lint.prefer-list-comp` rules point toward the
  comprehension/collect form; in a profiled hot loop the explicit loop can
  be faster, so measure before converting, and prefer the lint's advice
  elsewhere.
- **List writes.** Indexed scalar-list writes stay within a constant of an
  empty loop since #1702 (XLD `indexed-write` 974.4 B / 6.02 allocations per
  iteration → 38.9 B / 0.04). Large scalar lists live in dense storage
  (16+ items from literals and comprehensions); appends and indexed writes
  copy a shared list once, not per element.
- **Small helper results beat rebuilding a state record.** In XTS a
  `scanner.peek(state)` returning a small `Peek { kind, text, newline }`
  record instead of rescanning a full `Cursor` per lookahead candidate cut
  execution allocations by 2.82% / 3.29% (tinyspy) and 2.01% / 2.29%
  (mitt).
- **Map inserts** cost 108.6 B / 0.18 allocations per insert; insert into a
  local map rather than a shared or captured one.

## Bytes and buffers

- Prefer `bytes.with_le(data, value, width, offset)` / `with_be` /
  `with_bytes` for in-place patches of a uniquely owned buffer: 0.05 B and
  0.001 allocations per iteration on a 1 KiB buffer, against 2,884 B / 13
  allocations for the `bytes.concat([data[0..at], bytes.pack_le(…),
  data[at+4..]])` rebuild.
- `bytes.read_le` / `read_be` / `read_signed` return `Int?` at 0 B per read
  where `bytes.unpack_le` allocates 32 B per read.
- `value ?? fallback` on an optional result inlines since #1696 (`Ok(bytes.
  read_le(data, 8, at) ?? 0)` 2,733 B/call → 117 B/call); the direct
  `let`-then-`??` relay in a loop still costs one helper frame.

## Runtime fixes behind these numbers

- Prep-phase attribution: `xsht runtime-stats` splits construction from
  execution and reports preparation phases (`project_parse_load_exclusive`,
  `check_solve_fact_build_exclusive`, `declaration_publication_exclusive`,
  `lower_verify_install_exclusive`).
- Enum values on the immediate driver, lazy `and`/`or` in place, leaf calls
  on the fast expression path, and shared fieldless variants (#1703).
- Shared-list in-place writes with cache evidence restored (#1706): a
  nested write like `rows[at].inner = …` no longer walks or copies the whole
  shared list per write (20,000-item list, 500 writes: 2,891 ms → 110 ms).
- Dense scalar lists (#1693), shared list borrowing during iteration
  (#1688), inline optional fallback matches (#1696), `for index` loops
  (#1702).
- In-place field assignment: `slot.field = value` with the value already
  evaluated in place writes without boxing the assignment path state
  (152.8 B / 1.01 allocations per write → 0.5–0.8 B / 0.01 on a local
  record).

## Checklist

1. Measure with `xsht runtime-stats` at two sizes; keep the JSON.
2. Dispatch enums with one `match`, group identical arms with `|`.
3. Keep records that are written each iteration narrow; nest the rest.
4. Do not copy a record or list that another binding can observe; take
   snapshots only when needed.
5. Use `bytes.with_*` and `bytes.read_*` in byte loops.
6. Use an explicit `var out = []` loop instead of `collect` in a hot path.
7. Prefer small result records over rebuilding a large state record for
   lookahead.
