# Ambiguous byte receiver annotation removal

The later, independently anchored replacement and split cases have a
[separate repair and qualification record](late-anchors/README.md).

Removing `raw: Bytes` from the supplied `first_byte` witness leaves two
valid receiver types. This witness does not establish a host-signature
inference defect. No compiler, diagnostic, or test changes are needed.

## Contract and source facts

The registry defines these equally applicable, effect-free signatures:

| Receiver | Signature | Registered source |
| --- | --- | --- |
| `Str` | `byte_at(index: Int) -> Int?` | `crates/xsh-registry/src/signature/methods.rs:796` |
| `Bytes` | `byte_at(index: Int) -> Int?` | `crates/xsh-registry/src/signature/methods.rs:980` |

The pinned products independently confirm both exact signatures through
[`method:Str.byte_at`](str-byte-at.api) and
[`method:Bytes.byte_at`](bytes-byte-at.api).
Both methods accept `0`; both results support `?? 0`; both satisfy `-> Int`.
Only the removed parameter annotation selects `Bytes`.

The inference design requires declaration inference before callers and forbids
callers from changing the declaration's scheme (`designs/inference.md:41`).
Its broader acceptance rules retain errors for ambiguous concrete operations
(`designs/inference.md:132`). Inferring `Bytes` from `first_byte(b"A")` would
violate those contracts. An overload-search extension is outside this design.

The current diagnostic is indirect. An unresolved inference receiver returns
`Unknown` in `src/sema/check/method.rs`, and the fallback checker rejects
`??` with `check.result-fallback`. These checks establish rejection; they do
not claim that the diagnostic identifies both candidate receivers.

## Exact controls

The paired Bytes inputs are copied unchanged from the corpus owner's
`.work/tmp/corpus/witnesses/bytes-{annotated,reduced}.xsh`.
Every row uses `xsht check INPUT`. Adjacent `.stdout` and `.stderr` files
retain the raw output.

| Input | Exit | Result |
| --- | ---: | --- |
| [Annotated Bytes](bytes-annotated.xsh) | 0 | Accepted |
| [Annotated Str](str-annotated.xsh) | 0 | Accepted |
| [Reduced, Bytes caller](bytes-reduced.xsh) | 2 | `check.result-fallback` |
| [Reduced, no caller](reduced-no-caller.xsh) | 2 | `check.result-fallback` |
| [Reduced, caller first](reduced-caller-first.xsh) | 2 | `check.result-fallback` |

Both concrete annotations pass. Removing the annotation rejects the
declaration independently of caller presence or order.

## Qualification and limits

The evidence worktree starts at
`ac4e04219fc8a822d379463cd14f67671e6002a2`, the isolated typing source with
the final b235 fixture baseline. This commit changes evidence only.
Main, frozen b235, and the corpus owner's files remain untouched.

Checks use existing read-only d6 verification products under
`.work/wt/typing-successor-0deeb9c7/.work/target-qualification/x86_64-unknown-linux-musl/verification`.
Before use, `sha256sum` matches the assigned product hashes:

```text
xsh  f19e7d500ec480f17312e3d242a40f76e74e11365e7a86e4ff848f21a32f7b78
xsht a333f3452d76b92b0c88a8eee2ff3e8411ca20af8dd3aaf30a4b8562cd98a213
```

Only `xsht` is invoked. Commands run in pinned Linux musl image
`sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`,
with source and products mounted read-only, owned scratch mounted writable,
four CPUs, 8 GiB, and no additional swap allowance. API commands are
`xsht api method:Str.byte_at` and `xsht api method:Bytes.byte_at`.
No build, native suite, harness group, release, performance gate, or corpus
rerun is performed. This evidence covers the supplied byte receiver case;
it does not qualify broader host or collection inference.
