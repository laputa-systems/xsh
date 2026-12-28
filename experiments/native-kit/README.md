# Prebuilt native kit proof (not a product)

Registered before implementation or execution. Baseline `1686b0f62c31e0207204fd186e3462ca664cea28` (existing
native-program owner, #1672). This work is confined to this directory and an
explicit, separately reviewed qualification job. No translator, runtime ABI,
release, existing native builder or gate edits.

## Question

Can a revision-bound prebuilt verification-profile XSH runtime and exact existing
translator support a clean, relocated generated-crate-only build of a different,
owned XSH script without Cargo, checkout, registry/cache access, or LLVM
fallback? A warmed Cargo target is not a prebuilt kit. Initial target is
x86_64-unknown-linux-musl, static PIE linked through the current pinned Crabc
recipe, Forge O2 no LTO, production XSH features plus native-lex, no native-tests.
This is not the ordinary distribution build, ABI stability claim, or ratchets
acceptance.

## Inputs and method

- Pin source above; rust-toolchain November 9 2026, actual full rustc identity
  and exact installed toolchain bytes/image, Forge asset tool lock revision
  a64817340a324123b77c432f0c6c04350fe098a2 (backend must actually execute),
  dev/crabc.lock x86_64 row d783a6435c41f0878d7556039c93f2fdb12867ba /
  2000916 bytes / 2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888.
  Exact source Cargo.lock, tool locks, flags, target/profile/features,
  allocator, rustc report, linker, compiler/stdlib/sysroot and Crabc identities
  belong to a producer receipt. Use actual installed tools and chosen linker,
  not a guessed command. Release-profile LTO bitcode is not the kit.
- Producer builds existing native-lex and the normal interpreter, then an
  independently owned minimal generated probe using existing package and
  program.rs. Capture the exact successful rustc argv for the generated target
  via an observational workspace wrapper (no ambient environment dump). Retain
  the actual Cargo JSON artifact receipts, direct externs, target dependency
  closure and link-search paths, pinned entrypoint sources and link trace.
  Do not infer dependency archive names from glob guesses. Reject ambiguous
  or nonrelocatable paths and unfamiliar invocation flags instead of defaulting
  to Cargo. Do not transfer target caches, registry, source checkout or generated probe.
- Producer publishes an externally locked archive (exact size and SHA-256)
  and manifest (relative members, sizes, digests and mode policy; no symlinks,
  duplicate paths, ambiguous paths, or unknown types). Bind explicit expected
  revision and host toolchain identity, and all link inputs, independently of
  the supplied kit's claims. Use Buildlib verified fetch / safe extraction
  in a private stage and deterministic archive helpers where applicable.
- Consumer has the verified toolchain/Crabc bundle and kit, but no checkout,
  original producer directory, Cargo/target/registry cache, or network.
  Produce a distinct owned script using only the existing native-lex package
  command, then replay the recorded argv with strictly validated relocations
  of source, dependency, native search, output and toolchain paths. Exactly
  one generated rustc invocation; no analysis or runtime dependencies compiled
  on consumer. Preserve full image verifier and existing execution ABI.
- Independent expected smoke outputs, status and stderr are checked against the
  same revision interpreter. Require nonzero covered functions, a generated
  native dispatch witness where supported, and static PIE x86_64 ELF, no
  PT_INTERP or DT_NEEDED, actual Crabc CRT/libc evidence in link trace.
- Hold if missing/corrupt archive member, wrong revision/target/toolchain,
  unsupported invocation or link trace, fallback, consumer access to producer
  paths, or observable mismatch. Refuse before publication and keep failed
  receipts; do not weaken the frozen expectations or silently retry.

Proof script source is experimental until independently reviewed and executed on
a provisioned eligible host. Existing 2x ratchets gate applies later to actual
consumer build plus run, cold and unchanged separately, including acquisition
costs borne by the consumer. No performance or shipping claim from this proof,
no automatic artifact release, no source overlap with #1672 owner.
