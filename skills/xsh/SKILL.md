---
name: xsh
description: Write, port, check, test and debug programs in XSH, the statically checked systems language for typed OS operations, build graphs, automation, services and agent tooling. Use for .xsh files, XSH CLI/API questions, or migrations from shell, Python, Make and JavaScript.
---

# XSH

XSH is a standalone language for the programmable system, not a POSIX shell
dialect. It combines typed host operations and process composition with
checked effects, explicit failures and a structured toolchain. Read the
[stack and vision](../../docs/stack.md) for its architectural purpose.

## Acquire the language

1. Inspect the project's existing XSH pin and tool acquisition instructions
   first. Reuse those rather than silently changing the version.
2. Otherwise select the matching `xsh` and `xsht` assets from a single
   [release](https://github.com/laputa-systems/xsh/releases). Verify the
   published SHA-256 checksums, install in a user-controlled directory, and
   make the binaries executable. Linux amd64/arm64 and Apple Silicon macOS
   are the normal targets.
3. Read [agent-context.md](../../docs/agent-context.md) for current idioms.
   Read [High Performance XSH](../../docs/high-performance-xsh.md) before writing or porting a workload.
   Query the installed toolchain for exact syntax and API signatures; a
   checkout's documentation may describe a different revision.

## Workflow

```sh
xsht api summary
xsht api search:WORDS
xsht api api:fs.walk
xsht api method:Path.write_atomic
xsht check main.xsh
xsht test
xsh main.xsh -- ARGUMENTS
```

Use `xsht help COMMAND` for the installed tool's exact options.
The check step does not run the script. Before running a program that changes
host state, review its effects, inputs and intended scope. Prefer temporary
fixtures and a plan-only mode for initial tests.

## Authoring

Count repeated work at the caller. When a caller needs only a yes or no,
consider returning on the first match. Preserve error and effect order.
Profile the real entry point before changing data structures. Keep the
reproducer with the change and add reusable results to the guide.

- Start from the [tour](../../docs/user-tour.md) or a tested
  [example](../../examples/README.md), not guessed shell syntax.
- Use native typed operations and records when available. Keep command
  arguments explicit; `run` does not invoke a hidden shell.
- Model failure and cleanup explicitly. Check decoded external data before
  consuming it. Keep presentation at the CLI boundary.
- Separate pure decisions from host interaction and write tests for both
  successful and failing paths. Use structured diagnostics and traces to
  investigate behavior rather than adding incidental parsers.
- Preserve the caller's behavior when porting. Read the
  [shell](../../docs/shell-porting-guide.md),
  [Python](../../docs/python-porting-guide.md) or
  [TypeScript](../../docs/typescript-porting-guide.md) guide as appropriate.
- Report unsupported behavior instead of inventing APIs. Consult the
  [language contract](../../docs/SPEC.md) and
  [formal definitions](../../formal/README.md) when needed.

For work on XSH itself, read the repository's [AGENTS.md](../../AGENTS.md),
including its separate rules for automated tooling and documentation.
