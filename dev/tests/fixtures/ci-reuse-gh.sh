#!/bin/sh
dir=$(dirname "$0")
case "$*" in
  "api --method GET repos/laputa-systems/xsh/actions/artifacts?name=test-tree-$TREE&per_page=100")
    if [ "$QUERY_ERROR" = yes ]; then echo "fixture API failure" >&2; exit 69; fi
    cat "$dir/artifacts.json" ;;
  "api --method GET repos/laputa-systems/xsh/actions/runs/"*"/jobs?filter=latest&per_page=100")
    id=${4#repos/laputa-systems/xsh/actions/runs/}; id=${id%%/*}
    cat "$dir/jobs-$id.json" ;;
  "api --method GET repos/laputa-systems/xsh/actions/runs/"*)
    cat "$dir/run-${4##*/}.json" ;;
  *) echo "unexpected gh request: $*" >&2; exit 70 ;;
esac
