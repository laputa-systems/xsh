# See XSH in action

A good systems language makes behavior easier to understand, not just shorter
to type. These demonstrations point to existing checked source and actual
consumer evidence rather than isolated marketing examples.

## 1. A CLI is a typed interface

[Source: largest files](snippets/tour/02-largest-files.xsh) ·
[Explanation](user-tour.md#running-a-script)

```sh
xsht check docs/snippets/tour/02-largest-files.xsh
xsh docs/snippets/tour/02-largest-files.xsh -- --help
xsh docs/snippets/tour/02-largest-files.xsh -- . --limit 3
xsh docs/snippets/tour/02-largest-files.xsh -- . --limit invalid
```

The same signature describes arguments, defaults, help and conversions.
The last invocation is rejected before the program traverses the directory.

## 2. Arguments are data, not shell text

[Source: argv](snippets/tour/04-argv.xsh) ·
[Explanation](user-tour.md#commands-and-argv)

```sh
xsh docs/snippets/tour/04-argv.xsh
```

A filename containing spaces remains a single argument. Explicit list
splicing supplies two flags and a quoted wildcard remains literal.
The snippet uses a harmless external program to print the actual boundaries.

## 3. Validate once, work with typed data

[Source: JSON services](snippets/tour/15-json-services.xsh)

```sh
xsh docs/snippets/tour/15-json-services.xsh
```

The program decodes a record collection, validates the external shape,
composes typed data and produces a report. A string where a port number was
expected is rejected at the data boundary rather than leaking into later code.

## 4. Effects and failure are visible

[Source: effects](snippets/tour/17-effects.xsh) ·
[Design](DESIGN.md)

```sh
xsht check docs/snippets/tour/17-effects.xsh
xsh docs/snippets/tour/17-effects.xsh
```

Pure computation and host operations have separate interfaces. The example
measures a scratch directory and declares an effect bound. Effects describe
what the script may do; they do not sandbox a subprocess.

[Source: scoped cleanup](snippets/tour/21-defer.xsh)

```sh
xsh docs/snippets/tour/21-defer.xsh
```

A deliberately missing file interrupts an operation; cleanup still runs.
The example reports what remains in its temporary directory.

## 5. Go beyond the snippets

| Workload | Read the implementation and evidence |
| --- | --- |
| Operating system inventory | [system-report](../core/system-report.xsh) |
| CPU time, waiting time and peak memory of one program | [workload](../core/workload.xsh) |
| Interactive system monitor with replay | [btop](../core/btop.xsh), [core commands](../core/README.md) |
| Source-tree analysis | [tokei](../showcase/tokei.xsh) |
| An MCP server with schema derived from a type | [XMCP example](https://github.com/laputa-systems/xmcp/blob/main/examples/greeter.xsh) |
| Real C and C++ build graphs | [Buildlib](https://github.com/laputa-systems/buildlib) |
| A running OS that builds and rolls back its successor | [Laputa self-hosting drill](https://github.com/laputa-systems/laputa/blob/master/docs/SELF-HOSTING.md) |
| External protocol qualification and performance comparisons | [BPOX](https://github.com/laputa-systems/big-pile-of-xsh) |

The snippets above come from the language tour's existing checked corpus.
Use the [tour](user-tour.md) for exact expected output and platform notes.
Use each downstream project's evidence for the scope of its claims.
