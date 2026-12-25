#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
repo_root=$(git rev-parse --show-toplevel)
work_root="$repo_root/.work"
tmp_root="$work_root/tmp"
lake_cache="$work_root/lake-cache"
lakefile="$repo_root/formal/lakefile.toml"

prepare_work_root() {
  local exclude_path
  exclude_path=$(git rev-parse --git-path info/exclude)
  if ! rg -qxF '.work/' "$exclude_path"; then
    printf '.work/\n' >>"$exclude_path"
  fi
  mkdir -p "$tmp_root" "$lake_cache"
}

lake_project() {
  TMPDIR="$tmp_root" LAKE_CACHE_DIR="$lake_cache" \
    lake --dir="$work_root" --file="$lakefile" "$@"
}

usage() {
  cat >&2 <<'EOF'
usage: scripts/audit-axioms.sh
       scripts/audit-axioms.sh --self-test

Builds and audits every Lean module under formal/ except audit scripts.
Only propext, Quot.sound, and Classical.choice are permitted dependencies.
Every closed obligation in coverage.json must name a theorem in a project module.
EOF
}

load_project_modules() {
  local source module source_list
  source_list=$(rg --files -g '*.lean' -g '!scripts/**' | LC_ALL=C sort)
  [[ -n "$source_list" ]] || {
    printf 'no formal Lean modules found\n' >&2
    return 2
  }

  project_modules=()
  while IFS= read -r source; do
    module=${source%.lean}
    module=${module//\//.}
    if [[ ! "$module" =~ ^[A-Za-z_][A-Za-z0-9_.]*$ ]]; then
      printf 'unsupported Lean module path: %s\n' "$source" >&2
      return 2
    fi
    project_modules+=("$module")
  done <<<"$source_list"

  if [[ ! " ${project_modules[*]} " == *" Xsh "* ]]; then
    printf 'formal root module Xsh.lean is missing\n' >&2
    return 2
  fi
}

build_project_modules() {
  lake_project build "${project_modules[@]}"
}

closed_roots() {
  jaq -r '.universal_theorems[] | select(.status == "closed") | .declaration' coverage.json
}

audit_source() {
  local prefix=$1
  local roots=${2-}
  local root
  if [[ $# -lt 2 ]]; then
    roots=$(closed_roots)
  fi
  {
    printf 'import Lean\n'
    for module in "${project_modules[@]}"; do
      printf 'import %s\n' "$module"
    done
    printf 'def xshAuditProjectModules : Array Lean.Name := #[\n'
    for module in "${project_modules[@]}"; do
      printf '  `%s,\n' "$module"
    done
    printf ']\n'
    printf 'def xshClosedRoots : Array Lean.Name := #[\n'
    while IFS= read -r root; do
      [[ -n "$root" ]] && printf '  `%s,\n' "$root"
    done <<<"$roots"
    printf ']\n'
    if [[ -n "$prefix" ]]; then
      printf '%s\n' "$prefix"
    fi
    cat scripts/AuditAxioms.lean
  } | lake_project env lean -j 4 -M 8192 --stdin
}

expect_rejected() {
  local label=$1
  local expected=$2
  local prefix=$3
  local roots=${4-}
  local output status=0

  output=$(audit_source "$prefix" "$roots" 2>&1) || status=$?
  if (( status == 0 )); then
    printf 'negative control unexpectedly passed: %s\n' "$label" >&2
    return 1
  fi
  if [[ "$output" != *"$expected"* ]]; then
    printf 'negative control failed for another reason: %s\n%s\n' "$label" "$output" >&2
    return 1
  fi
  printf 'rejected %s negative control\n' "$label"
}

self_test() {
  local custom_control native_control sorry_control unsafe_control
  local pair tag_control index_control unfold_control override_control extern_control single_control
  custom_control=$'namespace OutsideXsh\naxiom forbidden : True\ntheorem customRoot : True := forbidden\nend OutsideXsh'
  native_control=$'namespace OutsideXsh\ntheorem nativeRoot : 7 = 7 := by native_decide\nend OutsideXsh'
  sorry_control=$'namespace OutsideXsh\ntheorem sorryRoot : True := by sorry\nend OutsideXsh'

  unsafe_control=$'namespace OutsideXsh\nunsafe def forbidden : Nat := 0\nend OutsideXsh'
  # The audit accepts this pair, so each control below fails for its one change.
  pair=$'set_option genCtorIdx false\nnamespace OutsideXsh\ninductive Pair where | left | right\ndef Pair.ctorIdx (x : Pair) : Nat := Pair.casesOn x 0 1\nunsafe def Pair.ctorIdx._impl (x : Pair) : Nat := getObjTagNat x\nattribute [implemented_by Pair.ctorIdx._impl] Pair.ctorIdx\nend OutsideXsh'
  tag_control=${pair/'getObjTagNat x'/0}
  index_control=${pair/'casesOn x 0 1'/'casesOn x 1 0'}
  unfold_control=${index_control/'unsafe def'/$'def Pair.ctorIdx._sunfold (x : Pair) : Nat := Pair.casesOn x 0 1\nunsafe def'}
  override_control=${pair/'unsafe def'/$'def Pair.other (_ : Pair) : Nat := 7\n@[implemented_by Pair.other] unsafe def'}
  extern_control=${pair/'unsafe def'/'@[extern "other_symbol"] unsafe def'}
  single_control=${pair/'| left | right'/'| left'}
  single_control=${single_control/'casesOn x 0 1'/'casesOn x 0'}

  expect_rejected custom 'project axiom declaration rejected: OutsideXsh.forbidden' "$custom_control"
  expect_rejected native 'project axiom declaration rejected: OutsideXsh.nativeRoot._native.native_decide.' "$native_control"
  expect_rejected sorry 'sorryRoot depends on forbidden axioms' "$sorry_control"
  expect_rejected unsafe 'unsafe project declaration rejected: OutsideXsh.forbidden' "$unsafe_control"
  expect_rejected constructor-tag 'unsafe project declaration rejected: OutsideXsh.Pair.ctorIdx._impl' "$tag_control"
  expect_rejected constructor-index 'unsafe project declaration rejected: OutsideXsh.Pair.ctorIdx._impl' "$index_control"
  expect_rejected constructor-unfold 'unsafe project declaration rejected: OutsideXsh.Pair.ctorIdx._impl' "$unfold_control"
  expect_rejected constructor-override 'unsafe project declaration rejected: OutsideXsh.Pair.ctorIdx._impl' "$override_control"
  expect_rejected constructor-extern 'unsafe project declaration rejected: OutsideXsh.Pair.ctorIdx._impl' "$extern_control"
  expect_rejected single-constructor 'unsafe project declaration rejected: OutsideXsh.Pair.ctorIdx._impl' "$single_control"
  expect_rejected missing-root 'closed proof root is not a declaration: Xsh.Absent.root' '' 'Xsh.Absent.root'
  expect_rejected non-theorem-root 'closed proof root is not a theorem: Xsh.Foundation.Word32.decode?' '' 'Xsh.Foundation.Word32.decode?'
  expect_rejected outside-root 'closed proof root is outside the project modules: Nat.add_comm' '' 'Nat.add_comm'
}

prepare_work_root
load_project_modules
build_project_modules

if [[ ${1:-} == --self-test ]]; then
  [[ $# -eq 1 ]] || { usage; exit 2; }
  self_test
  exit
fi

if [[ $# -ne 0 ]]; then
  usage
  exit 2
fi

audit_source ''
