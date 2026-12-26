# Whole-program native compilation

This is an opt-in development experiment, not an XSH distribution or approved
performance path. The generated executable embeds the whole prepared image
and its original sources, verifies the image again, and keeps the ordinary
script driver, effects, signals and cleanup. Only admitted call closures run
as generated Rust. A refused function remains interpreted, and a build with
no native entry is refused.

## Pinned build

Use the repository's pinned product environment, including its Forge backend
and native Linux musl target. Set its exact XSH_SOURCE_REVISION and prewarm
the runtime separately from the program cold-build measurement.

```sh
export XSH_SOURCE_REVISION="$(git rev-parse HEAD)"
export CARGO_TARGET_DIR="$PWD/.work/native-runtime-target"
export XSH_NATIVE_RUNTIME="$CARGO_TARGET_DIR/$CARGO_BUILD_TARGET/verification"
mkdir -p "$XSH_NATIVE_RUNTIME"
forge build --locked --profile verification --target "$CARGO_BUILD_TARGET" \
  -p xsh --features native-lex --lib --bin xsh --bin native-lex \
  --message-format=json > "$XSH_NATIVE_RUNTIME/native-cargo.jsonl"
"$XSH_NATIVE_RUNTIME/native-lex" seal-native-runtime
cargo dev native experiments/native-lex/inventory.xsh --out .work/inventory
.work/inventory .work/native-lex/real-xsh.json
```

Set FORGE_BACKEND and FORGE_NO_LLVM_FALLBACK=1 as in the pinned CI environment.
The seal binds the actual Cargo artifact manifest, paired XSH executables
and library metadata, and toolchain identity. The builder never invokes
Cargo for the generated program. It links against the prebuilt runtime or
refuses, keeping a previous valid output intact when compilation fails.

Builder output records the exact program/runtime key and coverage. A repeat
with the same verified sources and output reports a cache hit only if the
output hash also matches its receipt. The program takes its arguments without
the source checkout, Rust toolchain or runtime bundle. A leading -- is
optional, exactly as for an ordinary script.

For qualification only, XSH_NATIVE_TEST_DISPATCH=1 emits one actual entry
witness per native function on stderr. Keep this flag off in measurements.
The normal path does not write witnesses. This experiment alone does not
qualify ratchets, native polling changes, or the XTS scanner.
