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

Do this only where a value above 2^63 - 1 is real. An ID that another program
chose needs it. A byte counter or a number of seconds since boot does not:
keep it as `Int` and have the parser refuse what does not fit, so that it is
missing rather than wrong. Name the inputs you give up in a test.

## Replace the program's structure, not only its functions

The [Linux agent of Stats](https://github.com/joshuarli/stats/tree/88633c2d607d2e50996b419deb23b195c1320dde/packages/xsh-wire)
is a complete port of a small Rust daemon. Little of the Rust structure
survived, because XSH already provides what much of it built.

| In the Rust agent | In the XSH agent |
| --- | --- |
| A sampler thread and an upload thread that share `Arc<Mutex<Queue>>` | One loop with a deadline for each job. A slow upload can delay a sample, so bound its timeout. |
| A pipe, atomics and a signal handler that wake a sleeping thread | `unix.signal_setup`, `unix.take_signals` and `unix.poll_fds([], timeout:)` |
| `&mut self` on the queue, the backoff and the failure log | `pure` functions that take a record and return the next one |
| A sender trait, so that tests can replace the network | Policy in a module without effects, and the HTTP exchange tested against the real receiver |
| `deny_unknown_fields` and default values | `require_exact` on a type whose defaulted fields are optional |
| `open` with `O_NOFOLLOW`, then checks of the owner, mode and size | `fs.open_root(parent)?.read_regular(name, max_bytes:)`, which reports all of them for the file it read |

This is the loop, reduced to a counter. The signal ends the wait at once,
and the work after the loop still runs.

```xsh
{{.guide.rust_loop.source}}
```

```text
{{.guide.rust_loop.output}}
```

Reading the same live counters twice gives two answers. Take a reading with
the Rust program, one with XSH and another with Rust. Names, units and totals
must be equal in all three, and each XSH counter must lie between the two
Rust values. Compare encoders on stored inputs instead, where every byte
must match.

Four errors are common in a first draft:

- A file named after a standard module, such as `linux.xsh`, cannot be
  imported. The name keeps its standard meaning and the checker reports an
  unknown API.
- `run`, `wait`, `backoff` and `with` are reserved words.
- `Type(name:)` can omit a value named like its field, but `{name: name}`
  cannot.
- `{...record, field: value}` takes the type of the new value. Annotate the
  result when the field is optional, or it will not compare equal to a
  declared type.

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
recovery. An interpreter's memory is mostly its own binary, which every XSH
process on the host shares: compare private memory as well as the total.
The Stats agent took 1.6 ms of CPU for one sample where the Rust agent took
1.1 ms. Its private memory stayed at 7 MB for a 15-minute run, against about
2 MB for Rust, and its total was 30 MB. See the
[performance guide](performance-guide.md).

Exercise a real consumer and its rollback before changing the default.
Once the last caller switches, remove the old dispatch, dependencies, builds
and release artifacts. Keep an independent test oracle where it still detects
regressions. Record which production obligations actually disappeared.
