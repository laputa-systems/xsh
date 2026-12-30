#!/usr/bin/env bash
# One real XTS emit-project row against the same-run installed native kit.
set -euo pipefail
: "${QUAL_DRIVER:?}" "${XTS_SOURCE:?}" "${XTS_REVISION:?}"
source "$QUAL_DRIVER/transport-host.sh"
[[ "$XTS_REVISION" =~ ^[a-f0-9]{40}$ ]]
test "$(git -C "$XTS_SOURCE" rev-parse HEAD)" = "$XTS_REVISION"
test -z "$(git -C "$XTS_SOURCE" status --porcelain --untracked-files=all)"

# The XTS harness uses its own repository-locked interpretation pair and runs
# the canonical Buildlib installer itself, so no preinstalled kit may bypass it.
(cd "$XTS_SOURCE"; dev/acquire; dev/acquire --offline) | tee "$receipts/xts-acquire.log"
xts_xsh_sha=a0a332d49c2f89129bb878865d9ae92c9e448893d992ff4a3bb37f01cc5a5ca1
xts_xsht_sha=3c94380c0c9ec8f32a25b1bce88938febc6a9f2220d483634c6dec9ed5daacee
test "$(digest "$XTS_SOURCE/.work/tools/xsh")" = "$xts_xsh_sha"
test "$(digest "$XTS_SOURCE/.work/tools/xsht")" = "$xts_xsht_sha"
"$XTS_SOURCE/.work/tools/xsh" --version > "$receipts/xts-xsh-version.txt"
grep -Fq '(72cf45b24b4dbb02ef9ff7f34cef86637dbacdd2)' "$receipts/xts-xsh-version.txt"
sha256sum "$XTS_SOURCE/tools.toml" "$XTS_SOURCE/dev/perf/consumers.baseline.jsonl" "$XTS_SOURCE/src/xts.xsh" > "$receipts/xts-source-identities.txt"
entry_sha=$(digest "$XTS_SOURCE/src/xts.xsh")

# Exact transfer identity already verified by transport-host. The only effect
# here is seeding an offline archive cache. Installation must start absent.
consumer="$KIT_HOST/xts-consumer"
native_work="$KIT_HOST/xts-native-work"
xts_tmp="$KIT_HOST/xts-tmp"
for directory in "$consumer" "$native_work" "$xts_tmp"; do test ! -e "$directory"; done
mkdir -m 700 "$consumer" "$native_work" "$xts_tmp"
mkdir -m 700 "$consumer/archive" "$consumer/installed"
seed_start=$(now)
install -m 0400 "$archive" "$consumer/archive/$KIT_SHA"
test "$(digest "$consumer/archive/$KIT_SHA")" = "$KIT_SHA"
seed_end=$(now)
test -z "$(ls -A "$consumer/installed")"
install -m 0400 "$inputs/kit-pin.json" "$consumer/pin.json"
pin_sha=$(digest "$consumer/pin.json")
jq -n --slurpfile expected "$inputs/expected-identity.json" \
    --arg manifest "$KIT_MANIFEST_SHA" --arg archive "$KIT_SHA" --arg pin "$pin_sha" \
    --arg buildlib "$INSTALLER_REVISION" --arg xts "$XTS_REVISION" \
    '{expected:$expected[0],manifest_sha256:$manifest,archive_sha256:$archive,pin_file:"/consumer/pin.json",pin_sha256:$pin,archive_cache:"/consumer/archive",installed_cache:"/consumer/installed",offline:true,buildlib_checkout:"/consumer-buildlib",buildlib_revision:$buildlib,xsh_checkout:"/consumer-xsh",xts_revision:$xts}' > "$consumer/plan.json"
chmod 400 "$consumer/plan.json"
cp "$consumer/pin.json" "$consumer/plan.json" "$receipts/"
jq -n --argjson seed "$((seed_end-seed_start))" \
    '{route:"same-run-artifact-offline-cache",archive_download_timing:"not-measured-by-this-receipt",seed_ns:$seed}' > "$receipts/xts-cache-seed.json"

