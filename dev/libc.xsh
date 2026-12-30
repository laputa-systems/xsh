##! Which C library the Linux distribution products link: Crabc or stock musl.
##!
##! A Linux `dist` build links Crabc's sealed static product unless
##! `XSH_LIBC=musl` selects the stock musl build, which stays the fallback.
##! Every other Cargo step links musl. `dev/crabc.lock` pins one Crabc release
##! archive per Linux target by size and SHA-256; a dist build installs the
##! pinned archive under `$XDG_CACHE_HOME/laputa-tools/crabc/SHA256` on first
##! use. `XSH_CRABC` names an extracted product directory to link instead.
##!
##! The Crabc link is the static PIE link Crabc qualified: `dev/crabc-linker.sh`
##! hands mold Crabc's CRT objects, `libc.a`, compiler helpers and unwinder in
##! place of Rust's self-contained musl and `compiler_builtins`, writes mold's
##! input trace beside each output, and `dev/crabc-cc.sh` compiles C against
##! Crabc's headers. Rustix routes through libc, so Crabc owns its system calls.
use targets

## A provider, lock or product this build cannot use.
export error LibcError =
  UnknownProvider(value: Str) |
  InvalidLock(detail: Str) |
  InvalidArchive(detail: Str) |
  InvalidIdentity(detail: Str) |
  MissingProduct(detail: Str)

## The C library a Linux distribution product links.
export enum Provider { Crabc, Musl }

## The variable that selects the provider.
export const variable = "XSH_LIBC"

## The variable that names an extracted Crabc product directory.
export const product_variable = "XSH_CRABC"

## The variable a distribution build reads for the pinned Crabc commit.
export const commit_variable = "XSH_CRABC_COMMIT"

## The variable a distribution build reads for the pinned sysroot archive digest.
export const sha256_variable = "XSH_CRABC_SYSROOT_SHA256"

## Where a dist container sees the selected Crabc product.
export const container_root = "/opt/crabc"

## One pinned Crabc release archive.
export type Pin = {target: Str, url: Str, size: Int, sha256: Str, revision: Str}

## The Crabc commit and sysroot archive digest a distribution build records.
export type SysrootIdentity = {commit: Str, sha256: Str}

## One member of a `libc.a` archive.
export type ArchiveMember = {member: Str, size: Int, sha256: Str}

## Decodes `XSH_LIBC`; unset selects Crabc.
export pure parse_provider(value: Str) -> Result[Provider, Error] {
  match value {
    "" | "crabc" => Crabc
    "musl" => Musl
    else => Err(LibcError.UnknownProvider(value:))
  }
}

## The provider a dist build of `target` links, or null for a target that links no musl.
export proc dist_provider(target: targets.Target) [env, error] -> Result[Provider?, Error] {
  let provider = parse_provider(env.get_or(variable, "")?.trim())?
  return null unless target.static_musl

  provider
}

## Whether `text` is exactly `length` lowercase hex digits.
export pure lowercase_hex(text: Str, length: Int) -> Bool {
  return false when text.byte_len() != length
  for digit in text {
    return false when digit not in "0123456789abcdef"
  }
  true
}

## Parses `dev/crabc.lock`: one `TARGET URL SIZE SHA256 REVISION` line per Linux target.
export pure parse_lock(text: Str) -> Result[List[Pin], Error] {
  var pins: List[Pin] = []
  for line in text.lines() {
    continue when line.trim() == ""
    let fields = [field for field in line.split(" ") if field != ""]
    guard fields.len() == 5 else {
      return Err(LibcError.InvalidLock(detail: f"expected TARGET URL SIZE SHA256 REVISION: {line}"))
    }
    let target = fields[0]
    guard target in ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"] else {
      return Err(LibcError.InvalidLock(detail: f"unsupported target {target}"))
    }
    guard fields[1].starts_with("https://") else {
      return Err(LibcError.InvalidLock(detail: f"{target}: archive URL must use HTTPS"))
    }
    let size = fields[2].parse_int() ?? 0
    guard size > 0 and f"{size}" == fields[2] else {
      return Err(LibcError.InvalidLock(detail: f"{target}: invalid size {fields[2]}"))
    }
    guard lowercase_hex(fields[3], 64) and lowercase_hex(fields[4], 40) else {
      return Err(LibcError.InvalidLock(detail: f"{target}: invalid SHA-256 or revision"))
    }
    guard pins |> all { .target != target } else {
      return Err(LibcError.InvalidLock(detail: f"duplicate target {target}"))
    }
    pins += [Pin(target:, url: fields[1], size:, sha256: fields[3], revision: fields[4])]
  }
  pins
}

