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
##! they need LLVM's instrumentation, and so do dist steps, because a dist build
##! is what a release ships.
use stage_contract as contract

## Selecting a backend the environment cannot provide.
export error CodegenError = UnknownBackend(value: Str) | MissingForge(detail: Str)

## The variable that selects the backend.
export const variable = "XSH_CODEGEN"

## Cargo commands Forge compiles; every other Cargo command runs as written.
export const forge_commands = ["build", "run", "test", "bench", "check", "clippy", "doc", "rustc"]

# The backend libraries `forge` looks for beside itself, in `../lib`.
const backend_names = ["librustc_codegen_forge.so", "librustc_codegen_forge.dylib"]

## The environment that keeps a step on LLVM.
export type TestEnvironment = {XSH_CODEGEN: Str}

## A step as it runs: the command, and the backend Forge loads, if any.
export type Selection = {spec: contract.CommandSpec, backend: Str?}

## The environment of native test runs. Tests drive these dev modules with
## stand-in `cargo` tools, so their Cargo steps must stay as written whatever
## backend the run around them selected.
export pure test_environment() -> TestEnvironment {
  {XSH_CODEGEN: "llvm"}
}

## Whether a Forge build could replace this Cargo step.
export pure compiles(spec: contract.CommandSpec) -> Bool {
  return false unless spec.executable == "cargo" and spec.argv.len() >= 2
  return false when spec.stage.starts_with("coverage") or spec.stage.starts_with("dist")

  spec.argv[1] in forge_commands
}

## The step with `forge` in place of `cargo`.
export pure forge_spec(spec: contract.CommandSpec, forge: Str) -> contract.CommandSpec {
  {...spec, executable: forge, argv: ["forge", @spec.argv[1..]]}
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
  return unchanged when choice == "llvm"
  guard choice in ["", "forge"] else {
    return Err(CodegenError.UnknownBackend(value: choice))
  }
  let required = choice == "forge"

  let named = env.get_or("XSH_FORGE", "")?
  if let Ok(forge) = if named != "" { Ok(fp"{named}") } else { process.which("forge") } {
    let configured = env.get_or("FORGE_BACKEND", "")?
    return Selection(forge_spec(spec, forge.display()), null) when configured != ""
    if let backend = backend_beside(forge) {
      return Selection(spec: forge_spec(spec, forge.display()), backend:)
    }

    return Err(CodegenError.MissingForge(detail: f"no Forge backend beside {forge} and FORGE_BACKEND is unset")) when required
  } else {
    return Err(
      CodegenError.MissingForge(detail: "forge is not on PATH; install the buildlib forge tool or set XSH_CODEGEN=llvm"),
    ) when required
  }

  unchanged
}
