##! Closed target policy for XSH's development lifecycle.
## Keep architecture, toolchain, Docker, and verification properties here.
## The names that every distribution installs.
export const products = ["xsh", "xsht", "xshi"]

## The products that Cargo builds and that a release publishes as single files. `xsh`
## is also the interactive shell when it is started as `xshi`, so a distribution
## holds that name as a link.
export const programs = ["xsh", "xsht"]

## Targets whose products make up a release, in the order release metadata lists them.
export const release_triples = ["aarch64-apple-darwin", "aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"]

## The release targets that link the Crabc sysroot and publish its receipt.
export const crabc_release_triples = ["aarch64-unknown-linux-musl", "x86_64-unknown-linux-musl"]

## Cargo features used by release-like distribution builds. The shipped
## `xsh` never enables native-test seams; `xsht` is the only product that
## needs them and is built in a separate invocation.
export const distribution_features = "xsh/net xsh/ssh xsh/tools xsh/allocator-bun"

## Cargo features for the separately built distribution test tool.
export const distribution_test_features = "xsht/native-tests,xsht/allocator-bun"

## Shipped products rebuild the standard library with its small algorithms. A sort then adds about 0.8 KB
## for each sorted type instead of 7 KB; docs/roadmap.md has the size and speed measurements.
export const build_std_flags = "-Z build-std=std -Z build-std-features=optimize_for_size"

## All properties used by build, container, and verification policy.
export type Target = {
  triple: Str,
  id: TargetId,
  os: Str,
  arch: Str,
  docker_platform: Str,
  executable_format: Str,
  elf_machine: Str,
  cpu_rustflags: List[Str],
  cpu_cflags: List[Str],
  static_musl: Bool,
}

## Closed internal host operating-system policy.
export enum HostOs { Linux, Darwin }

## Closed internal host architecture policy.
export enum HostArch { X86_64, Aarch64 }

# Closed target matrix identity used by workflow policy.
enum TargetId {
    X86_64LinuxMusl,
    Aarch64LinuxMusl,
    Aarch64AppleDarwin,
}

## A target or host selector outside the supported matrix.
export error TargetError = Unsupported(target: Str)

## The ordinary local distribution target.
export const default_triple = "x86_64-unknown-linux-musl"

## Static-link flags for a Linux build linked by the host C compiler driver,
## which needs the `-Wl,` form of the symbol aliases the container adapter
## translates, and mold because GNU ld rejects an alias to an unreferenced
## symbol.
export const host_driver_rustflags = "-C target-feature=+crt-static -C link-arg=-fuse-ld=mold -C link-arg=-Wl,--defsym=__isoc23_sscanf=sscanf -C link-arg=-Wl,--defsym=__isoc23_strtol=strtol"

## The linker argument that gives every Linux distribution product a
## content-derived `NT_GNU_BUILD_ID` note, which names the build to the
## prepared-program cache. `sha1` is the one style GNU ld, lld, and mold all
## accept; lld rejects `sha256`.
export const build_id_link_argument = "--build-id=sha1"

## The linker argument that keeps one copy of functions with identical code in
## every Linux distribution product. `safe` leaves alone each function whose
## address the compiler marked as significant.
export const fold_link_argument = "--icf=safe"

# A Linux distribution product aborts on a panic, and its allocator follows frame
# pointers for a backtrace, so nothing reads tables that describe the frames.
const no_unwind_rustflag = "-Cforce-unwind-tables=no"
const no_unwind_cflags = "-fno-asynchronous-unwind-tables -fno-unwind-tables"

## The variable that selects the portable x86-64 build when it is `1`.
export const portable_variable = "XSH_PORTABLE"

const portable_cflags = ["-march=x86-64"]

const linux_test_rustflags = "-C target-feature=+crt-static -C link-arg=--defsym=__isoc23_sscanf=sscanf -C link-arg=--defsym=__isoc23_strtol=strtol"

