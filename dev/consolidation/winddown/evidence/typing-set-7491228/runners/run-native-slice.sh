#!/usr/bin/env bash
set -Eeuo pipefail
readonly root=/home/josh/d/laputa-systems/xsh
readonly lane=$root/.work/wt/typing-set-proof
readonly product_dir=${1:?qualified product directory is required}
readonly scratch=$root/.work/tmp/typing-set-proof/native
readonly image=sha256:3b8b01330d40d578781f6391fe25f7b86ef5efdae5628e6eec9bf30487d8852c
readonly native_lock=$root/.work/consolidation/infra/native-suite.lock
mkdir -p "$scratch/tmp"
exec 9>"$native_lock"
flock -w 1800 -x 9
docker run --rm --init --platform linux/amd64 --cpuset-cpus=12-15 --cpus=4 --memory=8g --memory-swap=8g --network=none --entrypoint /bin/bash \
  --volume "$lane:/work:ro" \
  --volume "$product_dir:/products:ro" \
  --volume "$scratch:/scratch:rw" \
  --workdir /work \
  --env PATH=/products:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  --env TMPDIR=/scratch/tmp \
  --env LC_ALL=C --env TZ=UTC \
  "$image" -c 'set -euo pipefail
xsht=/products/xsht
cases=(
  "tests/xsh/local-inference.xsh::mutable_empty_set_infers_one_element_type_from_branches_and_loops"
  "tests/xsh/local-inference.xsh::mutable_empty_set_rejects_incompatible_and_unsupported_elements"
  "tests/xsh/local-inference.xsh::empty_set_without_mutable_local_seed_still_needs_context"
  "tests/xsh/set.xsh::test_set_module_constructs_sets_and_names_the_removed_functions"
  "tests/xsh/api-tool.xsh::test_api_local_inference_describes_one_fixed_type_and_static_contributions"
  "tests/xsh/local-inference.xsh::empty_list_collects_loop_contributions_before_earlier_reads"
  "tests/xsh/local-inference.xsh::empty_list_method_assignments_preserve_the_same_monomorphic_identity"
  "tests/xsh/local-inference.xsh::nullable_local_has_one_fixed_optional_type"
  "tests/xsh/local-inference.xsh::nullable_local_rejects_incompatible_branch_contributions"
  "tests/xsh/local-inference.xsh::immutable_null_and_discarded_inert_literals_keep_their_types"
  "tests/xsh/local-inference.xsh::earlier_nullable_operations_use_the_fixed_solved_type"
  "tests/xsh/local-inference.xsh::explicit_empty_map_infers_key_and_value_from_indexed_writes"
  "tests/xsh/local-inference.xsh::authored_immutable_collection_contract_is_shared_by_aliases"
  "tests/xsh/local-inference.xsh::unannotated_empty_local_is_one_monomorphic_hole_across_aliases"
  "tests/xsh/defer-blocks.xsh::test_defer_block_restores_mutable_capture_types"
)
: >/scratch/summary.tsv
index=0
for selector in "${cases[@]}"; do
  index=$((index + 1))
  test_log=$(printf "%02d" "$index")
  if "$xsht" test --exact "$selector" >"/scratch/$test_log.stdout" 2>"/scratch/$test_log.stderr"; then status=0; else status=$?; fi
  printf "%s\t%s\n" "$status" "$selector" >>/scratch/summary.tsv
done
cat /scratch/summary.tsv
passed=0
failed=0
while IFS="$(printf "\t")" read -r status selector; do
  if [ "$status" = 0 ]; then passed=$((passed + 1)); else failed=$((failed + 1)); fi
done </scratch/summary.tsv
printf "passed=%d failed=%d total=%d\n" "$passed" "$failed" "$((passed + failed))"
[ "$failed" -eq 0 ]
' >"$scratch/docker.stdout" 2>"$scratch/docker.stderr"