image=$(cat "$inputs/image")
[[ "$image" == *@sha256:* ]]
cargo_path=$(cat "$inputs/cargo-path")
[[ "$cargo_path" =~ ^/root/\.rustup/toolchains/[^/]+/bin/cargo$ ]]
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
[[ "$cpu" =~ ^[0-9]+$ ]]
printf 'cpu=%s\nimage=%s\nruntime_revision=%s\nxts_revision=%s\nbuildlib_revision=%s\narchive_sha256=%s\narchive_size=%s\nmanifest_sha256=%s\nenvelope_sha256=%s\ntranslator_sha256=%s\nrun_id=%s\nrun_attempt=%s\ncaller_revision=%s\n' \
    "$cpu" "$image" "$KIT_REVISION" "$XTS_REVISION" "$INSTALLER_REVISION" "$KIT_SHA" "$KIT_SIZE" "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" "$translator" "$GITHUB_RUN_ID" "$GITHUB_RUN_ATTEMPT" "$GITHUB_SHA" > "$receipts/xts-consumer-identity.txt"

# Actual source/installer/consumer paths are independent read-only checkouts.
# Only ignored workspace paths and the content-addressed cache are writable.
mkdir -p "$KIT_SOURCE/.work/native" "$XTS_SOURCE/.work/tmp"
git -C "$KIT_SOURCE" check-ignore -q .work/native
git -C "$XTS_SOURCE" check-ignore -q .work/tmp
test -z "$(git -C "$KIT_SOURCE" status --porcelain --untracked-files=all)"
test -z "$(git -C "$XTS_SOURCE" status --porcelain --untracked-files=all)"
owner="$(id -u):$(id -g)"
finish() {
    if sudo test -f "$consumer/result.json"; then
        sudo cp "$consumer/result.json" "$receipts/xts-result.json"
    fi
    sudo chown -R "$owner" "$KIT_SOURCE" "$INSTALLER_BUILDLIB" "$XTS_SOURCE" "$receipts"
}
trap finish EXIT
# The isolated actual root user must own the Git roots; the driver's env -i
# intentionally does not propagate git-config or credential variables.
sudo chown -R root:root "$consumer" "$native_work" "$xts_tmp" "$KIT_SOURCE" "$INSTALLER_BUILDLIB" "$XTS_SOURCE"
docker run --rm --init --platform linux/amd64 --user 0:0 --cap-drop ALL --security-opt no-new-privileges \
    --network none --read-only --cpuset-cpus "$cpu" \
    --tmpfs /tmp:rw,nosuid,nodev,exec,size=8g --tmpfs /run:rw,nosuid,nodev,size=64m \
    --mount "type=bind,src=$inputs/forge,dst=/opt/forge,readonly" \
    --mount "type=bind,src=$inputs/crabc,dst=/opt/crabc,readonly" \
    --mount "type=bind,src=$inputs/empty-cargo,dst=/root/.cargo,readonly" \
    --mount "type=bind,src=$inputs/no-cargo,dst=$cargo_path,readonly" \
    --mount "type=bind,src=$KIT_SOURCE,dst=/consumer-xsh,readonly" \
    --mount "type=bind,src=$native_work,dst=/consumer-xsh/.work/native" \
    --mount "type=bind,src=$INSTALLER_BUILDLIB,dst=/consumer-buildlib,readonly" \
    --mount "type=bind,src=$XTS_SOURCE,dst=/consumer-xts,readonly" \
    --mount "type=bind,src=$xts_tmp,dst=/consumer-xts/.work/tmp" \
    --mount "type=bind,src=$consumer,dst=/consumer" \
    -e LC_ALL=C -e XSH_PREPARED_CACHE=off -e XSH_MODULE_PATH=. \
    -e TMPDIR=/consumer-xts/.work/tmp \
    -w /consumer-xts "$image" /bin/bash -euc '
      test ! -e /kit-producer-source && test ! -e /kit-producer
      if command -v cargo; then echo "unexpected Cargo access" >&2; exit 1; fi
      test ! -e /root/.cargo/registry
      test ! -e /consumer/result.json
      .work/tools/xsh dev/perf/consumers.xsh --mode precompiled --workload xts-emit-project \
        --native-kit-plan /consumer/plan.json --rounds 3 --warmup 1 --json /consumer/result.json
    ' 2>&1 | tee "$receipts/xts-native.log"