## Returns the host-native target triple used when TARGET is unset.
export pure host_default_triple(os: HostOs, arch: HostArch) -> Result[Str, Error] {
  return "x86_64-unknown-linux-musl" when os == Linux and arch == X86_64

  return "aarch64-unknown-linux-musl" when os == Linux and arch == Aarch64

  return "aarch64-apple-darwin" when os == Darwin and arch == Aarch64

  Err(TargetError.Unsupported(target: "host default target"))
}

## Classifies the host operating system reported by `system.uname`.
export pure host_os(sysname: Str) -> Result[Str, Error] {
  match sysname {
    "Linux" => "linux"
    "Darwin" => "darwin"
    else => Err(TargetError.Unsupported(target: f"host OS {sysname}"))
  }
}

## Decodes the host operating-system boundary into closed policy.
export pure host_os_tag(sysname: Str) -> Result[HostOs, Error] {
  match sysname {
    "Linux" => Linux
    "Darwin" => Darwin
    else => Err(TargetError.Unsupported(target: f"host OS {sysname}"))
  }
}

## Classifies the host architecture reported by `system.uname`.
export pure host_arch(machine: Str) -> Result[Str, Error] {
  match machine {
    "x86_64" | "amd64" => "x86_64"
    "aarch64" | "arm64" => "aarch64"
    else => Err(TargetError.Unsupported(target: f"host architecture {machine}"))
  }
}

## Decodes the host architecture boundary into closed policy.
export pure host_arch_tag(machine: Str) -> Result[HostArch, Error] {
  match machine {
    "x86_64" | "amd64" => X86_64
    "aarch64" | "arm64" => Aarch64
    else => Err(TargetError.Unsupported(target: f"host architecture {machine}"))
  }
}

## Resolves one supported Rust target triple into its complete policy record.
export pure resolve(triple: Str) -> Result[Target, Error] {
  match triple {
    "x86_64-unknown-linux-musl" => {
      triple: triple,
      id: X86_64LinuxMusl,
      os: "linux",
      arch: "x86_64",
      docker_platform: "linux/amd64",
      executable_format: "ELF",
      elf_machine: "Advanced Micro Devices X86-64",
      cpu_rustflags: [
        "-C",
        "target-cpu=x86-64-v3",
      ],
      cpu_cflags: [
        "-march=x86-64-v3",
      ],
      static_musl: true,
    }
    "aarch64-unknown-linux-musl" => {
      triple: triple,
      id: Aarch64LinuxMusl,
      os: "linux",
      arch: "aarch64",
      docker_platform: "linux/arm64",
      executable_format: "ELF",
      elf_machine: "AArch64",
      cpu_rustflags: [
        "-C",
        "target-cpu=generic",
        "-C",
        "target-feature=+aes,+sha2",
      ],
      cpu_cflags: [
        "-march=armv8-a+crypto",
      ],
      static_musl: true,
    }
    "aarch64-apple-darwin" => {
      triple: triple,
      id: Aarch64AppleDarwin,
      os: "darwin",
      arch: "aarch64",
      docker_platform: "linux/arm64",
      executable_format: "Mach-O",
      elf_machine: "",
      cpu_rustflags: [
        "-C",
        "target-cpu=apple-m1",
      ],
      cpu_cflags: [
        "-mcpu=apple-m1",
      ],
      static_musl: false,
    }
    else => Err(TargetError.Unsupported(target: triple))
  }
}

## The x86-64 Linux target built for every x86-64 processor instead of x86-64-v3.
export pure portable(target: Target) -> Result[Target, Error] {
  guard target.id == X86_64LinuxMusl else {
    return Err(TargetError.Unsupported(target: f"portable {target.triple}"))
  }

  {...target, cpu_rustflags: ["-C", "target-cpu=x86-64"], cpu_cflags: portable_cflags}
}

## Reports whether `portable` selected this target's processor flags.
export pure is_portable(target: Target) -> Bool {
  target.cpu_cflags == portable_cflags
}

