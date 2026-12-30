# Porting Rust to XSH

Start with a real caller. Find the smallest operation with observable inputs
and outputs. If an existing XSH module already does it, test that module
against the caller before writing another implementation.

## Keep the Rust implementation runnable

Pin the source revision, toolchain, feature flags, platform and fixtures.
Record the bytes, errors and side effects a caller can observe. Give both
implementations the same inputs. A round trip through your own encoder and
decoder can hide a mistake that they share.

For example, the [Stats agent](https://github.com/joshuarli/stats/blob/33529cf2ea7a187cb1d3ae87df1d3f8c65f98825/agent/src/wire.rs)
uses unsigned 64-bit sequence numbers. Its receiver can reject a particular
sample. Rounding an ID could make the agent discard the wrong sample.

## Preserve the range on the wire

XSH's signed `Int` cannot hold every Rust `u64`. The
[Stats pilot](https://github.com/joshuarli/stats/tree/33529cf2ea7a187cb1d3ae87df1d3f8c65f98825/packages/xsh-wire)
accepts canonical decimal strings and does the arithmetic in two 32-bit
parts. That keeps the intermediate values in range. When the encoder shifts
right by seven bits, the bottom seven bits of the high part enter the top
of the low part. Each output byte except the last sets the continuation bit.

Run this example with `xsh docs/snippets/guide/13-rust-port.xsh`.

```xsh
{{.guide.rust_port.source}}
```

The maximum ID occupies ten bytes in the
[acknowledgment fixture](https://github.com/joshuarli/stats/blob/33529cf2ea7a187cb1d3ae87df1d3f8c65f98825/fixtures/v2/frames/acks/u64-max-seq.sta2).
The example prints just those bytes.

```text
{{.guide.rust_port.output}}
```

In the pinned Stats checkout run `cd packages/xsh-wire && xsht test`.
The acknowledgment test compares complete frames and checks the reason for
each rejection. Preserve repeated sequence numbers when comparing a reply
with a batch. A set would lose the number of times a sequence was sent.
The separate CPU batch encoder covers only part of the upload format.

## Move one responsibility at a time

| Rust boundary | Check in XSH |
| --- | --- |
| Structs and enums | Use typed records and explicit variants. Test missing, extra and unknown fields at the wire boundary. |
| `Result` and `Option` | Propagate failures with `?`. Preserve absence separately when a missing value is valid. |
| `Drop`, files and tasks | Scope cleanup with `defer` or a resource API. Test failure, cancellation and child shutdown. |
| OS bindings or a measured hot loop | Keep a narrow native operation when required. Record the missing capability or performance threshold and its caller. |

## Switch the caller

Check the pinned XSH tools on each supported platform. Compare release builds
on the same input and hardware. Include cold startup, steady throughput,
peak memory and deployment size. For a daemon, include idle use and restart
recovery. See the [performance guide](performance-guide.md).

Exercise a real consumer and its rollback before changing the default.
Once the last caller switches, remove the old dispatch, dependencies, builds
and release artifacts. Keep an independent test oracle where it still detects
regressions. Record which production obligations actually disappeared.
