##! Artifact proofs shared by distribution and release packaging workflows.
use context
use libc
use stage as stages
use targets

## Verifies one final distribution binary at its typed output location.
export proc binary(ctx: context.Context, name: Str, run_help: Bool) [fs, process, error, io] -> Result[Unit, Error] {
  let product = fp"{ctx.target_dir}/{ctx.target.triple}/dist/{name}"

  if ! product.exists() {
    return Err(
      stages.StageError.Failed(
        stage: "verify-binary",
        target: ctx.target.triple,
        detail: f"missing artifact {product}",
      ),
    )
  }

  let contents = product.resolve()?
  let metadata = contents.metadata()?

  if metadata.size < 1024 {
    return Err(
      stages.StageError.Failed(
        stage: "verify-binary",
        target: ctx.target.triple,
        detail: f"implausibly small artifact {product}",
      ),
    )
  }

  if ! product.executable() {
    return Err(
      stages.StageError.Failed(
        stage: "verify-binary",
        target: ctx.target.triple,
        detail: f"artifact is not executable {product}",
      ),
    )
  }

  if ctx.target.os == "linux" {
    let data = contents.read_bytes()?

    if data.len() < 4 or data[..4] != b"\x7fELF" {
      return Err(
        stages.StageError.Failed(
          stage: "verify-elf",
          target: ctx.target.triple,
          detail: f"not an ELF executable {product}",
        ),
      )
    }

    let header = run.capture --text readelf -h $contents

    if ! header.status.ok or ctx.target.elf_machine not in header.stdout {
      return Err(
        stages.StageError.Failed(
          stage: "verify-elf-machine",
          target: ctx.target.triple,
          detail: f"wrong ELF machine for {product}",
        ),
      )
    }

    let program_headers = run.capture --text readelf -lW $contents

    if ! program_headers.status.ok or "INTERP" in program_headers.stdout {
      return Err(
        stages.StageError.Failed(
          stage: "verify-static",
          target: ctx.target.triple,
          detail: f"program interpreter requested by {product}",
        ),
      )
    }

    let dynamic = run.capture --text readelf -d $contents

    if ! dynamic.status.ok or "NEEDED" in dynamic.stdout {
      return Err(
        stages.StageError.Failed(
          stage: "verify-static",
          target: ctx.target.triple,
          detail: f"dynamic dependency found in {product}",
        ),
      )
    }

    let notes = run.capture --text readelf -n $contents

    if ! notes.status.ok or "NT_GNU_BUILD_ID" not in notes.stdout {
      return Err(
        stages.StageError.Failed(
          stage: "verify-build-id",
          target: ctx.target.triple,
          detail: f"no ELF build ID in {product}",
        ),
      )
    }
  } else {
    let description = run.capture --text file -b $contents

    if ! description.status.ok or ctx.target.executable_format not in description.stdout or "arm64" not in description.stdout {
      return Err(
        stages.StageError.Failed(
          stage: "verify-format",
          target: ctx.target.triple,
          detail: f"wrong executable format for {product}",
        ),
      )
    }
  }

  if run_help {
    stages.execute(
      stages.command(
        "verify-help",
        ctx.target.triple,
        product.display(),
        [product.display(), "--help"],
        ctx.root,
        {},
      ),
    )
  }
}

## A shipped build has no `test` module, so its checker names the module as an
## unresolved name. Any other failure mentioning `test` is not that refusal.
export pure refused_native_test_module(stderr: Str) -> Bool {
  "err[check.unresolved-name]" in stderr and "unresolved name `test`" in stderr
}

