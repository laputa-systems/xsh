#!/usr/bin/env bash
set -Eeuo pipefail

readonly repo=/home/josh/d/laputa-systems/xsh
readonly lane=$repo/.work/wt/typing-set-candidate
readonly target_dir=${TYPING_SET_TARGET_DIR:-$repo/.work/target-typing-set-seed}
readonly scratch=${TYPING_SET_BUILD_SCRATCH:-$repo/.work/tmp/typing-set-qualification/build}
readonly image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
readonly expected_head=7491228abdfd77e4be502247675b08682cbf16b8
readonly expected_tree=e2332da7ce354110347efc6f3ba1ec052e1d9bec
readonly rustflags='-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol -D warnings'
readonly target=x86_64-unknown-linux-musl
readonly kache=/home/josh/.cargo/bin/kache
readonly mold=/usr/local/bin/mold
readonly jemalloc=/usr/lib/libjemalloc.so.2
readonly linker=$lane/dev/musl-linker.sh
readonly common_git=$(git -C "$lane" rev-parse --path-format=absolute --git-common-dir)

fail() { printf '%s\n' "$*" >&2; exit 1; }

snapshot() {
  local destination=$1
  {
    printf 'head='; git -C "$lane" rev-parse HEAD
    printf 'tree='; git -C "$lane" rev-parse 'HEAD^{tree}'
    printf 'status='; git -C "$lane" status --porcelain=v1 --untracked-files=all
  } >"$destination"
  sha256sum "$lane/Cargo.toml" "$lane/Cargo.lock" "$lane/rust-toolchain.toml" \
    "$lane/dev/targets.xsh" "$lane/dev/musl-linker.sh" >"$destination.inputs.sha256"
}

[[ $(git -C "$lane" rev-parse HEAD) == "$expected_head" ]] || fail 'candidate HEAD differs from approved Set pin'
[[ $(git -C "$lane" rev-parse 'HEAD^{tree}') == "$expected_tree" ]] || fail 'candidate tree differs from approved Set pin'
[[ -z $(git -C "$lane" status --porcelain=v1 --untracked-files=all) ]] || fail 'candidate source is not clean'
git -C "$lane" check-ignore -q .work/tmp || fail 'candidate scratch is not ignored'
git -C "$lane" check-ignore -q .work/target-typing-set-seed || fail 'private target is not ignored'
[[ -x $kache && -x $mold && -x $linker && -f $jemalloc ]] || fail 'required build tools are missing'
[[ ! -L "$target_dir" && ( ! -e "$target_dir" || ( -d "$target_dir" && -z $(find "$target_dir" -mindepth 1 -maxdepth 1 -print -quit) ) ) ]] || fail "private target is not absent or empty"
[[ ! -e $scratch && ! -L $scratch ]] || fail 'build evidence path already exists'
[[ $(docker image inspect --format '{{.Id}} {{.Os}} {{.Architecture}}' "$image") == "$image linux amd64" ]] || fail 'pinned Docker image identity mismatch'

mkdir -p "$target_dir" "$scratch/tmp"
snapshot "$scratch/source-before.txt"
printf '%s\n' \
  "head=$expected_head" \
  "tree=$expected_tree" \
  "image=$image" \
  'platform=linux/amd64' \
  'cpuset=12-15' \
  'cpus=4' \
  'memory=8g' \
  'memory_swap=8g (no extra swap)' \
  'network=none' \
  'CARGO_BUILD_JOBS=4' \
  'CARGO_NET_OFFLINE=true' \
  'RUSTC_WRAPPER=kache' \
  'linker=mold via dev/musl-linker.sh' \
  'rustflags include -D warnings' \
  'cargo build --locked --offline --profile verification --target x86_64-unknown-linux-musl -p xsh --bins -p xsht --bin xsht' \
  'no shared Cargo lock acquired' >"$scratch/environment.txt"
printf '%s\n' "$(docker inspect --format '{{.Id}} cpuset={{.HostConfig.CpusetCpus}} quota_nanos={{.HostConfig.NanoCpus}} memory_bytes={{.HostConfig.Memory}} swap_bytes={{.HostConfig.MemorySwap}}' 75587bf9ed282f5c5aa9d00d24ccc5f36847b9e2b97cd1fd55b6922787fee7de) jobs=12 cargo_active=yes startup_guard=verified" >"$scratch/concurrent-r3.txt"

