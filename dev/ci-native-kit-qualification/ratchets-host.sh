#!/usr/bin/env bash
# Same-run canonical installed-kit ratchets qualification. Runs only on a fresh caller runner.
set -euo pipefail
: "${QUAL_DRIVER:?}"
source "$QUAL_DRIVER/transport-host.sh"

# The transport bootstrap is not the installation interpreter. Independently acquire
# the Buildlib installer's own exact locked xsh release and verify its digest and size.
lock="$INSTALLER_BUILDLIB/bootstrap/xsh-runtime.lock"
test "$(grep -c "^$triple " "$lock")" = 1
read -r target url size sha revision extra < <(grep "^$triple " "$lock")
test "$target" = "$triple" && test -z "${extra:-}"
[[ "$size" =~ ^[1-9][0-9]*$ && "$sha" =~ ^[a-f0-9]{64}$ && "$revision" =~ ^[a-f0-9]{40}$ ]]
test "$url" = "https://github.com/laputa-systems/xsh/releases/download/release-$revision/xsh-release-$revision-x86_64-linux-musl"
installer="$inputs/installer-xsh"
test ! -e "$installer"
curl --proto '=https' --proto-redir '=https' --location --fail --silent --show-error --retry 2 --max-time 120 --max-filesize "$size" "$url" -o "$installer"
test "$(digest "$installer")" = "$sha"
test "$(wc -c < "$installer" | tr -d ' ')" = "$size"
chmod 755 "$installer"
"$installer" --version | tee "$receipts/installer-xsh-version.txt"
test "$(wc -l < "$receipts/installer-xsh-version.txt" | tr -d ' ')" = 1
grep -Eq "^xsh [^[:space:]]+ \\($revision\\)$" "$receipts/installer-xsh-version.txt"
printf 'installer_revision=%s\ninstaller_xsh_sha256=%s\ntransport_revision=%s\n' "$INSTALLER_REVISION" "$sha" "$transport_revision" > "$receipts/installer-identity.txt"
# Real inventory is fetched separately under the original checked source lock and reverified.
XSH_PREPARED_CACHE=off XSH_MODULE_PATH="$KIT_BUILDLIB/src/buildlib/xsh" "$inputs/xsh" "$QUAL_DRIVER/fetch-inventory.xsh" -- \
    "$KIT_SOURCE/dev/ci-native-lex-sources.lock.json" "$inputs/real-xsh.json" | tee "$receipts/inventory-fetch.txt"
sha256sum "$KIT_SOURCE/dev/ci-native-lex-sources.lock.json" "$inputs/real-xsh.json" > "$receipts/inventory-identities.txt"

# Nothing inside the isolated consumer may procure another tool, release or package.
image=$(cat "$inputs/image")
[[ "$image" == *@sha256:* ]]
cargo_path=$(cat "$inputs/cargo-path")
[[ "$cargo_path" =~ ^/root/\.rustup/toolchains/[^/]+/bin/cargo$ ]]
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
[[ "$cpu" =~ ^[0-9]+$ ]]
printf 'cpu=%s\nimage=%s\nrevision=%s\narchive_sha256=%s\narchive_size=%s\nmanifest_sha256=%s\nenvelope_sha256=%s\ntranslator_sha256=%s\n' \
    "$cpu" "$image" "$KIT_REVISION" "$KIT_SHA" "$KIT_SIZE" "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" "$translator" > "$receipts/consumer-identity.txt"
install_cache="$KIT_HOST/installer-work"
qualification="$KIT_HOST/qualification"
native_work="$KIT_HOST/canonical-native-work"
for directory in "$install_cache" "$qualification" "$native_work"; do test ! -e "$directory"; done
mkdir -m 700 "$install_cache" "$qualification" "$native_work"
mkdir -m 700 "$install_cache/archive" "$install_cache/installed"
# Same-run artifact transfer already completed. Account/cache seed separately from build+run.
seed_start=$(now)
install -m 0400 "$archive" "$install_cache/archive/$KIT_SHA"
test "$(digest "$install_cache/archive/$KIT_SHA")" = "$KIT_SHA"
seed_end=$(now)
mkdir -p "$KIT_SOURCE/.work/native"
sudo chown -R root:root "$install_cache" "$qualification" "$native_work"
common=(--rm --init --platform linux/amd64 --cap-drop ALL --security-opt no-new-privileges
  --network none --read-only --cpuset-cpus "$cpu"
  --tmpfs /tmp:rw,nosuid,nodev,exec,size=8g --tmpfs /run:rw,nosuid,nodev,size=64m
  --mount "type=bind,src=$inputs/forge,dst=/opt/forge,readonly"
  --mount "type=bind,src=$inputs/crabc,dst=/opt/crabc,readonly"
  --mount "type=bind,src=$inputs/empty-cargo,dst=/root/.cargo,readonly"
  --mount "type=bind,src=$inputs/no-cargo,dst=$cargo_path,readonly"
  -e LC_ALL=C -e XSH_PREPARED_CACHE=off -e FORGE_HOME=/tmp/forge-home)
