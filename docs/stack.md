# XSH: the stack and vision

XSH is the programmable layer of a vertically integrated computing stack.
Its purpose is to make the work of composing, building, operating and evolving
systems a single typed programming discipline, equally accessible to people and
coding agents. It is also a standalone language: adopting XSH does not require
adopting the rest of Laputa.

This is an architectural map, not a language specification or authorization for
new work. The [charter](charter.md) owns direction, the [roadmap](roadmap.md)
owns approved work, and [Stuff's north star](https://github.com/laputa-systems/stuff/blob/main/docs/north-star.md)
owns the broader system destination.

## The problem

A conventional system has many independently designed glue layers: a shell for
processes, Python for structured data, Make and other DSLs for build graphs,
YAML for configuration, service definitions for lifecycle, and TypeScript or
Python SDKs for agent integrations. The boundaries between them are often text
or ad hoc schemas. Every extra interpretation layer is another dependency,
failure mode, bootstrap problem and context burden for a human or agent.

XSH explores a different arrangement. The same values, control flow, error
model, host APIs and tooling can carry an operation from inspecting its inputs
to planning, executing, testing and explaining it. Native programs still do
specialized work; XSH coordinates them. The goal is architectural subtraction,
not a universal rewrite.

## Layers

| Layer | Role | Where to look |
| --- | --- | --- |
| Language and formal foundations | Inferred types, typed paths, results, effects, control flow and resource semantics; executable definitions and proofs | [Design](DESIGN.md), [Lean project](../formal/README.md), [definition migration](../formal/SPEC-PLAN.md) |
| Compiler and runtime | Parsing, semantic analysis, indexed IR verification and evaluation; native host mechanisms, structured observation and resource management | [Architecture](ARCHITECTURE.md) |
| Toolchain | Checking, API discovery, tests, linting, formatting, tracing and the interactive shell | [Tour](user-tour.md), [agent context](agent-context.md), [interactive spec](SPEC-INTERACTIVE.md) |
| XSH userspace | Core commands, reusable modules, scripts and domain libraries; policy expressed in the language rather than in duplicated native intrinsics | [core](../core), [stdlib](../stdlib), [showcase](SHOWCASE.md) |
| Build and release | Typed task and artifact graphs, verified inputs, release gates and tool installs | [Buildlib](https://github.com/laputa-systems/buildlib), [Freight experiment](https://github.com/laputa-systems/freight) |
| Operating system | Package manager, package recipes, installer, system tools, init and immutable generations | [Laputa](https://github.com/laputa-systems/laputa) |
| Fleet and developer infrastructure | Repository operations, host provisioning, dependency policy, developer and agent orchestration | [Stuff](https://github.com/laputa-systems/stuff), [usr](https://github.com/joshuarli/usr) |
| Protocol and agent ecosystem | Reusable MCP client/server and ambitious protocol/data implementations that drive language improvements | [XMCP](https://github.com/laputa-systems/xmcp), [BPOX](https://github.com/laputa-systems/big-pile-of-xsh) |

Under the runtime, the primary target is Linux on amd64 and arm64. Musl is the
production baseline and fallback, Crabc the strategic native libc, and
Asterinas a strategic but not yet qualified XSH platform. Apple Silicon macOS is
a secondary target. See [platform policy](ARCHITECTURE.md#platform-policy) for
exact support boundaries.

## Why coding agents matter

The premise is not that agents need a new syntax to generate. It is that agents
need a better substrate on which to act and reason.

- **Discovery:** the toolchain exposes API signatures and language metadata;
  an agent can query its installed version rather than guess a method.
- **Feedback before effects:** static checking catches invalid programs before
  execution. Explicit process forms and tracked effects make host interactions
  legible. Host effects do not themselves enforce isolation of native children.
- **Composable observations:** structured host data, diagnostics, traces and test
  tooling enable higher-level automation without render-and-reparse loops.
- **Stable semantics:** Lean definitions, implementation conformance evidence
  and native tests give changes a checkable contract. Proofs about models are
  not automatically proofs about the Rust implementation.
- **A shorter path from intent to operation:** one language can express a CLI,
  a typed plan, its execution and its tests. Libraries and native engines remain
  available when they are the right boundary.

For writing programs, use [agent context](agent-context.md), the
[porting guides](../README.md#explore) and the installed toolchain. For work on
XSH itself, start with [AGENTS.md](../AGENTS.md).

## Evidence: the loops already closing

- [Laputa self-hosting](https://github.com/laputa-systems/laputa/blob/master/docs/SELF-HOSTING.md):
  an installed system builds, activates and rolls back a successor. This is a
  pinned-input generation feedback loop, not a complete from-source bootstrap
  of every package.
- [Buildlib](https://github.com/laputa-systems/buildlib): the shipped library
  moved from Python to XSH; its own native tests exercise artifact, filesystem
  and task-graph contracts.
- [Fleet roadmap](https://github.com/laputa-systems/stuff/blob/main/docs/roadmap.md):
  Stuff and usr adopted the shared typed Git module, removing wrappers. The
  broader migration from Python, TypeScript, shell and Make is ongoing.
- [XMCP](https://github.com/laputa-systems/xmcp): client and server protocol
  machinery runs on XSH without Node or Python. Its own parity and qualification
  reports delimit coverage.
- [BPOX](https://github.com/laputa-systems/big-pile-of-xsh): native
  implementations exercise real protocol interoperability, codecs, data
  structures and runtime performance against pinned external oracles.
- [Formal project](../formal/README.md): grammar and selected behavioral
  definitions have concrete conformance machinery and proofs. The coverage
  ledger records exactly what is established.

## Where this goes

The north star is a machine whose programmable system layer is one typed XSH
source tree: its builds, package composition, configuration, service lifecycle,
updates and recovery. Changes become checked generations with explicit
activation and rollback instead of arbitrary mutation. Buildlib owns the build
graph, Laputa owns system composition and activation, and XSH supplies their
shared programming substrate.

Outside the OS, the same model extends to developer tools and agent
integrations. The long-term opportunity is to replace whole categories of
incidental glue, not simply to port existing scripts one at a time.

This is a direction rather than a feature inventory. Current priorities are
stabilization, real consumer qualification and consolidation; native compilation
and further migrations follow the [roadmap](roadmap.md). XSH is not a POSIX shell
compatibility implementation, a universal application runtime, or an attempt to
reimplement every native program. A browser, compiler or database is a useful
engine; a separate parser that exists only to connect two owned components is
a candidate for deletion.

The broader [fleet stack](https://github.com/laputa-systems/stuff/blob/main/docs/stack.md)
maps the toolchains, native libraries, distribution infrastructure and
applications that complete this picture.
