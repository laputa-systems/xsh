# Trailing blocks passed to library functions

Status: rejected 2026-12-23 for cleanup, transactions and polling by its own
[consumer gate](#consumer-gate-result-2026-12-23); not decided for libraries designed around blocks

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

## What to use today

- To make cleanup impossible to forget, keep `acquire` private and export one
  function that takes a named callback and a context value.
- `defer` and `with` cover the other cases.

## Decision

Rejected for cleanup, transactions and polling, the only uses the three programs measured.

Not decided for libraries designed around blocks. Reopen with a paper study of such a library,
compared with its best form in today's XSH.