## Reports whether a target can execute directly on a classified host.
export pure can_execute_natively(target: Target, os: HostOs, arch: HostArch) -> Bool {
  match target.id {
    X86_64LinuxMusl => os == Linux and arch == X86_64
    Aarch64LinuxMusl => os == Linux and arch == Aarch64
    Aarch64AppleDarwin => os == Darwin and arch == Aarch64
  }
}

## Returns Cargo's directory name for a selected profile.
export pure profile_directory(profile: Str) -> Str {
  return "release" when profile == "release"

  profile
}

## Combines inherited and XSH-owned Linux distribution compiler flags.
export pure target_rustflags(target: Target, inherited: Str) -> Str {
  let common = ["-Zlocation-detail=none", "-Zunstable-options", "-Cpanic=immediate-abort"]
  var flags = []

  if inherited.trim() != "" {
    flags += [inherited.trim()]
  }

  flags = [@flags, @common, @target.cpu_rustflags]

  if target.static_musl {
    flags += [
      no_unwind_rustflag,
      "-C",
      "target-feature=+crt-static",
      "-C",
      "link-arg=--defsym=__isoc23_sscanf=sscanf",
      "-C",
      "link-arg=--defsym=__isoc23_strtol=strtol",
      "-C",
      f"link-arg={build_id_link_argument}",
      "-C",
      f"link-arg={fold_link_argument}",
    ]
  }

  flags.join(" ")
}

## Combines inherited and XSH-owned Darwin distribution compiler flags.
export pure darwin_rustflags(target: Target, inherited: Str) -> Str {
  let flags = collect {
    yield inherited.trim() when inherited.trim() != ""
  }

  [
    @flags,
    "-Zlocation-detail=none",
    "-Zunstable-options",
    "-Cpanic=immediate-abort",
    @target.cpu_rustflags,
  ].join(" ")
}

## Produces target-specific Cargo environment overrides without mutating the parent environment.
export pure distribution_env(
  target: Target,
  inherited_rustflags: Str,
  inherited_cflags: Str,
  deployment_target: Str,
) -> Result[Record, Error] {
  if target.os == "linux" and target.arch == "x86_64" {
    return {
      CFLAGS_x86_64_unknown_linux_musl: ([
        inherited_cflags.trim(),
        target.cpu_cflags.join(" "),
        no_unwind_cflags,
      ]
        |> where . != ""
        |> collect()).join(" "),
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: target_rustflags(
        target,
        inherited_rustflags,
      ),
    }
  }

  if target.os == "linux" and target.arch == "aarch64" {
    return {
      CFLAGS_aarch64_unknown_linux_musl: ([
        inherited_cflags.trim(),
        target.cpu_cflags.join(" "),
        no_unwind_cflags,
      ]
        |> where . != ""
        |> collect()).join(" "),
      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: target_rustflags(
        target,
        inherited_rustflags,
      ),
    }
  }

  if target.os == "darwin" and target.arch == "aarch64" {
    return {
      MACOSX_DEPLOYMENT_TARGET: deployment_target,
      CFLAGS_aarch64_apple_darwin: ([
        inherited_cflags.trim(),
        target.cpu_cflags.join(" "),
      ]
        |> where . != ""
        |> collect()).join(" "),
      CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS: darwin_rustflags(target, inherited_rustflags),
    }
  }

  Err(TargetError.Unsupported(target: target.triple))
}

## Reports whether selected tagged target and host policies can execute directly.
export let native_execution = can_execute_natively

## Maps a target triple to the stable release artifact suffix.
export pure release_suffix(triple: Str) -> Result[Str, Error] {
  match triple {
    "x86_64-unknown-linux-musl" => "x86_64-linux-musl"
    "aarch64-unknown-linux-musl" => "aarch64-linux-musl"
    "aarch64-apple-darwin" => "aarch64-apple-darwin"
    else => Err(TargetError.Unsupported(target: triple))
  }
}