## The pin for `triple` in the repository's lock.
export proc pin(root: Path, triple: Str) [fs, error] -> Result[Pin, Error] {
  for candidate in parse_lock(fp"{root}/dev/crabc.lock".read_text()?)? {
    return candidate when candidate.target == triple
  }
  Err(LibcError.InvalidLock(detail: f"dev/crabc.lock pins no archive for {triple}"))
}

## The release a pinned archive URL names: the tag after `/releases/download/`.
export pure crabc_release(url: Str) -> Result[Str, Error] {
  let marker = "/releases/download/"
  let at = url.find(marker) ?? -1
  guard at >= 0 else {
    return Err(LibcError.InvalidLock(detail: f"archive URL names no release: {url}"))
  }
  let rest = url[at + marker.byte_len()..]
  let slash = rest.find("/") ?? -1
  guard slash > 0 else {
    return Err(LibcError.InvalidLock(detail: f"archive URL names no release asset: {url}"))
  }
  rest[..slash]
}

# The decimal integer an `ar` header field holds, rejecting padding, signs and
# leading zeros.
pure ar_decimal(field: Str, what: Str) -> Result[Int, Error] {
  let text = field.trim()
  let value = text.parse_int() ?? -1
  guard value >= 0 and f"{value}" == text else {
    return Err(LibcError.InvalidArchive(detail: f"invalid {what}: {field.trim()}"))
  }
  value
}

## Parses a GNU `ar` archive into its members in lexical name order, skipping
## the symbol table and long-name table. Each digest covers the member's data
## bytes without its header.
export pure archive_members(data: Bytes) -> Result[List[ArchiveMember], Error] {
  let magic = bytes.from_text("!<arch>\n")
  guard data.len() >= 8 and data[..8] == magic else {
    return Err(LibcError.InvalidArchive(detail: "not an ar archive"))
  }

  var offset = 8
  var long_names = b""
  var members: List[ArchiveMember] = []
  while offset < data.len() {
    guard offset + 60 <= data.len() else {
      return Err(LibcError.InvalidArchive(detail: f"truncated member header at offset {offset}"))
    }
    let header = data.slice(offset, length: 60).utf8() ?? { |_| return Err(LibcError.InvalidArchive(detail: f"member header at offset {offset} is not UTF-8")) }
    guard header[58..60] == "`\n" else {
      return Err(LibcError.InvalidArchive(detail: f"invalid member header at offset {offset}"))
    }
    let field = header[0..16].trim()
    let size = ar_decimal(header[48..58], "member size")?
    let start = offset + 60
    guard start + size <= data.len() else {
      return Err(LibcError.InvalidArchive(detail: f"truncated member {field} at offset {offset}"))
    }
    let body = data.slice(start, length: size)
    if field == "//" {
      long_names = body
    } else if field != "/" and field != "/SYM64/" {
      var name = field
      if field.starts_with("/") {
        let index = ar_decimal(field[1..], "long-name offset")?
        let end = long_names.find(b"/\n", index) ?? -1
        guard end >= index else {
          return Err(LibcError.InvalidArchive(detail: f"long-name reference {field} is not in the name table"))
        }
        name = long_names.slice(index, length: end - index).utf8() ?? { |_| return Err(LibcError.InvalidArchive(detail: f"long-name table entry at {index} is not UTF-8")) }
      } else if field.starts_with("#1/") {
        return Err(LibcError.InvalidArchive(detail: f"BSD ar member names are not supported: {field}"))
      } else if field.ends_with("/") {
        name = field[..field.byte_len() - 1]
      }
      members += [ArchiveMember(member: name, size:, sha256: hash.sha256(body).hex())]
    }
    offset = start + size + size % 2
  }
  members |> sort-by .member
}

