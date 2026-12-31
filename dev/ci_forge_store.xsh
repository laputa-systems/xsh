##! Bound the Forge store before CI saves it as a cache.
##! A build uses about 1 GB of the store, but the store keeps every earlier build as well. At 9 GB it filled the repository's cache limit, and
##! GitHub evicted it soon after each save.

const MOST = "2G"

proc main() [fs, process, env, error, io] {
  guard let named = env.get("FORGE_STORE") else { fail "FORGE_STORE is not set" }
  guard let runner = env.get("RUNNER_TEMP") else { fail "RUNNER_TEMP is not set" }
  # The runner's own user takes over the whole tree, so it has to be the one that this job made.
  guard named == f"{runner}/forge-store" and fs.stat(fp"{named}")?.kind == "dir" else { fail f"{named} is not this job's Forge store" }
  # A container wrote it as another user.
  run sudo chown "-R" f"{unix.id()?.euid}:{unix.id()?.egid}" -- $named
  run forge store gc "--max-size" $MOST
}