install_start=$(now)
docker run "${common[@]}" \
    --mount "type=bind,src=$installer,dst=/installer-xsh,readonly" \
    --mount "type=bind,src=$INSTALLER_BUILDLIB/src/buildlib/xsh,dst=/installer-modules,readonly" \
    --mount "type=bind,src=$QUAL_DRIVER/install-kit.xsh,dst=/install-kit.xsh,readonly" \
    --mount "type=bind,src=$inputs/kit-pin.json,dst=/kit-pin.json,readonly" \
    --mount "type=bind,src=$inputs/expected-identity.json,dst=/expected-identity.json,readonly" \
    --mount "type=bind,src=$install_cache,dst=/install" \
    -e XSH_MODULE_PATH=/installer-modules "$image" /bin/bash -euc '
      test ! -e /kit-producer-source && test ! -e /kit-producer
      if command -v cargo; then echo "unexpected Cargo access" >&2; exit 1; fi
      test ! -e /root/.cargo/registry
      /installer-xsh /install-kit.xsh -- /kit-pin.json /expected-identity.json /install/archive /install/installed
    ' | tee "$receipts/installed-kit.json"
install_end=$(now)
jq -e --arg sha "$KIT_SHA" --arg manifest "$KIT_MANIFEST_SHA" --arg path "/install/installed/$KIT_SHA" \
    --slurpfile expected "$inputs/expected-identity.json" \
    '.archive_sha256 == $sha and .manifest_sha256 == $manifest and .path == $path and .identity == $expected[0] and .acquisition == "hit" and .installation == "publish"' \
    "$receipts/installed-kit.json" >/dev/null
installed="$install_cache/installed/$KIT_SHA"
sudo test -d "$installed"
test "$(sudo sha256sum "$installed/manifest.json" | cut -d ' ' -f1)" = "$KIT_MANIFEST_SHA"
jq -n --argjson seed "$((seed_end-seed_start))" --argjson install "$((install_end-install_start))" \
    '{route:"same-run-artifact-offline-cache",archive_download_timing:"not-measured-by-this-receipt",seed_ns:$seed,install_ns:$install}' > "$receipts/acquisition.json"

# Retain only receipts, not binaries or the archive, even on a failed qualification.
preserve() {
    mkdir -p "$receipts/qualification"
    sudo bash -euc 'cd "$1"; find . -type f \( -name "*.json" -o -name "*.log" -o -name "*.txt" -o -name "*.stderr" -o -name stdout -o -name stderr -o -name cleanup -o -name hooks -o -name resumed \) -exec cp --parents "{}" "$2/" \;' bash "$qualification" "$receipts/qualification"
}
trap preserve EXIT
docker run "${common[@]}" \
    --mount "type=bind,src=$installed,dst=/relocated-kit,readonly" \
    --mount "type=bind,src=$KIT_SOURCE,dst=/consumer-source,readonly" \
    --mount "type=bind,src=$native_work,dst=/consumer-source/.work/native" \
    --mount "type=bind,src=$qualification,dst=/qualification" \
    --mount "type=bind,src=$inputs/real-xsh.json,dst=/real-xsh.json,readonly" \
    -e "XSH_SOURCE_REVISION=$KIT_REVISION" -e "KIT_MANIFEST_SHA=$KIT_MANIFEST_SHA" \
    -e "KIT_ENVELOPE=$KIT_ENVELOPE" -e "KIT_TRANSLATOR=$translator" \
    -e GIT_OPTIONAL_LOCKS=0 -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0=/consumer-source \
    -w /consumer-source "$image" /bin/bash -euc '
      test ! -e /kit-producer-source && test ! -e /kit-producer && test ! -e /install
      if command -v cargo; then echo "unexpected Cargo access" >&2; exit 1; fi
      test ! -e /root/.cargo/registry
      test "$(git rev-parse HEAD)" = "$XSH_SOURCE_REVISION"
      test -z "$(git status --porcelain --untracked-files=no)"
      /relocated-kit/bin/xsh /consumer-source/dev/ci_native_program.xsh -- measure-kit \
        --repo /consumer-source --work /qualification --interpreter /relocated-kit/bin/xsh \
        --inventory /real-xsh.json --kit-dir /relocated-kit --kit-manifest "$KIT_MANIFEST_SHA" \
        --kit-envelope "$KIT_ENVELOPE" --kit-revision "$XSH_SOURCE_REVISION" --kit-translator "$KIT_TRANSLATOR" \
        --kit-require-proof --rounds 3
    ' 2>&1 | tee "$receipts/canonical-ratchets.log"
# The harness itself enforces route, proof, identities, dispatch, output parity,
# and the live cold/unchanged-rebuild >=2x lower-bound gates. No fallback/relaxation.
sudo test -f "$qualification/ratchets-timing.json"
sudo jq -e '.route == "prebuilt-kit" and .kit.require_proof == true and .cold.lower_speed >= 2 and .warm.lower_speed >= 2' "$qualification/ratchets-timing.json" >/dev/null
test -z "$(git -C "$KIT_SOURCE" status --porcelain --untracked-files=no)"
