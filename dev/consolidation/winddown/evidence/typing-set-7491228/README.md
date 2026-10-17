# Mutable empty `Set` inference qualification

The implementation is based on `7491228abdfd77e4be502247675b08682cbf16b8`, tree `e2332da7ce354110347efc6f3ba1ec052e1d9bec`. The proof branch is `bd49ec999beba68dcbfa3eb97109781910c099ef`, which adds only 13 native-test lines in `tests/xsh/local-inference.xsh`. A direct path diff confirms no source, registry, standard-library, or Cargo build input changed after the qualified product source. The added scalar-return helper checks that branch and loop writes infer `Set[Str]` without a Set-typed return context; it reads an earlier alias and uses that value in its scalar result.

## Qualified products

The pinned Linux musl verification build used image `sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c`, four CPUs, 8 GiB with no extra swap, CPUs 12–15, offline Cargo, kache, mold, and a private target at `.work/target-typing-set-seed`. The build ran `cargo build --verbose --locked --offline --profile verification --target x86_64-unknown-linux-musl -p xsh --bins -p xsht --bin xsht --message-format=json` with `-D warnings` in the actual rustc arguments. It passed with build-finished `true`; four Cargo build-script warnings described fixture symlink loops. No rustc warning was emitted. Source and build-input snapshots matched before and after.

The product SHA-256 values are:

- `xsh`: `1a4dae2d5cd783d666e3ae246fbd1bcbe0744b5617859b8ea0f32194798e4891`
- `xsh-test-helper`: `5687f4a562fe6c35e76d4921032d8293303f896bdfc94cd0ae542fe73f0a653d`
- `xsht`: `1941396b50ace784c79cc851d001af41ea236a8102b378b4c32bc1258134f2c5`

The exact build environment, product manifest and raw Cargo/Docker output are in [`raw/build`](raw/build). The source-only reproduction runner is [`runners/run-product-qualification.sh`](runners/run-product-qualification.sh).

## Baseline

The first native attempt was not a valid red: its annotated pure helper also lacked a return annotation, so `check.infer-return` and `check.try-context` obscured the Set failure. The second attempt was invalid XSH because it used `&&` instead of `and`. The corrected attempt failed only with `check.local-inference: the empty set needs an element type`; product hashes were unchanged. The three raw attempts are retained under [`raw/baseline`](raw/baseline), in order, with the valid red in `03-valid-red`.

## Focused qualification plan

The native gate is 15 exact selections: three new Set inference cases; the existing explicit Set context guard; the local-inference API description; and controls for empty List accumulation, List alias identity, fixed and conflicting nullable locals, immutable/discarded null, earlier nullable reads, Map writes, immutable and monomorphic aliases, and mutable capture refinement. The exact selections are in [`runners/run-native-slice.sh`](runners/run-native-slice.sh). The script waits for the shared native-suite lock and runs no Cargo command.

The docs command uses the qualified `xsh` and `xsht` products with `docs.generate`; [`runners/render-docs.xsh`](runners/render-docs.xsh) records the call and [`runners/render-docs.sh`](runners/render-docs.sh) records the pinned container environment:

```sh
docker run --rm --init --platform linux/amd64 --cpuset-cpus=12-15 --cpus=4 \
  --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
  --volume "$lane:/work:rw" --volume "$product_dir:/products:ro" \
  --volume "$scratch:/scratch:rw" --workdir /work \
  --env PATH=/products:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  --env XSH_MODULE_PATH=/work/dev --env TMPDIR=/scratch/tmp \
  sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c \
  -c '/products/xsh dev/consolidation/winddown/evidence/typing-set-7491228/render-docs.xsh'
```

The command writes generated documentation in this proof worktree. It does not invoke Cargo, build products, or run source guards. Native selections and final docs rendering remain pending a source-qualified repair build and an explicit native execution GO. No full suite or performance measurement is claimed.
