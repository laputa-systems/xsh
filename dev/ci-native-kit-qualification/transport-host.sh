#!/usr/bin/env bash
# Shared same-run transport verification. Source from a fresh qualification job; never extracts or runs kit members.
set -euo pipefail
: "${KIT_REVISION:?}" "${INSTALLER_REVISION:?}" "${KIT_HOST:?}" "${KIT_SOURCE:?}" "${KIT_BUILDLIB:?}" "${INSTALLER_BUILDLIB:?}" "${QUAL_DRIVER:?}" "${KIT_ARTIFACT:?}" "${KIT_SHA:?}" "${KIT_SIZE:?}" "${KIT_MANIFEST_SHA:?}" "${KIT_ENVELOPE:?}" "${KIT_PRODUCER_REVISION:?}" "${KIT_TRANSLATOR_SHA:?}" "${KIT_DESCRIPTOR_SHA:?}" "${GITHUB_RUN_ID:?}" "${GITHUB_RUN_ATTEMPT:?}" "${GITHUB_SHA:?}"
triple=x86_64-unknown-linux-musl
transport_revision=c15befa75a744f5b6f6e3b48de2b0691a8894096
digest() { sha256sum "$1" | cut -d ' ' -f1; }
now() { python3 -c 'import time; print(time.monotonic_ns())'; }
[[ "$KIT_REVISION" =~ ^[a-f0-9]{40}$ && "$INSTALLER_REVISION" =~ ^[a-f0-9]{40}$ ]]
[[ "$KIT_SHA" =~ ^[a-f0-9]{64}$ && "$KIT_MANIFEST_SHA" =~ ^[a-f0-9]{64}$ && "$KIT_ENVELOPE" =~ ^[a-f0-9]{64}$ && "$KIT_SIZE" =~ ^[1-9][0-9]*$ ]]
[[ "$KIT_PRODUCER_REVISION" == "$KIT_REVISION" && "$KIT_TRANSLATOR_SHA" =~ ^[a-f0-9]{64}$ && "$KIT_DESCRIPTOR_SHA" =~ ^[a-f0-9]{64}$ ]]
[[ "$GITHUB_RUN_ID" =~ ^[0-9]+$ && "$GITHUB_RUN_ATTEMPT" =~ ^[0-9]+$ && "$GITHUB_SHA" =~ ^[a-f0-9]{40}$ ]]
test "$KIT_ARTIFACT" = "xsh-native-kit-$KIT_REVISION-$triple-verification-$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
docker info --format '{{json .SecurityOptions}}' | jq -e 'type == "array" and all(.[]; contains("name=rootless") | not)' > /dev/null
test "$(git -C "$KIT_SOURCE" rev-parse HEAD)" = "$KIT_REVISION"
test "$(git -C "$KIT_BUILDLIB" rev-parse HEAD)" = "$transport_revision"
test "$(git -C "$INSTALLER_BUILDLIB" rev-parse HEAD)" = "$INSTALLER_REVISION"
test -z "$(git -C "$KIT_SOURCE" status --porcelain --untracked-files=all)"
test -z "$(git -C "$INSTALLER_BUILDLIB" status --porcelain --untracked-files=all)"
inputs="$KIT_HOST/inputs"
handoff="$KIT_HOST/handoff"
receipts="$KIT_HOST/receipts"
archive="$handoff/runtime-kit.tar.xz"
manifest="$handoff/manifest.json"
descriptor="$handoff/descriptor.json"
expected_files=(descriptor.json envelope.sha256 envelope.txt manifest.json pack.txt runtime-kit.tar.xz)
test -d "$handoff" && test ! -L "$handoff"
mapfile -d '' -t actual_files < <(LC_ALL=C find "$handoff" -mindepth 1 -maxdepth 1 -printf '%f\0' | LC_ALL=C sort -z)
test "${#actual_files[@]}" = "${#expected_files[@]}"
for i in "${!expected_files[@]}"; do
    test "${actual_files[i]}" = "${expected_files[i]}"
    test -f "$handoff/${expected_files[i]}" && test ! -L "$handoff/${expected_files[i]}"
