# Agent Guide

XSH is a standalone statically checked systems language, toolchain, and core command collection. Its broader purpose is to unify programmable userspace: builds, configuration, services, system operations, developer tools and agent integrations around typed values and legible effects. Read [the stack and vision](docs/stack.md) for the architecture, real consumers and boundaries.

Agents using XSH in another project can start with the [XSH skill](skills/xsh/SKILL.md).
Read the [XSH Charter](docs/charter.md) before design or priority decisions.

For fleet-owned work, read the [Fleet Creed](https://github.com/laputa-systems/stuff/blob/main/docs/charter.md):
**Own the stack. Kill needless machinery. Prove it where it runs.**

Before editing, read the [tour](docs/user-tour.md), nearest code and tests, and
the topic owner below. For capability or architecture work, apply the
[design principles](docs/DESIGN.md): keep the core/substrate small and make
userspace growth remove machinery rather than duplicate its responsibilities.

For Ubuntu bootstrap and default verification, see [Development](docs/DEVELOPMENT.md).
Start with the [Rust](docs/rust-porting-guide.md), [shell](docs/shell-porting-guide.md), [Python](docs/python-porting-guide.md) or
[TypeScript and JavaScript](docs/typescript-porting-guide.md) porting guide
and add any reusable lessons from your port.

## Commands and invariants

`make clean` removes this checkout’s build output in `./target`. It refuses symlinks and ordinary files at those paths.

- Build: `cargo dev build`; run the narrowest applicable check with `cargo dev gate PATH...`.
- Cargo steps of the dev tooling compile with Forge when it is installed; dist, coverage and the Release workflow stay on LLVM. See [Codegen backend](docs/DEVELOPMENT.md#codegen-backend).
- Linux amd64/arm64 is Tier 1, Asterinas a strategic Tier 1 target and macOS arm64 Tier 2; Tier 2 never constrains Tier 1 design or performance, macOS benchmarks are never authoritative, and glibc is out of scope. See [Platform policy](docs/ARCHITECTURE.md#platform-policy).
- Linux `dist` products link Crabc from `dev/crabc.lock`; `XSH_LIBC=musl` builds the stock musl fallback, and every other build links musl. See [C library](docs/RELENG.md#c-library).
- `.niceforge/` holds the Niceforge lint gate, which cannot yet be sealed; see [Niceforge](docs/DEVELOPMENT.md#niceforge).
- Run Linux verification with `cargo dev test linux` through `Dockerfile.test`; see [Testing](docs/TESTING.md) for manual commands and profiles.
- Native XSH tests own language behavior; Rust tests cover host boundaries the native harness cannot express.
- Process tests use verification or release binaries; reserve release for final and performance checks.
- Bug fixes and features merge on green Test and Lint. Do not hold them for performance gates or benchmarks; measure only when the change's purpose is performance, and file a suspected regression in `work/tickets/`.
- Publish a release from a green commit without waiting for hosted runners when they are busy: [Publish a release](docs/RELENG.md#publish-a-release).
- Do not open a PR for each small change. Every PR runs the full hosted suite, and those queued runs delay every other change and the releases. Collect finished small changes on one integration branch, keep one commit for each, and open one PR for the batch. A change gets its own PR only when it is large, needs the owner's decision, or repairs a red master. When a batch includes a change that already has a PR, cancel that PR's runs and let the batch close it.
- Keep master green. A PR whose own tests fail stays out of a batch and gets a comment naming the failure; it does not hold the other PRs. A test that fails intermittently on master gets a ticket with its failure and an owner the same day, rather than blocking merges.
- Run one full native suite at a time; bound ad-hoc probes and clean up owned processes.
- Linux verification uses the pinned container and target flags.
- Edit generated-doc sources before `make docs`.
- Nothing in XSH is defined in prose. A language or tool rule lives in Lean (`formal/Xsh/`) or in code with a test that ties it to the implementation; when behavior changes, change that definition. Read the definition, not a summary of it. Until its section moves ([plan](formal/SPEC-PLAN.md)), a `docs/SPEC.md` section still describes current behavior: correct it in place, but do not add rules to it or to any other document. `dev/prose.xsh` lists the markdown files that may exist and fails the Lint job on a new one, on rule language in a prose page, or on a normative document that grows.
- Do not run formatters. `xsht lint --fix` may apply lint migrations; review each rule's fixes and commit them on their own.

## Topic owners

| Topic | Owner |
|---|---|
| language definition | Lean in [formal/Xsh](formal/Xsh): grammar and lexer in [Syntax/Grammar](formal/Xsh/Syntax/Grammar) ([guide](formal/README.md#grammar)); what has moved and what has not is in [SPEC-PLAN](formal/SPEC-PLAN.md) |
| language, OS, streams, JSON, interactive behavior not yet in Lean | [SPEC](docs/SPEC.md), [interactive SPEC](docs/SPEC-INTERACTIVE.md), shrinking section by section |
| which documents may hold prose, and which are on their way out | `dev/prose.xsh` |
| native SSH and remote execution | [SSH](docs/ssh.md) |
| API signatures, commands, grammar and lints | `xsht api`, `xsht help COMMAND`, [grammar](formal/Xsh/Syntax/Grammar/Productions.lean), `xsht lint --list` |
| platform tiers, C library standing, Tier 2 limits | [Platform policy](docs/ARCHITECTURE.md#platform-policy) |
| architecture, invariants, contribution and content tiers | [Architecture](docs/ARCHITECTURE.md) |
| design principles and syntax rationale | [Design](docs/DESIGN.md) |
| builds, test gates, profiles, platforms, generated docs | [Testing](docs/TESTING.md) |
| optimization levels, shipped product configuration, product sizes, publishing a release | [Release engineering](docs/RELENG.md) |
| tooling and configuration | `xsht help COMMAND`, `xsht help config` |
| formatter policy | [XSHT-FMT](docs/XSHT-FMT.md) |
| core commands and system reporting | each applet's `--help`, its `##!` header in `core/` and its tests in `core/tests/`; `xsh core/system-report.xsh -- --help`, `xsh core/btop.xsh -- --help` |
| substantial example and showcase programs | [Examples](examples/README.md), [Showcase](docs/SHOWCASE.md) |
| writing XSH programs (compact agent context, getting started) | [Agent context](docs/agent-context.md), [Getting started](docs/getting-started.md) |
| code mode authoring experiment | [bench/codemode](bench/codemode/README.md) |
| formal models and proof coverage | [Formal verification](formal/README.md) |
| all current and future work; Status is the resume point | [Roadmap](docs/roadmap.md) |
| performance baseline, inference evidence | [Testing](docs/TESTING.md#performance-baseline), [inference evidence](docs/PERFORMANCE-INFERENCE.md) |
| open work and design drafts | [work/tickets](work/tickets) |
| generated documentation sources | [Templates](docs/templates/), [generation commands](docs/TESTING.md) |