## A musl target's C compiler and the Cargo variables that select it, its
## linker, and its Rust link arguments.
export type MuslCCompiler = {tool: Str, variable: Str, linker_variable: Str, rustflags_variable: Str}

## Resolves the C compiler that compiles a musl target's C boundary against
## musl headers. A glibc host's default compiler uses glibc headers, so its
## objects reference glibc fortify symbols such as `__snprintf_chk` that a
## static musl link cannot resolve. Other triples, including the host's own
## glibc triple, need no override.
export pure musl_c_compiler(triple: Str) -> MuslCCompiler? {
  match triple {
    "x86_64-unknown-linux-musl" => {
      tool: "x86_64-linux-musl-gcc",
      variable: "CC_x86_64_unknown_linux_musl",
      linker_variable: "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER",
      rustflags_variable: "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS",
    }
    "aarch64-unknown-linux-musl" => {
      tool: "aarch64-linux-musl-gcc",
      variable: "CC_aarch64_unknown_linux_musl",
      linker_variable: "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER",
      rustflags_variable: "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS",
    }
    else => null
  }
}

## Returns the target-specific C compiler environment variable name.
export pure cflags_variable(triple: Str) -> Result[Str, Error] {
  match triple {
    "x86_64-unknown-linux-musl" => "CFLAGS_x86_64_unknown_linux_musl"
    "aarch64-unknown-linux-musl" => "CFLAGS_aarch64_unknown_linux_musl"
    "aarch64-apple-darwin" => "CFLAGS_aarch64_apple_darwin"
    else => Err(TargetError.Unsupported(target: triple))
  }
}

## Uses C-driver forwarding for the two musl symbol aliases and the build ID.
export pure mold_driver_rustflags(flags: Str) -> Str {
  flags.replace("link-arg=--defsym=__isoc23_sscanf=sscanf", with: "link-arg=-Wl,--defsym=__isoc23_sscanf=sscanf")
    .replace("link-arg=--defsym=__isoc23_strtol=strtol", with: "link-arg=-Wl,--defsym=__isoc23_strtol=strtol")
    .replace(f"link-arg={build_id_link_argument}", with: f"link-arg=-Wl,{build_id_link_argument}")
    .replace(f"link-arg={fold_link_argument}", with: f"link-arg=-Wl,{fold_link_argument}")
}

## Produces the static-link flags needed by Linux container test builds.
export pure docker_test_env(triple: Str) -> Result[Record, Error] {
  match triple {
    "x86_64-unknown-linux-musl" => {CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: linux_test_rustflags}
    "aarch64-unknown-linux-musl" => {CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: linux_test_rustflags}
    else => Err(TargetError.Unsupported(target: triple))
  }
}

## Produces isolated profiling build overrides for supported Linux targets.
export pure profiling_environment(triple: Str, target_dir: Str) -> Result[Record, Error] {
  match triple {
    "x86_64-unknown-linux-musl" => {
      CARGO_TARGET_DIR: target_dir,
      CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: f"{host_driver_rustflags} -C force-frame-pointers=yes",
    }
    "aarch64-unknown-linux-musl" => {
      CARGO_TARGET_DIR: target_dir,
      CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: f"{host_driver_rustflags} -C force-frame-pointers=yes",
    }
    else => Err(TargetError.Unsupported(target: triple))
  }
}

## Produces the Cargo command that builds the profiling xsh and xsht binaries.
export pure profiling_argv(triple: Str) -> Result[List[Str], Error] {
  return Err(TargetError.Unsupported(target: triple)) when triple not in [
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
  ]

  [
    "cargo",
    "build",
    "--locked",
    "--profile",
    "profiling",
    "--target",
    triple,
    "-p",
    "xsh",
    "--bin",
    "xsh",
    "-p",
    "xsht",
    "--bin",
    "xsht",
  ]
}
