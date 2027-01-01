##! Isolated XTS consumer entrypoint. Invoked directly with the locked XTS xsh.
guard !p"/kit-producer-source".exists(follow_symlinks: false) and !p"/kit-producer".exists(follow_symlinks: false) else {
  eprint "producer source or build directory is reachable"
  exit 1
}
guard process.which("cargo") is Err(_) and !p"/root/.cargo/registry".exists(follow_symlinks: false) else {
  eprint "unexpected Cargo or registry access"
  exit 1
}
guard !p"/consumer/result.json".exists(follow_symlinks: false) else {
  eprint "consumer report already exists"
  exit 1
}
let canonical = run.status /consumer-xts/.work/tools/xsh dev/perf/consumers.xsh --mode precompiled --workload xts-emit-project xts-emit-tinyspy xts-transpile-tinyspy xts-bundle-tinyspy stuff-worker-transpile stuff-dashboard-transpile voxl-bundles --native-kit-plan /consumer/plan.json --rounds 3 --warmup 1 --json /consumer/result.json
guard canonical.exited_with(0) else {
  eprint "canonical seven-row precompiled qualification failed"
  exit 3
}
let audit = run.status /consumer-xts/.work/tools/xsh /xts-step-audit.xsh
guard audit.exited_with(0) else {
  eprint "independent per-step native parity audit failed"
  exit 3
}
print "Canonical seven-row run and separate actual step audit completed; independent host verification required."
