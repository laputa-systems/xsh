##! The pinned images and toolchain, the Luna route, its budgets and the
##! directories a run reads and writes.

## The pinned image every XSH program runs in.
export const XSH_IMAGE = "oci.17166969.xyz/xsh/test@sha256:fed05abfa97c947798fd88621278a2ecd9c7334a840ac638a2c7719b461bb0c6"

## The base image the TypeScript image is built on.
export const TS_BASE_IMAGE = "node@sha256:6bd9ab43c0ec0190ca7b2d193906cb8b7edf6e7f4afa43ddeccd6452710bffb5"

## The local tag of the TypeScript image.
export const TS_IMAGE_TAG = "xsh-codemode-ts:local"

## Interpreters masked inside the XSH image.
export const MASKED_INTERPRETERS = ["/usr/bin/python3.14", "/usr/bin/perl", "/usr/bin/perl5.44.0"]

## Container limits, as docker takes them.
export const CONTAINER_CPUS = "4"
## The container memory limit.
export const CONTAINER_MEMORY = "2g"
## The container process limit.
export const CONTAINER_PIDS = "512"

## The provider, model and reasoning effort every Luna call requests.
export const LUNA_PROVIDER = "openai"
## The model every Luna call requests.
export const LUNA_MODEL = "gpt-6-luna"
## The reasoning effort every Luna call requests.
export const LUNA_REASONING = "medium"

## The author routes a plan may request: Luna through pi, or muse-ember-1.1 through the muse CLI.
export enum AuthorRoute: Str { Luna = "luna", MuseEmber = "muse-ember" }

## The provider every muse-ember call requests, as muse's provider facet names it.
export const MUSE_PROVIDER = "meta"
## The model every muse-ember call requests.
export const MUSE_MODEL = "muse-ember-1.1"
## The reasoning effort every muse-ember call requests.
export const MUSE_REASONING = "medium"

## muse exec's flags that keep each call one headless answer: no tools, web, reminders, user input, session log, skills or
## contributed data.
export const MUSE_ISOLATION = [
  "--preset", "empty", "--disable-web-tools", "--disable-reminders", "--disable-request-user-input", "--disable-shell",
  "--disable-write", "--no-session-log", "--no-foreign-personal-context",
  "--contributor-mode", "off", "--max-model-steps", "1", "-c", "skills.activation.default=\"off\"",
]
## The files of muse's config directory that an author call keeps: the login and the lock that guards its refresh.
export const MUSE_LOGIN_FILES = ["auth.json", ".auth.json.lock"]

## The pilot route of the HY4 trials, sessions and context measurements: one model through pi, which takes the
## provider from the model name.
export const PILOT_MODEL = "opencode-go/hy4-flash-free"
## The reasoning effort every pilot call requests.
export const PILOT_THINKING = "medium"
## The longest a pilot call may run, in seconds.
export const PILOT_CALL_TIMEOUT_S = 900

## The commit whose tour the baseline context is built from.
export const LANE_BASE = "ded677340"
## The revision the frozen toolchain is built from.
export const TOOLCHAIN_REVISION = "e5f24f65022171410e375b6353622608fc9285c5"
## The revision of the SX clean-room guide work.
export const SX_REVISION = "9e9e4e5bf3fcb834748eafedd227e22f5c95b527"

## The system prompt of every author call.
export const SYSTEM_PROMPT = "You write one program that solves the task you are given. Reply with the program only."

## pi's flags that keep each call a fresh stateless author.
export const PI_ISOLATION = [
  "--no-session", "--no-tools", "--no-extensions", "--no-mcp", "--no-skills", "--no-context-files",
  "--no-prompt-templates", "--offline",
]

## The muse setting that replaces muse's base instructions with the system prompt.
export const MUSE_SYSTEM_PROMPT_KEY = "run.system_prompt"

## The per-call author budget.
export const LUNA_OUTPUT_TOKEN_LIMIT = 8192
## The longest an author call may run, in seconds.
export const LUNA_AUTHOR_TIMEOUT_S = 180

## The diagnostics a repairing run fixes before the author sees them: each has one fix that keeps the program's meaning.
export const EXACT_REPAIRS = [
  "parse.detached-else", "parse.quoted-field-label", "parse.not-prefix", "check.ambiguous-grouping", "check.mixed-logical",
  "check.redundant-parens", "check.removed-abort", "check.removed-fs-function", "check.removed-set-function",
]

## Programs per cell.
export const MAX_PROGRAMS = 3

## The architectures the boundary has pins for.
export enum Arch: Str { X86_64 = "x86_64", Aarch64 = "aarch64" }

## The frozen xsh and xsht digests of one architecture.
export type ToolchainPins = {xsh: Str, xsht: Str}

## The run machine's architecture, as config.NATIVE_ARCH names it.
export proc native_arch() [env, error] -> Result[Arch, Error] {
  let machine = system.uname()?.machine
  match machine {
    "x86_64" => Ok(.X86_64)
    "aarch64" | "arm64" => Ok(.Aarch64)
    else => fail f"the codemode boundary has no pins for {machine}"
  }
}

## config.TOOLCHAIN_SHA256 for one architecture.
export pure toolchain_sha256(arch: Arch) -> ToolchainPins {
  match arch {
    X86_64 => ToolchainPins(
      xsh: "1113823161f21e7e675928e69e26bba8ad89f0a40b784e76419f9abc91622cbf",
      xsht: "b8a3f8ce679e93498d47321bb3e9501ca5d9cc4c438b0bafa9b38aa840dad101",
    )
    Aarch64 => ToolchainPins(
      xsh: "abdbea6d67500b451a30463daf7d56353e1b3b161d05fc696989ba4edbe729b7",
      xsht: "ad6a8f947126495b0c45f35e4f6c30d9e57c4a512a33b08f9c922a79471160ea",
    )
  }
}

## config.TS_TREE_SHA256 for one architecture: the SHA-256 of /opt/ts in the TypeScript image.
export pure ts_tree_sha256(arch: Arch) -> Str {
  match arch {
    X86_64 => "102ca75a7ecd2f4726209f5557c3dba10b76b312bc1378564d25238150f7ae47"
    Aarch64 => "527522bb08cbe468e5c00c41777f9acd5cc4b15c9ddfe1aec1f517a02ac37827"
  }
}

## Where a run reads its inputs: bench/codemode, its Python harness (service.mjs, fixtures), this
## port, and the frozen toolchain.
export type Paths = {bench: Path, harness: Path, port: Path, runs: Path, toolchain: Path}

## The directories this harness derives, from this port's location and CODEMODE_RUNS and CODEMODE_TOOLCHAIN.
export proc paths(port: Path) [env, error] -> Result[Paths, Error] {
  let bench = port.parent()
  let root = bench.parent().parent()
  let runs = fp"{env.get("CODEMODE_RUNS") ?? f"{root}/.work/codemode-runs"}"
  let toolchain = fp"{env.get("CODEMODE_TOOLCHAIN") ?? f"{runs}/toolchain"}"
  Ok(Paths(bench:, harness: fp"{bench}/harness", port:, runs:, toolchain:))
}
