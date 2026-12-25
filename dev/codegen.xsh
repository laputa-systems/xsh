##! Which codegen backend compiles a Cargo step: Forge or LLVM.
##!
##! Forge is the default for every Cargo build this tooling runs (development,
##! CI, tests, benchmarks and tools). `XSH_CODEGEN=llvm` selects rustc's LLVM
##! backend; the dist release workflow sets it, because releases stay on LLVM
##! for now. `XSH_CODEGEN=forge` requires Forge and fails when it is missing.
##! Unset, Forge is used when `forge` is on PATH with its backend beside it, as
##! the buildlib `forge` tool installs it, and LLVM otherwise. `XSH_FORGE`
##! names a `forge` executable to use in place of the one on PATH.
##!
##! Forge runs a Cargo command as `forge <command>`, so a Forge step is the same
##! argv with `forge` in place of `cargo`, and `FORGE_BACKEND` names the backend
##! unless the environment already does. Coverage steps stay on LLVM, because
##! they need LLVM's instrumentation. Dist steps stay on LLVM unless
##! `XSH_CODEGEN=forge` selects them on a Linux target, and then pass
##! `--no-store --no-llvm-fallback`.
use stage_contract as contract

## Selecting a backend the environment cannot provide.
export error CodegenError =
  UnknownBackend(value: Str) |
  MissingForge(detail: Str) |
  UnsupportedTarget(target: Str)

## The variable that selects the backend.
export const variable = "XSH_CODEGEN"

## Cargo commands Forge compiles; every other Cargo command runs as written.
export const forge_commands = ["build", "run", "test", "bench", "check", "clippy", "doc", "rustc"]

## Linux targets whose dist steps explicit `XSH_CODEGEN=forge` may compile.
export const dist_targets = ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"]

# The backend libraries `forge` looks for beside itself, in `../lib`.
const backend_names = ["librustc_codegen_forge.so", "librustc_codegen_forge.dylib"]

## The environment that keeps a step on LLVM and the system's linker.
export type TestEnvironment = {XSH_CODEGEN: Str, XSH_DEV_LINKER: Str}

## A step as it runs: the command, and the backend Forge loads, if any.
export type Selection = {spec: contract.CommandSpec, backend: Str?}

## The environment of native test runs. Tests drive these dev modules with
## stand-in `cargo` tools, so their Cargo steps must stay as written whatever
## backend and linker the run around them selected.
export pure test_environment() -> TestEnvironment {
  {XSH_CODEGEN: "llvm", XSH_DEV_LINKER: "system"}
}

pure is_dist(spec: contract.CommandSpec) -> Bool {
  spec.stage.starts_with("dist")
}

pure is_coverage(spec: contract.CommandSpec) -> Bool {
  spec.stage.starts_with("coverage")
}

## Whether a Forge build could replace this Cargo step.
export pure compiles(spec: contract.CommandSpec) -> Bool {
  return false unless spec.executable == "cargo" and spec.argv.len() >= 2
  return false when is_coverage(spec)

  spec.argv[1] in forge_commands
}

## The step with `forge` in place of `cargo`.
export pure forge_spec(spec: contract.CommandSpec, forge: Str) -> contract.CommandSpec {
  {...spec, executable: forge, argv: ["forge", @spec.argv[1..]]}
}

pure dist_forge_spec(spec: contract.CommandSpec, forge: Str) -> contract.CommandSpec {
  let selected = forge_spec(spec, forge)
  {...selected, argv: [@selected.argv, "--no-store", "--no-llvm-fallback"]}
}

# The backend beside an installed `forge`, if present.
proc backend_beside(forge: Path) [fs, error] -> Str? {
  let lib = fp"{forge.parent().parent()}/lib"
  for name in backend_names {
    let candidate = fp"{lib}/{name}"
    return candidate.display() when candidate.exists()
  }

  null
}

## Chooses the backend for one step from `XSH_CODEGEN` and the installed tools.
export proc select(spec: contract.CommandSpec) [fs, process, env, error] -> Result[Selection, Error] {
  let unchanged = Selection(spec:, backend: null)
  return unchanged unless compiles(spec)

  let choice = env.get_or(variable, "")?
  guard choice in ["", "forge", "llvm"] else {
    return Err(CodegenError.UnknownBackend(value: choice))
  }
  if is_dist(spec) {
    return unchanged when choice != "forge"
    guard spec.target in dist_targets else {
      return Err(CodegenError.UnsupportedTarget(target: spec.target))
    }
  }
  return unchanged when choice == "llvm"
  let required = choice == "forge"

  let named = env.get_or("XSH_FORGE", "")?
  if let Ok(forge) = if named != "" { Ok(fp"{named}") } else { process.which("forge") } {
    let configured = env.get_or("FORGE_BACKEND", "")?
    let selected = if is_dist(spec) { dist_forge_spec(spec, forge.display()) } else { forge_spec(spec, forge.display()) }
    return Selection(selected, null) when configured != ""
    if let backend = backend_beside(forge) {
      return Selection(selected, backend)
    }

    return Err(CodegenError.MissingForge(detail: f"no Forge backend beside {forge} and FORGE_BACKEND is unset")) when required
  } else {
    return Err(
      CodegenError.MissingForge(detail: "forge is not on PATH; install the buildlib forge tool or set XSH_CODEGEN=llvm"),
    ) when required
  }

  unchanged
}
