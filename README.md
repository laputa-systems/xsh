# XSH

**Program the system, not the glue.**

XSH is a statically checked language for building and operating computing
systems. Processes, files, structured data, build graphs, service lifecycles
and agent tools can share one programming model instead of a stack of shell,
Python, JavaScript, Make and configuration DSLs.

The ambition is a programmable userspace: a machine that builds, configures,
runs, updates and repairs itself from one typed source tree. That machine is
[**Laputa**](https://github.com/laputa-systems/laputa). XSH is its language,
and works independently of it.

[Get XSH](#get-started) · [See it in action](docs/demos.md) ·
[Language tour](docs/user-tour.md) · [The vision](docs/stack.md) ·
[Agent skill](skills/xsh/SKILL.md)

## The proof is in the system

| | What already exists |
| --- | --- |
| **An OS that builds its successor** | An installed Laputa Developer system has rebuilt XSH, built a successor generation, booted it and rolled back. The Workstation drill also passed all seven boots. [Self-hosting evidence](https://github.com/laputa-systems/laputa/blob/master/docs/SELF-HOSTING.md) |
| **Build infrastructure without Python** | Buildlib's shipped implementation is XSH: verified inputs, build graphs, safe extraction, artifact packaging, tool installation and CI orchestration. [Buildlib](https://github.com/laputa-systems/buildlib) |
| **Agent protocols without Node.js or Python** | XMCP implements MCP clients and servers over stdio and Streamable HTTP with the XSH runtime. [XMCP](https://github.com/laputa-systems/xmcp) |
| **Fleet automation in its own language** | Stuff and usr manage repositories, releases and hosts; both have adopted XSH's shared typed Git module. [Stuff](https://github.com/laputa-systems/stuff) · [usr](https://github.com/joshuarli/usr) |
| **Eight ambitious interoperability projects** | NATS, Arrow, gRPC, PostgreSQL, Wasm, CRDTs, iCalendar and H3 drive runtime development with native tests and external oracles. [big-pile-of-xsh](https://github.com/laputa-systems/big-pile-of-xsh) |

These are concrete consumers, not a claim that every migration or protocol is
complete. Laputa's successor drill uses pinned inputs, rather than bootstrapping
every package from source.

## What makes XSH different

**Check before acting.** The checker sees the whole program before execution.
A bad type at the end of a deployment script does not let its first operation
run. Fallible operations return results, and the checker tracks host effects.

**Compose values, not transcripts.** Native paths, process results, streams,
records, JSON and host observations are values. Arguments retain their
boundaries; no implicit word splitting or hidden shell. Command output is
presentation, not the interface between XSH components.

**Make effects legible.** Pure computation is separate from host operations.
Scoped resources, cleanup, retries, timeouts and bounded parallel work are
part of the programming model. Effect checking is not process confinement.

**Give agents a real toolchain.** Discover exact APIs with `xsht api`, check
without executing, run tests and inspect structured traces. A coding agent
does not have to guess signatures or scrape diagnostic text for every task.

**Define the language in executable terms.** Grammar and selected semantic
definitions live in [Lean](formal/README.md); the implementation checks and
verifies indexed IR before evaluation. Proof coverage is explicit, not a
claim that the whole runtime is formally verified.

**Keep native engines, delete incidental machinery.** XSH is the layer that
connects compilers, browsers, databases and the operating system. Reuse native
mechanisms below the language; put system policy and reusable orchestration
above them.

[Demonstrations and runnable source](docs/demos.md) ·
[Design rationale](docs/DESIGN.md) · [Architecture](docs/ARCHITECTURE.md)

## Get started

### With a coding agent

Give your agent this prompt:

```text
Set up XSH from https://github.com/laputa-systems/xsh.
Read skills/xsh/SKILL.md and docs/stack.md. Use the installed
xsht API reference to write, check and test a small real tool.
```

The [skill](skills/xsh/SKILL.md) points to the version-aware language reference,
release acquisition, examples, porting guides and verification workflow. It is
for using XSH in any project, not only contributing to the compiler.

### From a terminal

Choose the `xsh` and `xsht` binaries for your platform from the
[release assets](https://github.com/laputa-systems/xsh/releases), rename them
to `xsh` and `xsht`, and put both in a directory on your `PATH`.
Verify the downloaded assets against their published checksums before renaming
or executing them. Make them executable with `chmod +x xsh xsht`.
`xsh` is also the interactive shell when it is started as `xshi`: put a link with
that name beside it (`ln -s xsh xshi`), and see its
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

## Explore

| I want to… | Start here |
| --- | --- |
| Learn XSH | [Getting started](docs/getting-started.md) and [language tour](docs/user-tour.md) |
| See real programs | [Demonstrations](docs/demos.md), [examples](examples), [core commands](core), [showcase](docs/SHOWCASE.md) |
| Port existing code | [Rust](docs/rust-porting-guide.md), [Shell](docs/shell-porting-guide.md), [Python](docs/python-porting-guide.md), [TypeScript / JavaScript](docs/typescript-porting-guide.md) |
| Write XSH with an agent | [Agent skill](skills/xsh/SKILL.md) and [language context](docs/agent-context.md) |
| Keep XSH code fast | [Performance guide](docs/performance-guide.md) |
| Understand the larger project | [Stack and vision](docs/stack.md), [charter](docs/charter.md), [fleet north star](https://github.com/laputa-systems/stuff/blob/main/docs/north-star.md) |
| Inspect language definitions | [Lean project](formal/README.md), [remaining specification](docs/SPEC.md), `xsht api summary` |
| Contribute to XSH | [Development setup](docs/DEVELOPMENT.md), [AGENTS.md](AGENTS.md), [roadmap](docs/roadmap.md) |

**Current focus:** stabilization, consumer qualification and removing redundant
first-party glue. Linux amd64 and arm64 are primary targets; Apple Silicon
macOS is secondary. Native compilation and broader formal coverage remain
roadmap work. See the [platform policy](docs/ARCHITECTURE.md#platform-policy).

## License

XSH is available under the [MIT License](LICENSE). This grant also covers the
XSH code at revision `a9b1734fa817c90c79a9cfc93c350408751c9e1e`.
Bundled third-party code retains its own licenses.
