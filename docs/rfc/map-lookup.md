# A missing map key and `?? null`

Status: accepted by the merge that adds this file

## Question

Should a missing map key be an absent value and not a failed operation? Authors
often treat it as one. Of 234 agent programs that the checker rejected, 29 read
a `Result` as an optional value, and 11 of those wrote `?? null` unprompted.

## Decision

`Map.get` keeps returning `Result[V, Error]`. An author who wants "the value,
or nothing" writes `m.get(k) ?? null`, which has type `V?`. The form works on
every `Result`, not only on lookups. The exact rule is `checkFallback` in
[`ResultControl.lean`](../../formal/Xsh/Typing/ResultControl.lean).

No program that was accepted changes meaning, and no error disappears unless
the author writes the `null`.

## Alternatives rejected

- **`get` returns `V?`.** An optional has one layer, so a missing key and a
  stored `null` would look the same. Today `get` tells them apart. It would
  also break `m.get(k)?`, because `?` refuses an optional. The fleet has about
  2,900 uses of `.get(…)?`, and only some are not map lookups.
- **A second lookup method that returns `V?`.** It is sound, but it is one more
  name to learn. It would cover 66 of the 240 fleet places found, because the
  others are not lookups. None of the 29 programs had tried such a name.

## Evidence

- Fleet code already spells this out by hand, as
  `if let Ok(x) = E { x } else { null }` or the same `match`. Of 208 such places
  rewritten to `E ?? null` and checked, 205 pass.
- The three refused places need a declared receiver type, `UInt?` to widen to
  `Int?`, or a plain record to fit a named one.
- The rule accepts four more of the 234 programs as written and a fifth after an
  exact repair. All five give correct output in Code Mode's offline judge.

The method and the numbers are in the lab's
[study](https://github.com/joshuarli/lab/blob/master/lab/evidence/refresh/2026-12-24-map-lookup.md).

## Known limits

- `?? null` drops the reason for every failure, not only for a missing key.
  `p.read_text() ?? null` treats "permission denied" as absent.
- When the value type is already optional, or `Any`, `?? null` was accepted
  before and still is. It gives `null` both for a missing key and for a stored
  `null`. Use `match` where the difference matters.

## Reopen when

Optionals gain a second layer, or programs that use `?? null` are found hiding
failures that mattered.