## Reports what keeps `root` from being a usable extracted Crabc product.
export proc product_problem(root: Path) [fs, error] -> Result[Str?, Error] {
  for relative in ["sysroot/share/crabc/manifest.json", "sysroot/usr/include/stdio.h", "sysroot/usr/lib/rcrt1.o",
                   "sysroot/usr/lib/crti.o", "sysroot/usr/lib/crtn.o", "sysroot/usr/lib/libc.a",
                   "sysroot/usr/lib/libcrabc-builtins.a", "unwind/libcrabc-unwind.a"] {
    return f"{root} has no {relative}" unless fp"{root}/{relative}".exists()
  }
  null
}

proc cache_directory() [env, error] -> Result[Path, Error] {
  let cache_home = env.get_or("XDG_CACHE_HOME", "")?.trim()
  let cache = if cache_home == "" { fp"{env.get("HOME")?}/.cache" } else { fp"{cache_home}" }
  fp"{cache}/laputa-tools/crabc"
}

# Downloads, verifies and extracts one pinned archive into `destination`.
proc install(selected: Pin, destination: Path) [fs, process, error, io] {
  let parent = destination.parent()
  parent.mkdir()
  let staging = fs.tempdir_in(parent)?
  let work = staging.host_path()?
  let download = fp"{work}/archive.tar.xz"
  print f"[crabc-install target={selected.target}] {selected.url}"
  run curl -fsSL --retry 3 -o $download $selected.url
  let size = download.metadata()?.size
  let digest = hash.sha256(download)?.hex()
  guard size == selected.size and digest == selected.sha256 else {
    return Err(LibcError.MissingProduct(detail: f"{selected.url} is {size} bytes with SHA-256 {digest}; dev/crabc.lock pins {selected.size} bytes with {selected.sha256}"))
  }
  let extracted = fp"{work}/extracted"
  extracted.mkdir()
  archive.extract(download, extracted, .Tar, compression: .Xz)
  let tree = fp"{extracted}/crabc-static-{selected.target}"
  if let problem = product_problem(tree)? {
    return Err(LibcError.MissingProduct(detail: f"{selected.url}: {problem}"))
  }
  tree.rename(to: destination)
}

## The extracted product of the archive pinned for `triple`, installed on
## first use. Unlike `product_root`, `XSH_CRABC` does not override it.
export proc pinned_product_root(root: Path, triple: Str) [fs, process, env, error, io] -> Result[Path, Error] {
  let locked = pin(root, triple)?
  let destination = fp"{cache_directory()?}/{locked.sha256}"
  install(locked, destination) unless destination.exists()
  if let problem = product_problem(destination)? {
    return Err(LibcError.MissingProduct(detail: problem))
  }
  destination
}

## The host directory of the Crabc product a dist build of `ctx.target` links:
## `XSH_CRABC` when set, or else the pinned archive, installed on first use.
export proc product_root(root: Path, triple: Str) [fs, process, env, error, io] -> Result[Path, Error] {
  let named = env.get_or(product_variable, "")?.trim()
  if named != "" {
    let selected = fp"{named}"
    if let problem = product_problem(selected)? {
      return Err(LibcError.MissingProduct(detail: problem))
    }
    return selected
  }
  pinned_product_root(root, triple)
}

## The Crabc sysroot identity a dist build of `triple` records in its binaries:
## the identity a build container names in `XSH_CRABC_COMMIT` and
## `XSH_CRABC_SYSROOT_SHA256`, or the lock's pin when the build links the pinned
## archive. A product named by `XSH_CRABC` records no identity, so a build never
## claims a pin it did not link.
export proc sysroot_identity(root: Path, triple: Str) [env, fs, error] -> Result[SysrootIdentity?, Error] {
  let commit = env.get_or(commit_variable, "")?.trim()
  let sha256 = env.get_or(sha256_variable, "")?.trim()
  if commit != "" or sha256 != "" {
    guard commit != "" and sha256 != "" else {
      return Err(LibcError.InvalidIdentity(detail: f"{commit_variable} and {sha256_variable} must be set together"))
    }
    guard lowercase_hex(commit, 40) and lowercase_hex(sha256, 64) else {
      return Err(LibcError.InvalidIdentity(detail: "Crabc sysroot identity is not lowercase hexadecimal"))
    }
    return SysrootIdentity(commit:, sha256:)
  }
  return null when env.get_or(product_variable, "")?.trim() != ""
  let locked = pin(root, triple)?
  SysrootIdentity(commit: locked.revision, sha256: locked.sha256)
}