done
test "$(digest "$archive")" = "$KIT_SHA"
test "$(wc -c < "$archive" | tr -d ' ')" = "$KIT_SIZE"
test "$(digest "$manifest")" = "$KIT_MANIFEST_SHA"
test "$(digest "$descriptor")" = "$KIT_DESCRIPTOR_SHA"
printf 'archive_sha256=%s archive_size=%s manifest_sha256=%s\n' "$KIT_SHA" "$KIT_SIZE" "$KIT_MANIFEST_SHA" | cmp - "$handoff/pack.txt"
test "$(digest "$inputs/envelope.txt")" = "$KIT_ENVELOPE"
test "$(cat "$inputs/envelope.sha256")" = "$KIT_ENVELOPE"
test "$(cat "$handoff/envelope.sha256")" = "$KIT_ENVELOPE"
cmp "$inputs/envelope.txt" "$handoff/envelope.txt"
# The manifest digest came from the producer job output, never from a self-asserted transport descriptor.
translator=$(jq -er '[.members[] | select(.name == "bin/native-lex")] | if length == 1 then .[0].sha256 else error("missing or duplicate translator") end' "$manifest")
[[ "$translator" =~ ^[a-f0-9]{64}$ ]]
test "$translator" = "$KIT_TRANSLATOR_SHA"
jq -e --arg rev "$KIT_REVISION" --arg target "$triple" --arg envelope "$KIT_ENVELOPE"     '.source_revision == $rev and .target == $target and .profile == "verification" and .envelope == $envelope' "$manifest" >/dev/null
jq -e --arg rev "$KIT_REVISION" --arg target "$triple" --arg envelope "$KIT_ENVELOPE"     --arg translator "$translator" --arg archive "$KIT_SHA" --argjson size "$KIT_SIZE" --arg manifest "$KIT_MANIFEST_SHA"     '(keys == ["archive","identity","manifest_sha256","schema"]) and .schema == 1 and .identity == {runtime_revision:$rev,target:$target,profile:"verification",toolchain_envelope:$envelope,translator_sha256:$translator} and .archive == {sha256:$archive,size:$size} and .manifest_sha256 == $manifest' "$descriptor" >/dev/null
jq -n --arg rev "$KIT_REVISION" --arg target "$triple" --arg envelope "$KIT_ENVELOPE" --arg translator "$translator"     '{runtime_revision:$rev,target:$target,profile:"verification",toolchain_envelope:$envelope,translator_sha256:$translator}' > "$inputs/expected-identity.json"
jq -n --slurpfile expected "$inputs/expected-identity.json" --arg revision "$KIT_REVISION" --arg target "$triple"     --arg archive "$KIT_SHA" --argjson size "$KIT_SIZE" --arg manifest "$KIT_MANIFEST_SHA"     '{schema:1,identity:$expected[0],manifest_sha256:$manifest,archive:{name:"runtime-kit.tar.xz",version:$revision,sha256:$archive,size:$size,urls:[],role:"native-kit",target:$target,license:null,purpose:null,extra:{}}}' > "$inputs/kit-pin.json"
cp "$descriptor" "$manifest" "$handoff/pack.txt" "$inputs/envelope.txt" "$inputs/expected-identity.json" "$inputs/kit-pin.json" "$receipts/"
printf 'runtime_revision=%s\nartifact=%s\narchive_sha256=%s\narchive_size=%s\nmanifest_sha256=%s\nenvelope_sha256=%s\ntranslator_sha256=%s\ndescriptor_sha256=%s\ncaller_revision=%s\nrun_id=%s\nrun_attempt=%s\n' "$KIT_PRODUCER_REVISION" "$KIT_ARTIFACT" "$KIT_SHA" "$KIT_SIZE" "$KIT_MANIFEST_SHA" "$KIT_ENVELOPE" "$KIT_TRANSLATOR_SHA" "$KIT_DESCRIPTOR_SHA" "$GITHUB_SHA" "$GITHUB_RUN_ID" "$GITHUB_RUN_ATTEMPT" > "$receipts/producer-output-identities.txt"