container_script='set -eu
set +e
cargo build --verbose --locked --offline --profile verification --target "$TARGET" \
  -p xsh --bins -p xsht --bin xsht --message-format=json \
  > /scratch/build/cargo.stdout.jsonl 2> /scratch/build/cargo.stderr.log
status=$?
set -e
printf "%s\n" "$status" > /scratch/build/cargo.exit-status.txt
exit "$status"'

docker run --rm --init --platform linux/amd64 --cpuset-cpus=12-15 --cpus=4 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
  --volume "$lane:/work:ro" \
  --volume "$target_dir:/target:rw" \
  --volume "$scratch:/scratch/build:rw" \
  --volume xsh-cargo-registry:/root/.cargo/registry \
  --volume xsh-consolidation-kache:/root/.cache/kache \
  --volume "$common_git:$common_git:ro" \
  --volume "$kache:/usr/local/bin/kache:ro" \
  --volume "$mold:/usr/local/bin/mold:ro" \
  --volume "$jemalloc:/usr/lib/libjemalloc.so.2:ro" \
  --volume "$linker:/usr/local/bin/xsh-mold-linker:ro" \
  --workdir /work \
  --env CARGO_HOME=/root/.cargo \
  --env RUSTUP_HOME=/root/.rustup \
  --env XDG_CACHE_HOME=/root/.cache \
  --env CARGO_TARGET_DIR=/target \
  --env TARGET="$target" \
  --env CARGO_BUILD_JOBS=4 \
  --env CARGO_NET_OFFLINE=true \
  --env RUSTC_WRAPPER=/usr/local/bin/kache \
  --env CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=/usr/local/bin/xsh-mold-linker \
  --env "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS=$rustflags" \
  --env LD_PRELOAD=/usr/lib/libjemalloc.so.2 \
  --env TMPDIR=/scratch/build/tmp \
  "$image" -c "$container_script" >"$scratch/docker.stdout.log" 2>"$scratch/docker.stderr.log"

snapshot "$scratch/source-after.txt"
cmp -s "$scratch/source-before.txt" "$scratch/source-after.txt" || fail 'source changed during build'
cmp -s "$scratch/source-before.txt.inputs.sha256" "$scratch/source-after.txt.inputs.sha256" || fail 'build inputs changed during build'
[[ $(cat "$scratch/cargo.exit-status.txt") == 0 ]] || fail 'Cargo product build failed'
grep -Fq -- '-D warnings' "$scratch/cargo.stderr.log" || fail 'rustc invocation did not show actual warning denial'
jaq -r 'select(.reason == "build-finished") | .success' "$scratch/cargo.stdout.jsonl" >"$scratch/build-finished.txt"
[[ $(cat "$scratch/build-finished.txt") == true ]] || fail 'Cargo build-finished event did not report success'
jaq -r 'select(.reason == "compiler-artifact" and (.target.kind | index("bin")) != null and (.target.name == "xsh" or .target.name == "xsh-test-helper" or .target.name == "xsht") and .executable != null) | [.target.name, .executable, (.fresh // false), .package_id] | @tsv' "$scratch/cargo.stdout.jsonl" >"$scratch/product-events.tsv"
for product in xsh xsh-test-helper xsht; do
  count=$(awk -F '\t' -v name="$product" '$1 == name { n++ } END { print n+0 }' "$scratch/product-events.tsv")
  [[ $count == 1 ]] || fail "expected one artifact event for $product, found $count"
done
while IFS=$'\t' read -r name container_path fresh package_id; do
  [[ $container_path == /target/* ]] || fail "Cargo path for $name is outside private target"
  host_path=$target_dir/${container_path#/target/}
  [[ -f $host_path && -x $host_path && ! -L $host_path ]] || fail "Cargo product is missing or unsafe: $name"
  printf '%s\t%s\t%s\t%s\n' "$name" "$host_path" "$fresh" "$package_id"
done <"$scratch/product-events.tsv" >"$scratch/products.tsv"
while IFS=$'\t' read -r name path fresh package_id; do sha256sum "$path"; done <"$scratch/products.tsv" >"$scratch/products.sha256"
printf 'status=0 products=3 source=%s tree=%s target=%s\n' "$expected_head" "$expected_tree" "$target_dir"