# Never accept a missing/unavailable row (the ordinary CLI can exit 0 then).
# Fixed workload baseline below was read from the exact T revision; verify
# receipt contents rather than just the gate's process status.
sudo jq -e --arg runtime "$KIT_REVISION" --arg buildlib "$INSTALLER_REVISION" \
    --arg xts "$XTS_REVISION" --arg manifest "$KIT_MANIFEST_SHA" --arg archive "$KIT_SHA" \
    --arg entry "$entry_sha" --slurpfile expected "$inputs/expected-identity.json" '
  def positive: type == "number" and . > 0;
  def digest: type == "string" and test("^[a-f0-9]{64}$");
  def dispatch:
    .dispatch | length > 0 and any(.[]; startswith("/consumer-xts/src/") and contains(".xsh."));
  def phase:
    .phases.decode.count > 0 and .phases.structure.count > 0
    and ([.phases[] | .count >= 0 and .ns >= 0] | all)
    and (if .mode == "trusted" then .phases.proof.count > 0 and .phases.full.count == 0
         elif .mode == "full" then .phases.full.count > 0 and .phases.proof.count == 0
         elif .mode == "oracle" then .phases.full.count > 0 and .phases.proof.count > 0
         else false end);
  def packages:
    (.package_members | map(.name)) as $names
    | ($names | length == (unique | length))
    and ((["compiled.rs","sources","image","proof"] - $names) == [])
    and (.package_members | all(.size > 0 and (.sha256 | digest) and (.mode == 420 or .mode == 493)));
  .modes == ["precompiled"] and .warmup == 1 and (.results | length == 1)
  and (.results[0] | .mode == "precompiled" and (.workloads | length == 1)
    and (.workloads[0] | .id == "xts-emit-project" and .mode == "precompiled" and .skipped == false
      and .gate == "ok" and .differences == [] and .precompiled.available == true
      and .rounds == 3 and .exit_status == 0 and (.samples | length == 3)
      and (.samples | all(.wall_ns | positive)) and .stdout_bytes == 560
      and .stdout_sha256 == "6f799699b6b0cda35ceab49ce22a012c3ec7229a5d878a68a0cd02ce0a19ab2a"
      and .stderr_bytes == 0 and .stderr_sha256 == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
      and .artifacts == [] and .instrumented == null
      and (.native_evidence | .identity == $expected[0] and .identity.runtime_revision == $runtime
        and .buildlib_revision == $buildlib and .xts_revision == $xts and .manifest_sha256 == $manifest
        and .archive_sha256 == $archive and .acquisition == "hit" and .installation == "publish"
        and (.artifact_sha256 | digest) and .program_sha256 == $entry
        and ([.acquire_install_wall_ns, .cold_build_wall_ns, .unchanged_rebuild_wall_ns,
              .cold_run_wall_ns, .unchanged_run_wall_ns] | all(positive))
        and ([.acquire_install_cpu_ns, .cold_build_cpu_ns, .unchanged_rebuild_cpu_ns,
              .cold_run_cpu_ns, .unchanged_run_cpu_ns] | all(type == "number" and . >= 0))
        and packages
        and (.diagnostics | map(.mode) == ["trusted","full","oracle"])
        and (.diagnostics | all(dispatch and phase)))))
  ' "$consumer/result.json" >/dev/null
sudo test -f "$consumer/installed/$KIT_SHA/manifest.json"
test "$(sudo sha256sum "$consumer/installed/$KIT_SHA/manifest.json" | cut -d ' ' -f1)" = "$KIT_MANIFEST_SHA"
printf '%s\n' 'Qualified one installed XTS row; no deployment, release, performance-ratio or ratchets claim.' | tee "$receipts/xts-qualification.txt"
