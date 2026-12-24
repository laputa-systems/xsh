# Trailing blocks passed to library functions

Status: rejected, on 2026-12-23 for cleanup, transactions and polling, and on
2026-12-24 for libraries that describe something

## Summary

A call could take a block after its arguments, and the library function would
decide when to run it, as in Kotlin. The idea was tested during the
[comparison with Blood](../roadmap.md#status), for libraries that own cleanup,
transactions or polling and should not depend on the caller to finish a step.

## Consumer gate result (2026-12-23)

Three real programs were written three ways: as they are, in the best XSH
available today, and with a block passed to a library function. The change is
counted against today's best form.

| Program | Lines changed by blocks |
| --- | --- |
| Buildlib's `tool_install.xsh` | +13 |
| Laputa's `backup_quiesce.xsh` | 0 |
| The Boxes engine with its receipts | +17 |

Cleanup, transactions and polling are only 3 to 4% of each program, so there is
little for the feature to remove.

It also adds a hazard. A `return Ok(x)` inside a transaction block would roll
back silently.

## Libraries that describe something (2026-12-24)

In such a library the block builds a description, as in a Kotlin or Blood user
interface. Two real descriptions were written the same three ways and counted
in tokens. Blocks are again compared with today's best form.

| Description | Today | Best of today | With blocks |
| --- | --- | --- | --- |
| Stuff's lint tasks for Buildlib's `task_runner` | 334 | 247 | 231 |
| Laputa's Alpine web host for `xinfra` | 254 | 223 | 215 |

Default arguments give most of the gain. Blocks remove 4 to 6% more, and the
study had asked for a quarter. Nesting also cannot say that one step belongs to
two tasks, or that one file needs two other resources, so names stay necessary.
A block that adds to its parent would need a value that changes behind the
caller's back. The [lab page](https://github.com/joshuarli/lab/blob/master/lab/evidence/refresh/2026-12-24-block-libraries.md)
has the method.

## What to use today

- To make cleanup impossible to forget, keep `acquire` private and export one
  function that takes a named callback and a context value.
- `defer` and `with` cover the other cases.
- A description is a list of values from functions with default arguments.
  `collect { yield … }` adds conditions and loops.

## Decision

Rejected for both uses, on the consumers that exist. The 25% that the study
asked for was a high bar, so read this as "not yet needed", not as proof that
blocks never pay. Reopen for a fleet library whose items form a real tree
without names, or when two libraries need `collect` in most of their calls.
