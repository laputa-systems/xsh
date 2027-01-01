#!/usr/bin/env bash
# Host procurement and isolated container plumbing for the runtime kit producer.
# Historical qualification uses the same adapter with its original frozen defaults.
set -euo pipefail
distribution=${KIT_DISTRIBUTION:-0}
pin=1686b0f62c31e0207204fd186e3462ca664cea28
case "$distribution" in
  0) ;;
  1) pin=${KIT_REVISION:?missing exact producer revision}; [[ "$pin" =~ ^[a-f0-9]{40}$ ]] ;;
  *) exit 2 ;;
esac
triple=x86_64-unknown-linux-musl
buildlib_pin=c15befa75a744f5b6f6e3b48de2b0691a8894096
crabc_sha=2e611be906e0bf2ad5ba00bbcbd7ed9b4cfbbb381ad96c374dcdb9af2a6bd888
bootstrap_sha=52b5b07121a97041d2d8781b439dbbaa3a1b1b4e6c5bc966fc69973a67db4c78
# Set by the job. These are checkout paths on the host; the consumer sees
# no checkout, .git, producer source, runner credentials or Docker socket.
: "${KIT_HOST:?}" "${KIT_PROOF:?}" "${KIT_SOURCE:?}" "${KIT_BUILDLIB:?}"
proof=$KIT_HOST/proof
modules=$KIT_BUILDLIB/src/buildlib/xsh
inputs=$KIT_HOST/inputs
receipts=$KIT_HOST/receipts
handoff=$KIT_HOST/handoff
mkdir -p "$receipts" "$handoff"
hash() { sha256sum "$1" | cut -d ' ' -f 1; }
# Added diagnostics never echo arbitrary malformed lock/JSON values.
# Only fixed labels and known typed fields have printable identities.
guard_mismatch() {
    local label=$1 actual=$2 expected=$3 pattern
    case "$label" in
      source-revision|buildlib-revision) pattern='^[a-f0-9]{40}$' ;;
      Dockerfile-sha256|oci-image-index.json-sha256|oci-image-manifest.json-sha256|input-xsh-sha256|input-crabc.tar.xz-sha256|bootstrap-lock-sha256|crabc-lock-sha256)
        pattern='^[a-f0-9]{64}$' ;;
      image-id-vs-manifest-config) pattern='^sha256:[a-f0-9]{64}$' ;;
      host-platform) pattern='^(Linux:x86_64|Linux:aarch64|Darwin:x86_64|Darwin:arm64)$' ;;
      image-platform) pattern='^(linux/amd64|linux/arm64|windows/amd64|windows/arm64)$' ;;
      bootstrap-lock-target|crabc-lock-target) pattern='^(x86_64-unknown-linux-musl|aarch64-unknown-linux-musl|aarch64-apple-darwin|x86_64-apple-darwin)$' ;;
      oci-image-index.json-display-LF|oci-image-manifest.json-display-LF|input-xsh-size|input-crabc.tar.xz-size|crabc-lock-size|scratch-available-kib)
        pattern='^[[:blank:]]*[0-9]+[[:blank:]]*$' ;;
      *) printf 'native-kit prepare: unknown-guard invalid format\n' >&2; return ;;
    esac
    if [[ "$actual" =~ $pattern && "$expected" =~ $pattern ]]; then
      printf 'native-kit prepare: %s actual=%q expected=%q\n' "$label" "$actual" "$expected" >&2
    else
      printf 'native-kit prepare: %s invalid format (values omitted)\n' "$label" >&2
    fi
}
guard_eq() {
    local label=$1 actual=$2 expected=$3 rc
    test "$actual" = "$expected" || {
      rc=$?
      guard_mismatch "$label" "$actual" "$expected"
      return "$rc"
    }
}
guard_num_eq() {
    local label=$1 actual=$2 expected=$3 rc
    # Bash test may echo a malformed operand itself. Keep its status but
    # do not forward that arbitrary value to the receipt.
    test "$actual" -eq "$expected" 2>/dev/null || {
      rc=$?
      guard_mismatch "$label" "$actual" "$expected"
      return "$rc"
    }
}
guard_digest() {
    local label=$1 actual=$2 rc
    [[ "$actual" =~ ^sha256:[0-9a-f]{64}$ ]] || {
      rc=$?
      case "$label" in
        image-manifest-digest|image-id-digest)
          printf 'native-kit prepare: %s invalid format (expected sha256:64-lowercase-hex; value omitted)\n' "$label" >&2 ;;
        *) printf 'native-kit prepare: unknown-guard invalid format\n' >&2 ;;
      esac
      return "$rc"
    }
}
tree_hash() (
    cd "$1"
    tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --format=gnu -cf - . | sha256sum | cut -d ' ' -f 1
)
verify_oci_json() {
    # buildx may append a display LF. Accept only bytes whose actual digest
    # matches the lock; remove at most one trailing LF and recheck.
    local file=$1 expected=$2
    if test "$(hash "$file")" != "$expected"; then
      guard_eq "oci-${file##*/}-display-LF" "$(tail -c 1 "$file" | od -An -tu1 | tr -d ' ')" 10
      truncate -s -1 "$file"
      guard_eq "oci-${file##*/}-sha256" "$(hash "$file")" "$expected"
    fi
}
fetch() {
    local url=$1 size=$2 sha=$3 dest=$4
    [[ "$url" == https://* && "$size" =~ ^[1-9][0-9]*$ && "$sha" =~ ^[a-f0-9]{64}$ ]] || {
      local rc=$?
      printf 'native-kit prepare: input-%s lock shape invalid (expected HTTPS, positive size, lowercase SHA256)\n' "${dest##*/}" >&2
      return "$rc"
    }
    test ! -e "$dest" || {
      local rc=$?
      printf 'native-kit prepare: input-%s destination already exists\n' "${dest##*/}" >&2
      return "$rc"
    }
    curl --fail --silent --show-error --location --proto '=https' --proto-redir '=https' \
      --max-filesize "$size" --connect-timeout 20 --max-time 300 --retry 2 --output "$dest" "$url"
    guard_num_eq "input-${dest##*/}-size" "$(wc -c < "$dest")" "$size"
    guard_eq "input-${dest##*/}-sha256" "$(hash "$dest")" "$sha"
}
prepare() {
    guard_eq source-revision "$(git -C "$KIT_SOURCE" rev-parse HEAD)" "$pin"
    guard_eq buildlib-revision "$(git -C "$KIT_BUILDLIB" rev-parse HEAD)" "$buildlib_pin"
    guard_eq host-platform "$(uname -s):$(uname -m)" Linux:x86_64
    # Lock bytes must belong to the pristine checked-out producer revision.
    git -C "$KIT_SOURCE" diff --exit-code HEAD -- dev/images.lock dev/crabc.lock dev/bootstrap/xsh-runtime.lock Dockerfile.test .github/tools.lock.json
    mkdir "$inputs" "$proof"
    cp "$KIT_PROOF"/*.xsh "$KIT_PROOF"/*.sh "$proof"
    cp "$KIT_SOURCE"/dev/{images.lock,crabc.lock} "$KIT_SOURCE"/dev/bootstrap/xsh-runtime.lock "$KIT_SOURCE"/Dockerfile.test "$inputs"
    guard_eq Dockerfile-sha256 "$(hash "$inputs/Dockerfile.test")" "$(sed -n '2p' "$inputs/images.lock")"
    image_index=$(sed -n '1p' "$inputs/images.lock")
    if test "$distribution" = 1; then
      [[ "$image_index" =~ ^oci\.17166969\.xyz/xsh/test@sha256:[a-f0-9]{64}$ ]]
    else
      [[ "$image_index" == oci.17166969.xyz/xsh/test@sha256:b95d844cc19c1534c80a0ee1908537fca29b9f972cf1dce8d36491669491d80f ]] || {
      local rc=$?
      printf 'native-kit prepare: image-index identity mismatch (expected exact locked OCI reference)\n' >&2
      return "$rc"
      }
    fi
    docker buildx imagetools inspect --raw "$image_index" > "$receipts/image-index.json"
    verify_oci_json "$receipts/image-index.json" "${image_index##*sha256:}"
    manifest=$(jq -er '[.manifests[]|select(.platform.os=="linux" and .platform.architecture=="amd64")]|if length==1 then .[0].digest else error("ambiguous image") end' "$receipts/image-index.json")
    guard_digest image-manifest-digest "$manifest"
    image="${image_index%@*}@$manifest"
    docker buildx imagetools inspect --raw "$image" > "$receipts/image-manifest.json"
    verify_oci_json "$receipts/image-manifest.json" "${manifest#sha256:}"
    docker pull --platform linux/amd64 "$image"
    guard_eq image-platform "$(docker image inspect --format '{{.Os}}/{{.Architecture}}' "$image")" linux/amd64
    image_id=$(docker image inspect --format '{{.Id}}' "$image") || {
      local rc=$?
      printf 'native-kit prepare: image-id inspect failed status=%s\n' "$rc" >&2
      return "$rc"
    }
    config_digest=$(jq -er .config.digest "$receipts/image-manifest.json") || {
      local rc=$?
      printf 'native-kit prepare: image-manifest config digest read failed status=%s\n' "$rc" >&2
      return "$rc"
    }
    guard_digest image-id-digest "$image_id"
    # Docker 29's containerd image store reports the manifest digest as `.Id`,
    # the classic graph driver the config digest, and ctrs the index digest.
    # All identify the image derived from the index and manifest verified above;
    # the envelope records the manifest's config digest on every store.
    if test "$image_id" != "$config_digest" && test "$image_id" != "$manifest" && test "$image_id" != "${image_index#*@}"; then
      guard_eq image-id-vs-manifest-config "$image_id" "$config_digest"
      return $?
    fi
    image_id=$config_digest
    printf '%s\n' "$image" > "$inputs/image"
    read -r target url size sha revision extra < <(grep "^$triple " "$inputs/xsh-runtime.lock") || {
      local rc=$?
      printf 'native-kit prepare: bootstrap lock row read failed status=%s\n' "$rc" >&2
      return "$rc"
    }
    guard_eq bootstrap-lock-target "$target" "$triple" && test -z "$extra" || return $?
    if test "$distribution" = 1; then
      test "$(grep -c "^$triple " "$inputs/xsh-runtime.lock")" -eq 1
      [[ "$revision" =~ ^[a-f0-9]{40}$ ]]
      test "$url" = "https://github.com/laputa-systems/xsh/releases/download/release-$revision/xsh-release-$revision-x86_64-linux-musl"
    else
      guard_eq bootstrap-lock-sha256 "$sha" "$bootstrap_sha" || return $?
    fi
    fetch "$url" "$size" "$sha" "$inputs/xsh"
    chmod 755 "$inputs/xsh"
    "$inputs/xsh" --startup
    "$inputs/xsh" --version > "$receipts/bootstrap-version.txt"
    read -r target url size sha revision extra < <(grep "^$triple " "$inputs/crabc.lock") || {
      local rc=$?
      printf 'native-kit prepare: Crabc lock row read failed status=%s\n' "$rc" >&2
      return "$rc"
    }
    guard_eq crabc-lock-target "$target" "$triple" && test -z "$extra" || return $?
    if test "$distribution" = 1; then
      test "$(grep -c "^$triple " "$inputs/crabc.lock")" -eq 1
      [[ "$revision" =~ ^[a-f0-9]{40}$ ]]
      test "$url" = "https://github.com/joshuarli/crabc/releases/download/release-$revision/crabc-static-$triple.tar.xz"
    else
      guard_eq crabc-lock-sha256 "$sha" "$crabc_sha" && guard_eq crabc-lock-size "$size" 2000916 || return $?
    fi
    fetch "$url" "$size" "$sha" "$inputs/crabc.tar.xz"
    printf "%s\n" "$sha" "$size" "$revision" > "$inputs/crabc.identity"
    prep_pin=()
    if test "$distribution" = 1; then prep_pin=("$sha" "$size" "$revision"); fi
    XSH_PREPARED_CACHE=off XSH_MODULE_PATH="$modules" "$inputs/xsh" "$proof/prep-crabc.xsh" -- "$inputs/crabc.tar.xz" "$inputs/crabc-extract" "${prep_pin[@]}"
    mv "$inputs/crabc-extract/crabc-static-$triple" "$inputs/crabc"
    forge=$(realpath "$(command -v forge)")
    # Buildlib already verified the selected artifact; use a root-owned copy
    # like dev/ci_container.xsh so Forge's backend trust check is meaningful.
    sudo cp -a "$(dirname "$(dirname "$forge")")" "$inputs/forge"
    sudo chown -R root:root "$inputs/forge"
    sudo chmod -R go-w "$inputs/forge"
    test -f "$inputs/forge/lib/librustc_codegen_forge.so" || {
      local rc=$?
      printf 'native-kit prepare: Forge backend file missing (expected librustc_codegen_forge.so)\n' >&2
      return "$rc"
    }
    cp "$RUNNER_TEMP/laputa-tools/selected.json" "$receipts/buildlib-selected.json"
    # Same immutable image, exact pinned modules and actual mounted bytes.
    # The index and manifest identify the complete immutable Rust/LLVM/mold
    # sysroot. The stage/replay verify the chosen rustc/backend/mold again.
    {
      printf 'revision=%s\nimage-index=%s\nimage=%s\nimage-id=%s\nbuildlib=%s\n' "$pin" "$image_index" "$image" "$image_id" "$buildlib_pin"
      printf 'buildlib-tree=%s\nbootstrap=%s\ncrabc=%s\nforge-tree=%s\ncrabc-tree=%s\n' \
        "$(tree_hash "$modules")" "$(hash "$inputs/xsh")" "$(hash "$inputs/crabc.tar.xz")" "$(tree_hash "$inputs/forge")" "$(tree_hash "$inputs/crabc")"
      if test "$distribution" = 1; then
        printf "tools-lock=%s\nforge-archive=%s\ncrabc-lock=%s\nbootstrap-lock=%s\n" \
          "$(hash "$KIT_SOURCE/.github/tools.lock.json")" \
          "$(jq -er '.tools.forge.assets["x86_64-unknown-linux-musl"].sha256' "$KIT_SOURCE/.github/tools.lock.json")" \
          "$(hash "$inputs/crabc.lock")" "$(hash "$inputs/xsh-runtime.lock")"
      fi
    } > "$inputs/envelope.txt"
    cat "$inputs/envelope.txt"
    hash "$inputs/envelope.txt" > "$inputs/envelope.sha256"
    printf '%s\n' "$(docker run --rm --network none --platform linux/amd64 "$image" rustup which cargo)" > "$inputs/cargo-path"
    grep -Eq '^/root/\.rustup/toolchains/[^/]+/bin/cargo$' "$inputs/cargo-path" || {
      local rc=$?
      printf 'native-kit prepare: cargo path does not have expected pinned toolchain shape\n' >&2
      return "$rc"
    }
    mkdir "$inputs/empty-cargo"
    touch "$inputs/no-cargo"
    chmod 000 "$inputs/no-cargo"
    df -h "$KIT_HOST"
    # A full producer build and an archive both need substantial scratch.
    avail=$(df -Pk "$KIT_HOST" | awk 'END{print $4}')
    [[ "$avail" -ge 16777216 ]] 2>/dev/null || {
      local rc=$?
      guard_mismatch scratch-available-kib "$avail" 16777216
      return "$rc"
    }
}
container_common() {
    image=$(cat "$inputs/image")
    docker_args=(--rm --init --platform linux/amd64 --cap-drop ALL --security-opt no-new-privileges
        --mount "type=bind,src=$proof,dst=/proof,readonly"
        --mount "type=bind,src=$modules,dst=/buildlib,readonly"
        --mount "type=bind,src=$inputs/forge,dst=/opt/forge,readonly"
        --mount "type=bind,src=$inputs/crabc,dst=/opt/crabc,readonly"
        --mount "type=bind,src=$inputs/crabc.tar.xz,dst=/input/crabc.tar.xz,readonly"
        --mount "type=bind,src=$inputs/xsh,dst=/opt/xsh/xsh,readonly"
        -e XSH_PREPARED_CACHE=off -e LC_ALL=C -e XSH_MODULE_PATH=/buildlib
        -e FORGE_HOME=/tmp/forge-home)
}
produce() {
    container_common
    mkdir "$KIT_HOST/producer"
    sudo chown -R root:root "$KIT_HOST/producer" "$KIT_SOURCE" "$handoff"
    mapfile -t crabc_identity < "$inputs/crabc.identity"
    test "${#crabc_identity[@]}" -eq 3
    test "$(hash "$inputs/crabc.tar.xz")" = "${crabc_identity[0]}"
    docker run "${docker_args[@]}" \
      -e "KIT_DISTRIBUTION=$distribution" -e "KIT_REVISION=$pin" \
      -e "KIT_CRABC_SHA=${crabc_identity[0]}" -e "KIT_CRABC_SIZE=${crabc_identity[1]}" -e "KIT_CRABC_REVISION=${crabc_identity[2]}" \
      --mount "type=bind,src=$KIT_SOURCE,dst=/kit-producer-source" \
      --mount "type=bind,src=$KIT_HOST/producer,dst=/kit-producer" \
      --mount "type=bind,src=$handoff,dst=/handoff" \
      -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0=/kit-producer-source \
      -e "ENVELOPE=$(cat "$inputs/envelope.sha256")" \
      -w /kit-producer-source "$image" /bin/bash -euc '
        export XSH_MODULE_PATH=/kit-producer-source/dev
        build_pin=(); pack_pin=()
        if test "$KIT_DISTRIBUTION" = 1; then
          build_pin=("$KIT_REVISION" "$KIT_CRABC_SHA" "$KIT_CRABC_SIZE" "$KIT_CRABC_REVISION")
          pack_pin=("$KIT_REVISION")
        fi
        /opt/xsh/xsh /proof/producer.xsh -- /kit-producer-source /kit-producer/work /opt/crabc \
          /input/crabc.tar.xz /proof /opt/forge/bin/forge /opt/forge/lib/librustc_codegen_forge.so \
          /opt/xsh/xsh "$ENVELOPE" "$(command -v rust-lld)" "${build_pin[@]}"
        export XSH_MODULE_PATH=/buildlib
        /opt/xsh/xsh /proof/transit.xsh -- pack /kit-producer/work/kit /handoff/runtime-kit.tar.xz "${pack_pin[@]}" \
          > /handoff/pack.txt
        cp /kit-producer/work/kit/manifest.json /handoff/manifest.json
      ' 2>&1 | tee "$receipts/producer.log"
    sudo chown -R "$(id -u):$(id -g)" "$handoff"
    cp "$inputs/envelope.txt" "$handoff/envelope.txt"
    cp "$inputs/envelope.sha256" "$handoff/envelope.sha256"
    sha=$(hash "$handoff/runtime-kit.tar.xz")
    size=$(wc -c < "$handoff/runtime-kit.tar.xz" | tr -d ' ')
    manifest=$(hash "$handoff/manifest.json")
    grep -Fx "archive_sha256=$sha archive_size=$size manifest_sha256=$manifest" "$handoff/pack.txt"
    if test "$distribution" = 1; then
      translator=$(jq -er '[.members[]|select(.name=="bin/native-lex")]|if length==1 then .[0].sha256 else error("missing translator identity") end' "$handoff/manifest.json")
      [[ "$translator" =~ ^[a-f0-9]{64}$ ]]
      test "$(jq -er .source_revision "$handoff/manifest.json")" = "$pin"
      test "$(jq -er .target "$handoff/manifest.json")" = "$triple"
      test "$(jq -er .profile "$handoff/manifest.json")" = verification
      test "$(jq -er .envelope "$handoff/manifest.json")" = "$(cat "$inputs/envelope.sha256")"
      test "$(jq -er .crabc_archive_sha256 "$handoff/manifest.json")" = "${crabc_identity[0]}"
      jq -n --arg revision "$pin" --arg target "$triple" --arg envelope "$(cat "$inputs/envelope.sha256")" \
        --arg translator "$translator" --arg archive "$sha" --argjson size "$size" --arg manifest "$manifest" \
        '{schema:1,identity:{runtime_revision:$revision,target:$target,profile:"verification",toolchain_envelope:$envelope,translator_sha256:$translator},archive:{sha256:$archive,size:$size},manifest_sha256:$manifest}' > "$handoff/descriptor.json"
      descriptor=$(hash "$handoff/descriptor.json")
      [[ "$descriptor" =~ ^[a-f0-9]{64}$ ]]
      printf 'runtime_revision=%s\ntranslator_sha256=%s\nproducer_descriptor_sha256=%s\n' \
        "$pin" "$translator" "$descriptor" >> "$GITHUB_OUTPUT"
    fi
    {
      printf 'archive_sha256=%s\narchive_size=%s\nmanifest_sha256=%s\nenvelope_sha256=%s\n' \
        "$sha" "$size" "$manifest" "$(cat "$inputs/envelope.sha256")"
    } >> "$GITHUB_OUTPUT"
}
consume() {
    # The historical replay remains a frozen oracle. Production consumers use the canonical builder.
    test "$distribution" = 0
    : "${KIT_SHA:?}" "${KIT_SIZE:?}" "${KIT_MANIFEST_SHA:?}" "${KIT_ENVELOPE:?}" "${KIT_URL:?}"
    [[ "$KIT_SHA" =~ ^[0-9a-f]{64}$ && "$KIT_MANIFEST_SHA" =~ ^[0-9a-f]{64}$ && "$KIT_ENVELOPE" =~ ^[0-9a-f]{64}$ && "$KIT_SIZE" =~ ^[1-9][0-9]*$ && "$KIT_URL" == https://* ]]
    test "$(cat "$inputs/envelope.sha256")" = "$KIT_ENVELOPE"
    cmp "$inputs/envelope.txt" "$handoff/envelope.txt"
    test "$(hash "$handoff/envelope.txt")" = "$KIT_ENVELOPE"
    test "$(hash "$handoff/runtime-kit.tar.xz")" = "$KIT_SHA"
    test "$(wc -c < "$handoff/runtime-kit.tar.xz")" -eq "$KIT_SIZE"
    test "$(hash "$handoff/manifest.json")" = "$KIT_MANIFEST_SHA"
    jq -n --arg pin "$pin" --arg triple "$triple" --arg sha "$KIT_SHA" --arg url "$KIT_URL" --argjson size "$KIT_SIZE" \
      '{schema_version:1,inputs:[{name:"runtime-kit",version:$pin,target:$triple,sha256:$sha,url:$url,size:$size}]}' > "$inputs/kit.lock.json"
    container_common
    mkdir "$KIT_HOST/extract" "$KIT_HOST/consumer"
    sudo chown root:root "$KIT_HOST/extract" "$KIT_HOST/consumer"
    consumer_args=("${docker_args[@]}" --network none --read-only
       --tmpfs /tmp:rw,nosuid,nodev,exec,size=2g --tmpfs /run:rw,nosuid,nodev,size=64m
       --mount "type=bind,src=$inputs/empty-cargo,dst=/root/.cargo,readonly"
       --mount "type=bind,src=$inputs/no-cargo,dst=$(cat "$inputs/cargo-path"),readonly"
       --mount "type=bind,src=$inputs/kit.lock.json,dst=/input/kit.lock.json,readonly"
       --mount "type=bind,src=$handoff,dst=/handoff,readonly"
       -e "KIT_MANIFEST_SHA=$KIT_MANIFEST_SHA" -e "KIT_ENVELOPE=$KIT_ENVELOPE")
    docker run "${consumer_args[@]}" \
      --mount "type=bind,src=$KIT_HOST/extract,dst=/extract" "$image" /bin/bash -euc '
        test ! -e /kit-producer-source && test ! -e /kit-producer
        if command -v cargo; then echo "unexpected Cargo access" >&2; exit 1; fi
        test ! -e /root/.cargo/registry
        /opt/xsh/xsh /proof/transit.xsh -- unpack /input/kit.lock.json runtime-kit /handoff/runtime-kit.tar.xz \
          /handoff/manifest.json "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" /extract/kit
        cp /handoff/runtime-kit.tar.xz /extract/corrupt.tar.xz
        printf x >>/extract/corrupt.tar.xz
        if /opt/xsh/xsh /proof/transit.xsh -- unpack /input/kit.lock.json runtime-kit /extract/corrupt.tar.xz \
          /handoff/manifest.json "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" /extract/refused \
          > /extract/corrupt.stdout 2>/extract/corrupt.stderr; then exit 1; fi
        test ! -e /extract/refused
        rm /extract/corrupt.tar.xz
      ' 2>&1 | tee "$receipts/extract.log"
    docker run "${consumer_args[@]}" \
      --mount "type=bind,src=$KIT_HOST/extract/kit,dst=/relocated-kit,readonly" \
      --mount "type=bind,src=$KIT_HOST/consumer,dst=/consumer" "$image" /bin/bash -euc '
        test ! -e /kit-producer-source && test ! -e /kit-producer && test ! -e /extract
        if command -v cargo; then echo "unexpected Cargo access" >&2; exit 1; fi
        test ! -e /root/.cargo/registry
        /opt/xsh/xsh /proof/consumer.xsh -- /relocated-kit "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" /proof /opt/xsh/xsh /consumer/smoke-run
        /opt/xsh/xsh /proof/negative.xsh -- /relocated-kit "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" /proof /opt/xsh/xsh /consumer/negative-run
      ' 2>&1 | tee "$receipts/consumer.log"
}
case "${1:-}" in
  prepare) prepare ;;
  produce) produce ;;
  consume) consume ;;
  *) exit 2 ;;
esac
