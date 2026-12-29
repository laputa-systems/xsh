##! Repository and host context shared by development lifecycle commands.
use targets as target_policy

## Paths and typed policy inherited by each development command.
export type Context = {
  root: Path,
  target_dir: Path,
  coverage_dir: Path,
  artifact_dir: Path,
  host_os: target_policy.HostOs,
  host_arch: target_policy.HostArch,
  target: target_policy.Target,
  profile: Str,
  darwin_deployment_target: Str,
}

## Operational failures rendered at the development command boundary.
export error ContextError = WrongDirectory(root: Path)

## Resolves a configuration path relative to the repository unless it is absolute.
export pure repo_path(root: Path, value: Str) -> Path {
  return fp"{value}" when value.starts_with("/")

  fp"{root}/{value}"
}

## Validates that the current directory is the XSH repository root.
export proc require_root() [fs, error] -> Result[Path, Error] {
  let root = fs.cwd()?
  let required = [fp"{root}/Cargo.toml", fp"{root}/rust-toolchain.toml", fp"{root}/xsht-config.ini"]

  for required_path in required {
    guard required_path.exists() else {
      return Err(ContextError.WrongDirectory(root:))
    }
  }

  root
}

## Reads host and environment policy into one lifecycle context. The portable build has its own
## Cargo target directory, so its products never replace the standard ones.
export proc create() [fs, env, error] -> Result[Context, Error] {
  let root = require_root()?
  let uname = system.uname()?
  let host_os = target_policy.host_os_tag(uname.sysname)?
  let host_arch = target_policy.host_arch_tag(uname.machine)?
  let requested_target = env.get_or("TARGET", "")?.trim()
  let target_name = if requested_target == "" {
    target_policy.host_default_triple(host_os, host_arch)?
  } else {
    requested_target
  }
  let standard = target_policy.resolve(target_name)?
  let portable = env.get_or(target_policy.portable_variable, "")?.trim() == "1"
  let target = if portable { target_policy.portable(standard)? } else { standard }
  let default_target_dir = if portable { fp"{root}/target/portable" } else { fp"{root}/target" }
  let target_value = env.get_or("CARGO_TARGET_DIR", "")?.trim()
  let target_dir = if target_value == "" { default_target_dir } else { repo_path(root, target_value) }
  let profile = env.get_or("DIST_PROFILE", "dist")?.trim()

  {
    root: root,
    target_dir: target_dir,
    coverage_dir: fp"{root}/target/cov",
    artifact_dir: fp"{root}/dist",
    host_os: host_os,
    host_arch: host_arch,
    target: target,
    profile: if profile == "" { "dist" } else { profile },
    darwin_deployment_target: env.get_or("DARWIN_DEPLOYMENT_TARGET", "27.0")?.trim(),
  }
}
