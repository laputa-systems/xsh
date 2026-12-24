# One `$` interpolation instead of `f` and `fp`

Status: rejected 2026-12-24

## Question

Command words insert values with `$name` and `${expr}`. Text and paths use
`{expr}` in `f"..."` and `fp"..."`. Should every ordinary string and `p"..."`
insert with `$`, as in Blood, so that both prefixes can go?

## Decision

No. The one form would still mean different things in different places:

- A `Path` inserted into a command word keeps its exact bytes. Inserted into
  text it becomes display text, which can lose bytes. Both would be `$path`.
- A plain string may be used where a `Path` is expected, because every byte is
  one the author wrote. A string that inserts a value cannot. Without a prefix,
  adding `$name` would change what the string may be used for.
- `r`, `rx`, `b`, `g` and `e` strings would still insert nothing.

## What the fleet shows

In 2,056 files of Stuff, Buildlib, Laputa and usr, a tool would rewrite 23,265
`f` and 16,705 `fp` strings, and escape `$name` or `${` in 357 others. No old
string would change silently. New ones could: most of the 357 are shell,
Dockerfiles or GraphQL, where a forgotten `r` would insert an XSH value.

Authors seldom confuse the forms. Of 409 agent programs that failed, 12 made
one of the mistakes that a single form might prevent.

The gain is real for text with many braces: `f"groups={{{object}}}"` would be
`"groups={$object}"`. It does not outweigh the rest.

## Reopen when

- failed programs often confuse the two forms; or
- someone shows that an `f"..."` can become a `Path` where one is expected and
  keep path bytes. That could retire `fp` alone. It is untested.

The [lab page](https://github.com/joshuarli/lab/blob/master/lab/evidence/refresh/2026-12-24-interpolation.md)
has the counts and the method.
