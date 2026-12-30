##! Typed lifecycle fixtures shared by native development workflow tests.
use context
use targets as target_policy

## One member of a synthetic GNU `ar` archive: an ASCII name and body.
export type ArMember = {name: Str, body: Str}

pure pad_end(text: Str, width: Int) -> Str {
  var result = text
  var index = text.byte_len()
  while index < width {
    result += " "
    index += 1
  }
  result
}

pure pad_start(text: Str, width: Int) -> Str {
  var result = text
  var index = text.byte_len()
  while index < width {
    result = " " + result
    index += 1
  }
  result
}

pure ar_entry(name: Str, body: Str) -> Str {
  let padding = if body.byte_len() % 2 == 1 { "\n" } else { "" }
  pad_end(name, 16) + pad_end("0", 12) + pad_end("0", 6) + pad_end("0", 6) +
    pad_end("100644", 8) + pad_start(f"{body.byte_len()}", 10) + "`\n" + body + padding
}

## Builds a GNU `ar` archive with a symbol table, a long-name table for names
## longer than 15 bytes, and `members` in the given order.
export pure ar_archive(members: List[ArMember]) -> Str {
  var long_table = ""
  var entries = ""
  for member in members {
    if member.name.byte_len() <= 15 {
      entries += ar_entry(f"{member.name}/", member.body)
    } else {
      let offset = long_table.byte_len()
      long_table += f"{member.name}/\n"
      entries += ar_entry(f"/{offset}", member.body)
    }
  }
  "!<arch>\n" + ar_entry("/", "symbols") + ar_entry("//", long_table) + entries
}

## Constructs the default Linux lifecycle context.
export pure linux_context(root: Path, profile = "dist") -> Result[context.Context, Error] {
  Ok({
    root: root,
    target_dir: fp"{root}/target",
    coverage_dir: fp"{root}/target/cov",
    artifact_dir: fp"{root}/dist",
    host_os: target_policy.Linux,
    host_arch: target_policy.X86_64,
    target: target_policy.resolve("x86_64-unknown-linux-musl")?,
    profile: profile,
    darwin_deployment_target: "26.0",
  })
}

## Constructs the Darwin lifecycle context.
export pure darwin_context(root: Path, profile = "dist") -> Result[context.Context, Error] {
  Ok({
    root: root,
    target_dir: fp"{root}/target",
    coverage_dir: fp"{root}/target/cov",
    artifact_dir: fp"{root}/dist",
    host_os: target_policy.Darwin,
    host_arch: target_policy.Aarch64,
    target: target_policy.resolve("aarch64-apple-darwin")?,
    profile: profile,
    darwin_deployment_target: "26.0",
  })
}

## Constructs the Linux ARM lifecycle context used by Docker argv tests.
export pure linux_aarch64_context(root: Path, profile = "dist") -> Result[context.Context, Error] {
  Ok({
    root: root,
    target_dir: fp"{root}/target",
    coverage_dir: fp"{root}/target/cov",
    artifact_dir: fp"{root}/dist",
    host_os: target_policy.Linux,
    host_arch: target_policy.Aarch64,
    target: target_policy.resolve("aarch64-unknown-linux-musl")?,
    profile: profile,
    darwin_deployment_target: "26.0",
  })
}

## Writes a `cc` into `tools` that reports a musl target. A musl build step
## then needs no host cross compiler, so a test that puts `tools` first on
## PATH behaves the same on every host.
export proc musl_host_compiler(tools: Path) [fs, error] -> Result[Unit, Error] {
  fp"{tools}/cc".write("#!/bin/sh\nif [ \"$1\" = -dumpmachine ]; then echo x86_64-linux-musl; exit 0; fi\nexit 1\n", mode: 0o755)
}