## Proves a shipped `xsh` cannot reach native-test seams or fixture account
## files through the environment. Each call writes its probes into its own
## directory: a Docker dist runs this check as root in the mounted checkout
## before the host runs it again.
export proc verify_shipped_seams(ctx: context.Context) [fs, process, env, error, io] -> Result[Unit, Error] {
  let product = fp"{ctx.target_dir}/{ctx.target.triple}/dist/xsh"
  let scratch = fp"{ctx.root}/.work/tmp"
  stages.ensure_dir(scratch)
  let probes = fs.tempdir_in(scratch)?
  let work = probes.host_path()?

  let test_script = fp"{work}/test-module.xsh"
  test_script.write("test.ok(true, \"native test host\")?\n")
  let refused = run.capture --text $product $test_script
  if refused.status.ok or !refused_native_test_module(refused.stderr) {
    return Err(
      stages.StageError.Failed(
        stage: "verify-shipped-test-module",
        target: ctx.target.triple,
        detail: "dist xsh accepted the native test module",
      ),
    )
  }

  let fixture = fp"{work}/fixture-passwd"
  fixture.write("root:x:424242:424242:Fixture:/:/bin/sh\n")
  let account_script = fp"{work}/account.xsh"
  account_script.write("use lib.auth\nlet entry = auth.lookup_user(\"root\")?\nprint $entry.uid\n")
  let stdout = fp"{work}/account.stdout"
  let stderr = fp"{work}/account.stderr"
  let account_env: Map[Bytes] = {XSH_PASSWD_FILE: fixture.bytes(), XSH_MODULE_PATH: fp"{ctx.root}/core".bytes()}
  let status = process.run(
    process.command_argv(
      product,
      [product, account_script],
      ctx.root,
      account_env,
      stdout:,
      stderr:,
    ),
  )?
  if ! status.ok or stdout.read_text()?.trim() == "424242" {
    return Err(
      stages.StageError.Failed(
        stage: "verify-shipped-account-fixture",
        target: ctx.target.triple,
        detail: f"dist xsh did not use the canonical account database: {stderr.read_text()?}",
      ),
    )
  }
}

## Verifies every distribution product, executing help and shipped-seam checks only when the host can run the target.
export proc verify_all(ctx: context.Context, run_help: Bool) [fs, process, env, error, io] -> Result[Unit, Error] {
  for product in targets.products {
    binary(ctx, product, run_help)
  }
  if run_help {
    verify_shipped_seams(ctx)
  }
}

## Proves each Linux distribution product was linked against the Crabc product at
## `product`: exactly one Crabc link trace beside a byte-identical linker output,
## naming only Cargo outputs and Crabc files, with Crabc's CRT objects and `libc.a`.
export proc crabc_links(ctx: context.Context, product: Path) [fs, error, io] -> Result[Unit, Error] {
  let suffix = ".crabc-link-trace"
  let build = fp"{ctx.target_dir}/{ctx.target.triple}"
  var traced: Map[Str] = {}
  for entry in fs.walk(build)? {
    continue unless entry.kind == "file" and entry.name.ends_with(suffix)
    let text = entry.path.display()
    let output = fp"{text[..text.byte_len() - suffix.byte_len()]}"
    traced[text] = hash.sha256(output)?.hex() when output.exists()
  }
  for name in targets.programs {
    let shipped = fp"{build}/dist/{name}"
    let digest = hash.sha256(shipped)?.hex()
    let matched = [fp"{key}" for {key, value} in traced if value == digest]
    guard matched.len() == 1 else {
      return Err(stages.StageError.Failed(stage: "verify-crabc-link", target: ctx.target.triple,
        detail: f"{shipped} has {matched.len()} matching Crabc link traces"))
    }
    let text = matched[0].read_text()?
    let problems = libc.trace_problems(text, product.display(), ctx.target_dir.display())
    guard problems.is_empty() else {
      return Err(stages.StageError.Failed(stage: "verify-crabc-link", target: ctx.target.triple,
        detail: f"{shipped}: {problems.join("; ")}"))
    }
    let libc_members = [line for line in text.lines() if f"{product}/sysroot/usr/lib/libc.a(" in line].len()
    print f"[verify-crabc-link target={ctx.target.triple}] {name} sha256={digest} libc.a members={libc_members} trace={matched[0]}"
  }
}
