# Contexts

Each XSH condition puts one context file before the task. The task section, the task's
API facts, and the run instructions are identical across XSH conditions; only this file
varies. The historical TypeScript arm has no context file. The Luna development
plan uses [a separate TypeScript aid](typescript-sx.md) and keeps the historical
conditions intact. Its XSH arm, `xsh-luna`, reads `luna.md`.

| File | Condition | Status |
|---|---|---|
| `baseline.md` | `xsh-baseline` | Current documentation, frozen before any scored call |
| `candidate.md` | `xsh-candidate` | The compact guide written before the first development run |
| `revised.md` | `xsh-revised` | The one evidence-driven revision |
| `selected.md` | `xsh-selected` | The guide selected on development evidence, frozen before held-out runs |
| `luna.md` | `xsh-luna` | `selected.md` plus prefix `!`, labeled-argument and reserved-keyword lines from Luna and HY4 development failures; frozen by digest in `preregistration.json` |
| `luna-2.md` | `xsh-luna2` | `luna.md` plus verified lines for the habits behind explore-split failures (conversions, built-in type names, removed error forms, `try` results, option values, mixed `and`/`or`); measured on the explore split only |
| `luna-3.md` | `xsh-luna3` | `luna-2.md` plus `Map.get` returning a `Result`, the predeclared `args`, and slicing a `Str` instead of indexing it, from the `luna-2` explore run; explore split only |
| `luna-4.md` | `xsh-luna4` | `luna-3.md` plus binding a failing call's `Result` without `try`, `run.capture` without `try` for output, and map destructuring names, from the first explore runs on `659195fe`; explore split only |
| `luna-5.md` | `xsh-luna5` | `luna-4.md` plus `Err(e)` binding `Error`, `use svc` before `svc.NAME`, `@job.argv` rejected, and `on (` on the `retry` line, from the `luna-4` explore run; explore split only |
| `luna-6.md` | `xsh-luna6` | `luna-5.md` plus which calls return a `Result` (`?`, `?.`, `??` and `Ok`/`Err` arms apply only to those; `Path.relative_to` and `-> T` procs do not), print of a bound name, and `]` closing a type argument, from the `pre2` matrix failures; explore split only |
| `luna-7.md` | `xsh-luna7` | `luna-5.md` with the module-name rule as the checker now has it (a binding may take a module's name when its scope does not read the module) and the `?` a nested scope tail needs, from the `pre2` matrix and explore-7 failures; the `pre3` registration |
| `luna-8.md` | `xsh-luna8` | `luna-7.md` trimmed for the `lang/conventional` branch toolchain: drops the lines the branch makes unnecessary (module and keyword names, built-in type names, `and`/`or` parentheses, redundant parentheses, bare `print` names, `try` on an expression, `_ =>`, unwrapping `try run.capture`, `for {key, value}` names); exploratory, branch only |
| `luna-9.md` | `xsh-luna9` | `luna-8.md` for the round 2 branch toolchain: `exit N if` parses, so the line saying it does not is replaced by the form; exploratory, branch only |

`bench/codemode/codemode context` rebuilds `baseline.md` from its rule and fails if the
committed file differs. It checks `selected.md` against the held-out manifest and
prints the SHA-256 and size of each context. The published `docs/agent-context.md`
may evolve after selection; the command reports whether it still matches the frozen
context. Run `cargo dev docs check` to verify the published generated guide.

## Baseline selection rule

`baseline.md` is built mechanically by `harness/contexts.py` from the lane base
`ded677340` and the `xsht` frozen at that base. The current toolchain is newer, so
`context` reproduces `baseline.md` only on the historical toolchain pinned at `1f6157832`:

1. The output of `xsht api` with no selector, the toolchain's own getting-started text,
   verbatim in a `text` block.
2. The output of `xsht api language:core`, the language rules, verbatim in a `text`
   block.
3. The tour, `docs/user-tour.md` at the lane base: its introduction and every `##`
   section that teaches a general language or scripting facility, in tour order and
   verbatim, with HTML comments removed and every heading outside code blocks demoted
   one level. Included: Running a Script; Values at a Glance; Commands and argv; Paths;
   Errors, Results, and `?`; Environment Variables; Records, Lists, and Maps; Streams and
   Pipelines; JSON Boundaries; Effects; Functions and Inference; Concurrency: Fan Out,
   Collect; Cleanup with `defer` (with its config-editing subsection); Timeouts and
   Retries; A Real Program; Project Layout; Where to Go Next. Excluded, because each
   teaches one domain module or a tool rather than the language: Host State Without
   Scraping Text, Signals and Cancellation, Archives, Rendering Config from a Template,
   Testing, Formatting and Linting.

The rule was fixed before any model output was seen. A task that needs a module the rule
excludes receives that module's exact entries through its task facts, as every XSH
condition does.

## Task facts

Every XSH condition receives, per task, the output of
`xsht api --strict SELECTOR...` for the task's `xsh_api` selectors, and for a shared
task the exported declarations of its generated `svc` module with the service's
behavior notes. The selectors name the standard-library functions, methods, records and
language items the task's XSH reference calls or relies on at its boundaries. The
TypeScript arm receives the Node.js built-in modules its reference imports
(`ts_modules`), and for a shared task the generated `svc.mts` declarations and the same
behavior notes.
