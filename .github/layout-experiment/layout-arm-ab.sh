#!/usr/bin/env bash
# Manual scratch-only. Invoke from exact pilot root after applying both patches.
# Runner: ubuntu-26.04-arm; actions/checkout@v7.0.1 (LFS, no credentials);
# laputa-systems/buildlib/setup@v0.15.0 (cpython forge; .github/tools.lock.json);
# laputa-systems/buildlib/forge-restore@v0.15.0 (aarch64-unknown-linux-musl).
# Copy this file to .work/layout-arm-ab.sh before invocation; do not commit it.
set -euo pipefail
triple=aarch64-unknown-linux-musl
case_name=lint_format_invariance::layout_perturbation_preserves_lints_on_the_repository_corpus
[[ $(uname -sm) == 'Linux aarch64' ]]
if [[ ${1:-} == --inside ]]; then
  [[ $CARGO_BUILD_TARGET == "$triple" && $DIST_PROFILE == verification ]]
  cp -RP /opt/forge-install /opt/forge
  dir=/work/.work/layout-receipts
  mkdir -p "$dir"
  export PATH="/opt/cpython/bin:$PATH"
  unset LD_PRELOAD
  rustc --version --verbose
  date -u '+experiment build start: %FT%TZ'
  "$XSH_FORGE" test --locked --no-run --profile verification --target "$triple" \
    -p xsht --test integration --message-format=json > "$dir/build.jsonl"
  date -u '+experiment build end: %FT%TZ'
  binaries=$(python3 - "$dir/build.jsonl" <<'PY'
import sys, json
with open(sys.argv[1]) as f:
    products = [x for line in f if line.startswith("{")
                if (x := json.loads(line)).get("reason") == "compiler-artifact"
                and x.get("executable")]
tests = {(x["package_id"], x["executable"]) for x in products
         if x["target"]["kind"] == ["test"] and x["target"]["name"] == "integration"
         and x["profile"]["test"] is True}
apps = {(x["package_id"], x["executable"]) for x in products
        if x["target"]["kind"] == ["bin"] and x["target"]["name"] == "xsht"
        and x["profile"]["test"] is False}
assert len(tests) == len(apps) == 1, (tests, apps)
((test_pkg, test),) = tests
((app_pkg, app),) = apps
assert test_pkg == app_pkg, (test_pkg, app_pkg)
print(test)
print(app)
PY
  )
  mapfile -t products <<< "$binaries"
  [[ ${#products[@]} == 2 ]]
  binary=${products[0]}
  xsht=${products[1]}
  [[ -x $binary && -x $xsht && $(realpath "$xsht") == "/work/target/$triple/verification/xsht" ]]
  "$binary" "$case_name" --exact --list | grep -Fx "$case_name: test"
  sha256sum "$binary" "$xsht" | tee "$dir/binary.sha256"
  sample=0
  for mode in original reference reference original original reference; do
    sample=$((sample+1))
    file="$dir/sample-$sample-$mode.log"
    printf 'layout sample %d mode=%s\n' "$sample" "$mode"
    XSH_LAYOUT_EXPERIMENT="$mode" "$binary" "$case_name" --exact --nocapture --test-threads=1 2>&1 | tee "$file"
    grep -Fqx "layout experiment mode=$mode" "$file"
    grep -Fq 'test result: ok. 1 passed; 0 failed; 0 ignored;' "$file"
    [[ $(grep -c '^layout receipt ' "$file") == 1 ]]
    grep '^layout receipt ' "$file" > "$file.receipt"
    if [[ $sample != 1 ]]; then cmp "$dir/sample-1-original.log.receipt" "$file.receipt"; fi
    sha256sum -c "$dir/binary.sha256"
  done
  exit
fi
[[ $(git rev-parse HEAD) == 36fec7cd784d3aa32d74bd786034ca6923606b2f ]]
[[ $(git hash-object crates/xsht/src/format.rs) == be6c07209c7eab1623dedb6cb6331d2a31a2bdd9 ]]
[[ $(git hash-object crates/xsht/tests/lint_format_invariance.rs) == 2e85179a40115938455621c13414cfc348d854dc ]]
[[ $(git hash-object Cargo.lock) == cd594116d31cf0df31a371f7f356f98a6a45dd0b ]]
: "${FORGE_STORE:?CI Forge store not configured}"
mkdir -p .work/layout-docker .work/layout-receipts
export REAL_DOCKER="$(command -v docker)"
image="$(dev/bootstrap/xsh-run "$triple" dev/bootstrap/xsh-runtime.lock dev/ci_image.xsh)"
"$REAL_DOCKER" pull --platform linux/arm64 "$image"
[[ $("$REAL_DOCKER" image inspect --format '{{.Os}}/{{.Architecture}}' "$image") == linux/arm64 ]]
"$REAL_DOCKER" image inspect --format '{{.Id}} {{json .RepoDigests}}' "$image"
# Keep the exact pinned launcher mounts, profile, target flags and privileges;
# substitute only the final entry argv after checking its precise suffix.
cat > .work/layout-docker/docker <<'WRAPPER'
#!/usr/bin/env bash
set -euo pipefail
[[ $1 == run && $# -gt 4 && ${@: -3:1} == dev/ci_container.xsh && ${@: -2:1} == -- && ${@: -1} == --test-container ]]
exec "$REAL_DOCKER" "${@:1:$#-4}" /bin/bash /work/.work/layout-arm-ab.sh --inside
WRAPPER
chmod +x .work/layout-docker/docker
PATH="$PWD/.work/layout-docker:$PATH" XSH_CI_TARGET="$triple" \
  dev/bootstrap/xsh-run "$triple" dev/bootstrap/xsh-runtime.lock dev/ci_container.xsh -- test

