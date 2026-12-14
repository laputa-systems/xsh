#!/usr/bin/env bash
set -Eeuo pipefail

# The XSH that runs the corpus tools: XSH_TOOL, else the first xsh on PATH. It is
# resolved before the pinned compiler products reach PATH, so the tools never run
# on the product that is under test.
tool_xsh=${XSH_TOOL:-$(command -v xsh || true)}

# resolve_path TARGET prints the absolute path with symlinks resolved through
# the part that exists; a missing rest is kept as written.
resolve_path() {
  local target=$1 rest=
  [[ $target == /* ]] || target=$PWD/$target
  while [[ $target != / && ! -e $target && ! -L $target ]]; do
    target=${target%/}
    rest=/${target##*/}$rest
    target=${target%/*}
    [[ -n $target ]] || target=/
  done
  target=$(realpath -- "$target")
  [[ -n ${target%/}$rest ]] || rest=/
  printf '%s%s\n' "${target%/}" "$rest"
}

# corpus_tool NAME ARGS... runs dev/performance/corpus/NAME.xsh of this checkout.
corpus_tool() {
  local script=$1
  shift
  if [[ -z $tool_xsh || ! -x $tool_xsh ]]; then
    printf 'corpus tools need an xsh: put it on PATH or set XSH_TOOL\n' >&2
    return 2
  fi
  XSH_MODULE_PATH=$repo/dev "$tool_xsh" "$repo/dev/performance/corpus/$script.xsh" -- "$@"
}

if (($# != 7)); then
  printf 'usage: %s XSH_ROOT XSH_REV LAPUTA_ROOT LAPUTA_REV INVENTORY SITE_IDS OUTPUT_DIR\n' "$0" >&2
  exit 2
fi

xsh_root=$(cd "$1" && pwd)
xsh_revision=$2
laputa_root=$(cd "$3" && pwd)
laputa_revision=$4
inventory=$(cd "$(dirname "$5")" && pwd)/$(basename "$5")
site_ids=$6
output=$(resolve_path "$7")
repo=$(git rev-parse --show-toplevel)
exclude=$(git -C "$repo" rev-parse --git-path info/exclude)
if ! awk '$0 == ".work/" || $0 == "/.work/" { found = 1 } END { exit !found }' "$exclude" || \
  ! git -C "$repo" check-ignore -q --no-index .work/tmp/performance-corpus-views; then
  printf '.work/ must be ignored through %s before the view preparation creates scratch\n' "$exclude" >&2
  exit 1
fi

case "$output" in
  "$repo"/.work/tmp/*) ;;
  *) printf 'output directory must be under %s/.work/tmp\n' "$repo" >&2; exit 1 ;;
esac
[[ ! -e $output && ! -L $output ]]
[[ -f $inventory ]]

verify_source() {
  [[ $(git -C "$xsh_root" rev-parse --show-toplevel) == "$xsh_root" ]]
  [[ $(git -C "$laputa_root" rev-parse --show-toplevel) == "$laputa_root" ]]
  [[ $(git -C "$xsh_root" rev-parse --verify HEAD^{commit}) == "$xsh_revision" ]]
  [[ $(git -C "$laputa_root" rev-parse --verify HEAD^{commit}) == "$laputa_revision" ]]
  [[ -z $(git -C "$xsh_root" status --porcelain) ]]
  [[ -z $(git -C "$laputa_root" status --porcelain) ]]
}

verify_source
mkdir -p "$output/original/xsh" "$output/original/laputa" \
  "$output/reduced/xsh" "$output/reduced/laputa" "$output/tmp"
export TMPDIR=$output/tmp
git -C "$xsh_root" archive "$xsh_revision" | tar -x -C "$output/original/xsh"
git -C "$laputa_root" archive "$laputa_revision" | tar -x -C "$output/original/laputa"
cp -a "$output/original/xsh/." "$output/reduced/xsh/"
cp -a "$output/original/laputa/." "$output/reduced/laputa/"
corpus_tool apply_spans \
  "$inventory" "$site_ids" "$xsh_revision" "$laputa_revision" \
  "$output/reduced/xsh" "$output/reduced/laputa"
verify_source
