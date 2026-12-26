# High Performance XSH

Start with the caller's question. Identify what it reads, how often it runs
and which work it can skip. Verify the result and failure behavior before
timing. Keep the readable version when the evidence is inconclusive.

## Does any ticket match?

Stuff at `ddc6bebf` built a list to answer this question twice in
[`observers.xsh`](https://github.com/laputa-systems/stuff/blob/ddc6bebf0ef792c82f081a7291caa7fea2d0a9d6/xsh/fleet/observers.xsh#L278-L305).
The original expression was `! [id for id in items if id in wanted].is_empty()`.
The caller only needs the first match.

```xsh
pure overlaps(items: List[Str], wanted: List[Str]) -> Bool {
  for id in items {
    return true when id in wanted
  }
  false
}
```

The caller still parses the title once, after checking for a direct URL
match. An early return inside the parser could hide an error in a later
token. Keep the original traversal when later items perform required work.
The advisory `lint.prefer-early-match` recognizes the simple identity
comprehension with a membership filter over checked lists. It offers no fix.

### Reproduce the comparison

Run [the fixture](../dev/performance/ticket-overlap.xsh) from the repository
root with Linux x86-64 XSH and XSHT release
`09482c73153eccec520994b47082c0489a7b83e7`. Check both versions against
the expected answer on each invocation. Use an absolute path to an empty
private cache for the first run, then reuse it for both arms.

```sh
export XSH_PREPARED_CACHE="$PWD/.work/tmp/ticket-cache"
b=dev/performance/ticket-overlap.xsh
xsh "$b" --size 64 --rounds 2 --position 64
/usr/bin/time -f '%U %S' xsh "$b" --size 64 --rounds 10000 --position 0
/usr/bin/time -f '%U %S' xsh "$b" --size 64 --rounds 10000 --position 0 --early
```

The table gives median process CPU seconds (user plus system) over five
interleaved pairs per row, reversing order on alternating pairs. Each
lookup checks the same three wanted strings. Set position to zero for the
first item, size minus one for the last, or size for no match.

| Items | Lookups | Match | Collect | Return early |
| ---: | ---: | --- | ---: | ---: |
| 3 | 60,000 | First | 0.20 | 0.12 |
| 3 | 60,000 | Last | 0.20 | 0.15 |
| 3 | 60,000 | Absent | 0.17 | 0.12 |
| 64 | 10,000 | First | 0.22 | 0.03 |
| 64 | 10,000 | Last | 0.23 | 0.13 |
| 64 | 10,000 | Absent | 0.23 | 0.12 |

The early case examines one item. Both versions examine every item for
the other two cases, where the loop also avoids building the result list.
The timer reports hundredths of a second. These are busy-host measurements
of the match operation with pre-parsed lists. They exclude ticket parsing,
GitHub access and the rest of fleet discovery.

Check the full caller before projecting those savings. In
[Stuff's matcher comparison](https://github.com/laputa-systems/stuff/commit/7574ca43195bf867b336581c115edbdfe7888a17),
250 calls over 100 synthetic pull requests each took a median of 0.68 CPU
seconds in total before the change and 0.66 afterwards on the same host
and release. The ranges overlap. Every title still needs parsing, and
these measurements establish no reliable speedup for the full matcher.

## Attribute work before rewriting it

```sh
xsht profile --json profile.json "$b" -- --rounds 20 --early
xsht trace --raw --trace-format jsonl --trace-file events.jsonl "$b" -- --rounds 2
```

Look for a complete profile, then compare calls and exclusive time by site.
The example has 20 calls to `overlaps` at the timed call site and one at
the correctness check. Use the trace's `source_span` and `definition_span`
to distinguish callers sharing a helper. Check for dropped events. Keep
traces private, use synthetic inputs and time ordinary runs separately.
Call counts alone cannot establish allocation volume or peak memory.

For a service, verify readiness and a real request before recording idle
PSS. Count caches on temporary filesystems separately. For example,
[Laputa's wired client](https://github.com/laputa-systems/laputa/commit/d49227125019a07b4a1cbc384fb6c08c0bd0c59c)
uses a prepared program across one exec. Running `make census-workstation`
with guest seed `633d379c7` on x86-64 recorded 153,421 KiB desktop PSS
with a bound lease, down from 159,399 KiB in the earlier integrated guest.
Preparing the program used about 2.8 MiB of storage on the host.
Warming only the CLI help path left the live client cold.

## When you find another pattern

Keep one runnable case with the application. Record the input distribution,
toolchain, platform, cache state, work counts and a counterexample.
Separate an application change from a missing library operation or runtime
cost. For repeatable source patterns add an example here and exercise the
typed rule against both the original and corrected consumer. Reserve
automatic edits for proven equivalence, including evaluation order, and
check that a second application makes no changes.
