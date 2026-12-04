use pm.catalog
use pm.sources
use pm.types

proc main() [fs, net, env, error] {
  let target = types.parse_target(e"XSH_M1_TARGET"?)?
  let packages = catalog.load_for_target(p".", target)?.packages
  let arch = types.pm_target_arch(target)
  let cache = sources.source_cache_root(p".")?
  let items = sources.source_fetch_items(packages, arch)?
  var seen = []
  print "phase sources"
  for item in items {
    seen += [item.sha256]
    print f"sources cached {item.packages.join(",")} {item.urls[0]}"
  }
  let crates = sources.cargo_crate_fetch_items(cache, packages, arch)?
  print "phase crates"
  for item in crates {
    continue when item.sha256 in seen
    seen += [item.sha256]
    print f"sources cached {item.packages.join(",")} {item.urls[0]}"
  }
}
