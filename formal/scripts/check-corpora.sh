#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
repo_root=$(git rev-parse --show-toplevel)
corpora_dir="$repo_root/formal/corpora"

# Each scripts/<name>.lean prints a corpus that a `production_matches_lean_*`
# Rust test reads from corpora/<name>.txt. Large corpora are committed gzipped.
corpora=(
  ApplicationProvenanceCases
  ArithCases
  AuthoredCallableCases
  AuthoredTailCases
  CleanupOrderCases
  CleanupPolicyCases
  ContextualResultCases
  ConversionCases
  DeadlinePolicyCases
  DefaultParameterCases
  EffectCases
  EffectSolverCases
  EffectPredicateCases
  FiniteIterationCases
  GuardControlCases
  GuardedPostfixCases
  MembershipCases
  MembershipPreparedCases
  OrdinaryInvocationCases
  OrdinaryIterationCases
  OrdinaryJoinCases
  OrdinaryScopeCases
  PayloadStoreCases
  ProducerCallbackCases
  ProfileCases
  QuantifiedRowCases
  ResultControlCases
  ResultDiagnosticsCases
  ReturnDomainCases
  StatementCases
  StatementPositionCases
  StatusConditionCases
  VariadicLayoutCases
)
gzipped=(EffectPredicateCases)

usage() {
  cat >&2 <<'EOF'
usage: scripts/check-corpora.sh
       scripts/check-corpora.sh --write

Regenerates every Lean corpus under scripts/*Cases.lean with `lean --run` and
fails when one differs from the committed copy in corpora/. With --write,
replaces the committed copies instead. The finite-model generators below also regenerate
native tests under formal/tests/scripts. Run scripts/audit-axioms.sh
first: it builds the modules the generators import.
EOF
}

write=false
case $# in
  0) ;;
  1) [[ $1 == --write ]] || { usage; exit 2; }; write=true ;;
  *) usage; exit 2 ;;
esac

export LEAN_PATH="$repo_root/.work/formal-build/lib/lean"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

committed_path() {
  local name=$1
  if [[ " ${gzipped[*]} " == *" $name "* ]]; then
    printf '%s/%s.txt.gz\n' "$corpora_dir" "$name"
  else
    printf '%s/%s.txt\n' "$corpora_dir" "$name"
  fi
}

status=0
for name in "${corpora[@]}"; do
  generated="$tmp/$name.txt"
  lean --run "scripts/$name.lean" >"$generated"
  committed=$(committed_path "$name")
  if $write; then
    mkdir -p "$corpora_dir"
    if [[ $committed == *.gz ]]; then
      gzip -9n -c "$generated" >"$committed"
    else
      cp "$generated" "$committed"
    fi
    printf 'wrote %s (%s rows)\n' "${committed#"$repo_root"/}" "$(($(wc -l <"$generated") - 1))"
    continue
  fi
  if [[ ! -f $committed ]]; then
    printf 'missing committed corpus %s: run formal/scripts/check-corpora.sh --write\n' "${committed#"$repo_root"/}" >&2
    status=1
    continue
  fi
  if [[ $committed == *.gz ]]; then
    gzip -dc "$committed" >"$tmp/$name.committed"
  else
    cp "$committed" "$tmp/$name.committed"
  fi
  if cmp -s "$generated" "$tmp/$name.committed"; then
    printf 'ok %s (%s rows)\n' "$name" "$(($(wc -l <"$generated") - 1))"
  else
    printf '%s differs from the committed %s: the Lean model changed. Run formal/scripts/check-corpora.sh --write, then the production_matches_lean_ Rust tests\n' \
      "$name" "${committed#"$repo_root"/}" >&2
    diff "$tmp/$name.committed" "$generated" | head -20 >&2 || true
    status=1
  fi
done

# These finite models emit native tests, not Rust-read corpora.
for entry in ListExecutionCases:test-list-execution ListSpliceCases:test-list-splice MapLiteralCases:test-map-literal ListAccessCases:test-list-access RecordUpdateCases:test-record-update; do
  name=${entry%%:*}
  native=${entry#*:}
  generated="$tmp/$name.xsh"
  committed="$repo_root/formal/tests/scripts/$native.xsh"
  lean --run "scripts/$name.lean" >"$generated"
  if $write; then
    cp "$generated" "$committed"
    printf 'wrote %s\n' "${committed#"$repo_root"/}"
  elif cmp -s "$generated" "$committed"; then
    printf 'ok %s (generated native tests)\n' "$name"
  else
    printf '%s differs from %s: run formal/scripts/check-corpora.sh --write\n' \
      "$name" "${committed#"$repo_root"/}" >&2
    status=1
  fi
done

# SpecCases writes native tests from the repository root. The finite-model
# generators above print native tests; the remaining generators print corpora.
for script in scripts/*Cases.lean; do
  name=$(basename "$script" .lean)
  if [[ "$name" == SpecCases ]]; then
    (cd "$repo_root" && TMPDIR="$repo_root/.work/tmp" LAKE_CACHE_DIR="$repo_root/.work/lake-cache" \
      lake --dir="$repo_root/.work" --file="$repo_root/formal/lakefile.toml" exe spec-cases --check) || status=1
  elif [[ "$name" == ListExecutionCases || "$name" == ListSpliceCases || "$name" == MapLiteralCases || "$name" == ListAccessCases || "$name" == RecordUpdateCases ]]; then
    continue # The native generator was checked above.
  elif grep -q '^def main' "$script" && [[ " ${corpora[*]} " != *" $name "* ]]; then
    printf 'corpus script %s is not checked: add it to formal/scripts/check-corpora.sh\n' "$script" >&2
    status=1
  fi
done

exit "$status"
