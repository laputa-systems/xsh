# XSH

**One language for the programmable system.**

XSH is a statically checked systems programming language for the work between
native programs and the operating system: building software, managing machines,
running services, moving data, and automating development. It aims to make this
work as immediate as shell scripting and as tractable as ordinary typed code,
for humans and coding agents alike.

Today that work is scattered across shell, Python, JavaScript, Makefiles,
configuration formats and command-specific text protocols. XSH brings it into
one programming model: typed data and host operations, explicit process and
resource boundaries, checked effects, and tools that expose the structure of
programs rather than only their terminal output.

The larger experiment is [Laputa](https://github.com/laputa-systems/laputa):
a Linux system whose package manager, build recipes, init, installer and system
tools are written in XSH. The destination is a machine that can build,
configure, run, update and repair itself from one typed source tree.
XSH is usable independently of Laputa.

[Get started](docs/getting-started.md) · [The language tour](docs/user-tour.md) ·
[The stack and vision](docs/stack.md) · [Design](docs/DESIGN.md) ·
[For coding agents](docs/agent-context.md)

## Why XSH

- **Shell immediacy, without shell semantics.** Processes, argv, native paths,
  byte streams and structured data coexist without implicit word splitting or
  a shell hidden beneath the language.
- **Check before acting.** The whole program is type-checked before execution;
  fallible operations return results, and the checker tracks host effects.
  Execution uses verified indexed IR. These checks are not a sandbox or a
  guarantee that an operation will succeed.
- **Tools designed for both people and agents.** Discover the API, check
  programs without running them, test behavior, inspect syntax and trace
  execution. Structured interfaces make it possible to build on the tools
  without repeatedly parsing their presentation.
- **A language with an executable foundation.** Grammar and selected semantic
  definitions live in [Lean](formal/README.md), tied to implementation evidence.
  Formalization is ongoing; the entire runtime is not formally verified.
- **A small native substrate, a growing XSH userspace.** Put reusable host
  mechanisms below the language and express policy above them. Keep compilers,
  browsers, databases and other native engines where they belong.

## Beyond scripts

XSH is developed against real consumers, not just language demonstrations.

| Project | What it exercises |
| --- | --- |
| [Laputa](https://github.com/laputa-systems/laputa) | OS installation, package planning, builds, init, generation activation and recovery. An installed system has [built and booted its successor](https://github.com/laputa-systems/laputa/blob/master/docs/SELF-HOSTING.md). |
| [Buildlib](https://github.com/laputa-systems/buildlib) | Native XSH build graphs, verified acquisition, artifact packaging, tool installation and CI. Its shipped implementation no longer depends on Python. |
| [Stuff](https://github.com/laputa-systems/stuff) | Fleet policy, repository management, dependency inventories, upgrades and release engineering. |
| [usr](https://github.com/joshuarli/usr) | Host provisioning and developer/agent infrastructure, with an active migration toward XSH. |
| [XMCP](https://github.com/laputa-systems/xmcp) | MCP client and server library in XSH, including stdio and Streamable HTTP, without a Node or Python runtime. |
| [big-pile-of-xsh](https://github.com/laputa-systems/big-pile-of-xsh) | Protocol and data-format implementations, from PostgreSQL and NATS to Arrow and WebAssembly; a conformance and performance proving ground, not a claim of complete parity. |

These consumers expose gaps in the language and its runtime, and their fixes
flow back into XSH. Progress means deleting machinery and proving the result on
real workloads, not maximizing the number of lines written in XSH.

See [the stack](docs/stack.md) for the architecture, evidence, and direction.

## Install and run

Choose the `xsh` and `xsht` binaries for your platform from the
[release assets](https://github.com/laputa-systems/xsh/releases), rename them
to `xsh` and `xsht`, and put both in a directory on your `PATH`.
Make them executable with `chmod +x xsh xsht`.
The same releases carry `xshi`, the interactive shell; see its
[specification](docs/SPEC-INTERACTIVE.md). Its `fdu` command runs from the release's
`core` archive: for `xshi` in `PREFIX/bin`, unpack it in `PREFIX/lib/xsh`.

```bash
cat > hello.xsh <<'EOF'
print "hello from xsh"
EOF
xsh hello.xsh                 # prints: hello from xsh
xsht check hello.xsh          # type-check without running
```

`xsh` runs scripts. `xsht` provides `check`, `test`, `fmt`, `lint`, `trace`,
and `api`; run `xsht --help` for the complete reference and `xsht help COMMAND` for
command options.

Tool configuration lives in `xsht-config.ini`; run `xsht help config` for its
keys.

## Develop

Follow the [development setup](docs/DEVELOPMENT.md) to build and verify XSH.

## Learn

- [Getting started](docs/getting-started.md) walks through the discover,
  check, run loop and the mistakes the checker catches first.
- Agents that write XSH programs can load the compact
  [agent context](docs/agent-context.md).
- Porting a script? Start with the [shell](docs/shell-porting-guide.md),
  [Python](docs/python-porting-guide.md) or
  [TypeScript and JavaScript](docs/typescript-porting-guide.md) porting guide.
- Continue with the [user tour](docs/user-tour.md).
- [`docs/SPEC.md`](docs/SPEC.md) is the language contract.
- `xsht api summary` lists every standard module, method, and record;
  `xsht api api:fs.files` or `xsht api search:timeout` answers the rest.

## License

XSH is available under the [MIT License](LICENSE). This grant also covers the
XSH code at revision `a9b1734fa817c90c79a9cfc93c350408751c9e1e`.
Bundled third-party code retains its own licenses.
