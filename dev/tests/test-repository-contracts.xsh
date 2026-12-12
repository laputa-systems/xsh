use checks.applets
use checks.exclusions
use checks.inventory
use checks.origins

proc uutils_root() [env] -> Path? {
  let root = env.get("UUTILS_ROOT") ?? ""
  if root == "" { null } else { fp"{root}" }
}

test test_core_options_do_not_gain_discard_buckets {
  print (applets.ignored_options(p".")?)
}

test test_core_kernel_state_uses_typed_domain_apis {
  print (applets.kernel_reads(p".")?)
}

test test_native_origin_exclusions_are_exact_and_explained {
  print (exclusions.check(p".", uutils_root: uutils_root())?)
}

test test_command_inventory_matches_sources_and_pinned_scope { |ctx|
  test.timeout(ctx, 600s)
  print (inventory.check(p".", uutils_root: uutils_root())?)
}

test test_native_origins_cover_the_frozen_behavior {
  print (origins.check(p".")?)
}
