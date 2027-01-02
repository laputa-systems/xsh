##! Bound the Kache directory of a Forge build before CI saves it as a cache.
##! A build uses about 0.5 GB of it, but it keeps every earlier build as well. An unbounded store once filled the repository's cache
##! limit at 9 GB, and GitHub evicted it soon after each save.

const MOST = "1GiB"

proc main() [fs, process, env, error, io] {
  guard let named = env.get("FORGE_STORE") else { fail "FORGE_STORE is not set" }
  guard let runner = env.get("RUNNER_TEMP") else { fail "RUNNER_TEMP is not set" }
  # The runner's own user takes over the whole tree, so it has to be the one that this job made.
  guard named == f"{runner}/forge-store" and fs.stat(fp"{named}")?.kind == "dir" else { fail f"{named} is not this job's build cache" }
  # A container wrote it as another user.
  run sudo chown "-R" f"{unix.id()?.euid}:{unix.id()?.egid}" -- $named
  run env f"KACHE_CACHE_DIR={named}" f"KACHE_MAX_SIZE={MOST}" kache gc
}
