# Agent Guide

XSH is a standalone scripting language, toolchain, and core command collection.
Before editing, read the [tour](docs/user-tour.md), nearest code and tests, and
the topic owner below. For capability or architecture work, apply the
[design principles](docs/DESIGN.md): keep the core/substrate small and make
userspace growth remove machinery rather than duplicate its responsibilities.

For Ubuntu bootstrap and default verification, see [Development](docs/DEVELOPMENT.md).
If you are porting Python, start with the [Python-to-XSH porting guide](docs/python-porting-guide.md)
and add any reusable lessons from your port.

## Commands and invariants

`make clean` removes this checkout’s build output in `./target`. It refuses symlinks and ordinary files at those paths.

- Build: `cargo dev build`; run the narrowest applicable check with `cargo dev gate PATH...`.
- Cargo steps of the dev tooling compile with Forge when it is installed; dist, coverage and the Release workflow stay on LLVM. See [Codegen backend](docs/DEVELOPMENT.md#codegen-backend).
- Run Linux verification with `cargo dev test linux` through `Dockerfile.test`; see [Testing](docs/TESTING.md) for manual commands and profiles.
- Native XSH tests own language behavior; Rust tests cover host boundaries the native harness cannot express.
- Process tests use verification or release binaries; reserve release for final and performance checks.
- Run one full native suite at a time; bound ad-hoc probes and clean up owned processes.
- Linux verification uses the pinned container and target flags.
- Edit generated-doc sources before `make docs`; update the SPEC when language behavior changes.
- Do not run formatters. `xsht lint --fix` may apply lint migrations; review each rule's fixes and commit them on their own.

## Topic owners

| Topic | Owner |
|---|---|
| language, OS, streams, JSON, interactive behavior | [SPEC](docs/SPEC.md), [interactive SPEC](docs/SPEC-INTERACTIVE.md) |
| native SSH and remote execution | [SSH](docs/ssh.md) |
| API signatures, commands, grammar and lints | `xsht api`, `xsht help COMMAND`, [grammar](formal/Xsh/Syntax/Grammar/Productions.lean), `xsht lint --list` |
| architecture, invariants, contribution and content tiers | [Architecture](docs/ARCHITECTURE.md) |
| design principles and syntax rationale | [Design](docs/DESIGN.md) |
| builds, test gates, profiles, platforms, generated docs | [Testing](docs/TESTING.md) |
| optimization levels, shipped product configuration, product sizes | [Release engineering](docs/RELENG.md) |
| tooling and configuration | [XSHT](docs/XSHT.md) |
| formatter policy | [XSHT-FMT](docs/XSHT-FMT.md) |
| core commands and system reporting | each applet's `--help`, its `##!` header in `core/` and its tests in `core/tests/`; [system report](docs/SYSTEM-REPORT.md), [btop](docs/BTOP.md) |
| substantial example and showcase programs | [Examples](examples/README.md), [Showcase](docs/SHOWCASE.md) |
| writing XSH programs (compact agent context, getting started) | [Agent context](docs/agent-context.md), [Getting started](docs/getting-started.md) |
| code mode authoring experiment | [bench/codemode](bench/codemode/README.md) |
| formal models and proof coverage | [Formal verification](formal/README.md) |
| all current and future work; Status is the resume point | [Roadmap](docs/roadmap.md) |
| performance baseline, inference evidence | [Testing](docs/TESTING.md#performance-baseline), [inference evidence](docs/PERFORMANCE-INFERENCE.md) |
| open work and design drafts | [TODO](TODO.md) |
| generated documentation sources | [Templates](docs/templates/), [generation commands](docs/TESTING.md) |
