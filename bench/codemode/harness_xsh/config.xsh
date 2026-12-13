##! harness/config.py: the pinned images and toolchain, the Luna route, its budgets and the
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

## The system prompt of every author call.
export const SYSTEM_PROMPT = "You write one program that solves the task you are given. Reply with the program only."

## pi's flags that keep each call a fresh stateless author.
export const PI_ISOLATION = [
  "--no-session", "--no-tools", "--no-extensions", "--no-mcp", "--no-skills", "--no-context-files",
  "--no-prompt-templates", "--offline",
]

## The per-call author budget.
export const LUNA_OUTPUT_TOKEN_LIMIT = 8192
## The longest an author call may run, in seconds.
export const LUNA_AUTHOR_TIMEOUT_S = 180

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
      xsh: "161dcaa4e2880d482b6221af1ced2465a31591e95e0cd7866a02c9eee0dffe72",
      xsht: "84376565e9494eb0e2db2f059f19957d28cf5cdbbe47dbf0ade15656b011a756",
    )
    Aarch64 => ToolchainPins(
      xsh: "21690bab4b1bab41258b1a483d5d17a2ad4aefa22281753a863aca217735c650",
      xsht: "d6aaa5865014f62a24e659cfd185dfe43c57d0022992c8a5975d7c5119f634fc",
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

## The directories config.py derives, from this port's location and CODEMODE_RUNS and CODEMODE_TOOLCHAIN.
export proc paths(port: Path) [env, error] -> Result[Paths, Error] {
  let bench = port.parent()
  let root = bench.parent().parent()
  let runs = fp"{env.get("CODEMODE_RUNS") ?? f"{root}/.work/codemode-runs"}"
  let toolchain = fp"{env.get("CODEMODE_TOOLCHAIN") ?? f"{runs}/toolchain"}"
  Ok(Paths(bench:, harness: fp"{bench}/harness", port:, runs:, toolchain:))
}