type X86Distribution = {CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: Str}
type Aarch64Distribution = {CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: Str}

## The distribution environment `base` of a Linux target with its link moved to the
## Crabc product at `product`. `host_linker` keeps build scripts and proc macros on
## the linker that links them today, because the host and target are one musl triple.
## `identity` is the pinned sysroot the binaries record, or null for a product that
## is not the pin; the build sees it as the empty value then.
export pure crabc_environment(
  target: targets.Target,
  base: Record,
  product: Str,
  repository: Str,
  host_linker: Str,
  identity: SysrootIdentity?,
) -> Result[Record, Error] {
  let pie = if target.arch == "aarch64" { ["-C", "link-arg=-static-pie"] } else { [] }
  let added = ["--cfg=rustix_use_libc", "-C", "link-self-contained=no", @pie].join(" ")
  let cflags = target.cpu_cflags.join(" ")
  let linker = f"{repository}/dev/crabc-linker.sh"
  let compiler = f"{repository}/dev/crabc-cc.sh"
  let commit = if let selected = identity { selected.commit } else { "" }
  let sha256 = if let selected = identity { selected.sha256 } else { "" }
  let common = {
    XSH_CRABC: product,
    XSH_CRABC_COMMIT: commit,
    XSH_CRABC_SYSROOT_SHA256: sha256,
    CARGO_UNSTABLE_TARGET_APPLIES_TO_HOST: "true",
    CARGO_TARGET_APPLIES_TO_HOST: "false",
    CARGO_UNSTABLE_HOST_CONFIG: "true",
    CARGO_HOST_LINKER: host_linker,
  }
  match target.triple {
    "x86_64-unknown-linux-musl" => {
      let inherited = base.require(X86Distribution)?
      {
        ...inherited,
        ...common,
        CFLAGS_x86_64_unknown_linux_musl: cflags,
        CC_x86_64_unknown_linux_musl: compiler,
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER: linker,
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: f"{inherited.CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS} {added}",
      }
    }
    "aarch64-unknown-linux-musl" => {
      let inherited = base.require(Aarch64Distribution)?
      {
        ...inherited,
        ...common,
        CFLAGS_aarch64_unknown_linux_musl: cflags,
        CC_aarch64_unknown_linux_musl: compiler,
        CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER: linker,
        CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS: f"{inherited.CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_RUSTFLAGS} {added}",
      }
    }
    else => Err(targets.TargetError.Unsupported(target: target.triple))
  }
}

## The linker variable of a Linux target, whose inherited value links host artifacts.
export pure linker_variable(target: targets.Target) -> Result[Str, Error] {
  match target.triple {
    "x86_64-unknown-linux-musl" => "CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER"
    "aarch64-unknown-linux-musl" => "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER"
    else => Err(targets.TargetError.Unsupported(target: target.triple))
  }
}

## Problems with one Crabc link trace: every input is a Rust output under
## `target_dir` or a file of the product at `product`, and the product's CRT
## objects and `libc.a` supplied the link.
export pure trace_problems(trace: Str, product: Str, target_dir: Str) -> List[Str] {
  let required = [f"{product}/sysroot/usr/lib/rcrt1.o", f"{product}/sysroot/usr/lib/crti.o",
                  f"{product}/sysroot/usr/lib/crtn.o", f"{product}/sysroot/usr/lib/libc.a"]
  var seen: List[Str] = []
  let found: List[Str] = collect {
    for raw in trace.lines() {
      let trimmed = raw.trim()
      continue when trimmed == ""
      let line = if trimmed.starts_with("trace: ") { trimmed[7..] } else { trimmed }
      let input = line.split("(")[0]
      if input.starts_with(f"{product}/") {
        seen += [input] when input not in seen
      } else if ! input.starts_with(f"{target_dir}/") {
        yield f"input outside the Crabc product and Cargo target: {line}"
      }
    }
    for file in required {
      yield f"no input from {file}" when file not in seen
    }
  }
  found
}
