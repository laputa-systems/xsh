use portable
use stage as stages

proc git(root: Path, ...arguments: List[Str]) [process, error] -> Result[Str] {
  let output = run.text git -C $root -c "user.name=Fixture" -c "user.email=fixture@example.invalid" -c "commit.gpgsign=false" @arguments
  output.trim()
}

type Checkout = {root: Path, sha: Str, log: Path, path: Str}

# A clean one-commit checkout with its packaged portable binary and a `gh` that answers from
# `releases` and `tags`, one name per line, and logs each release it creates.
proc checkout(ctx: TestContext, name: Str) [fs, process, env, error] -> Result[Checkout, Error] {
  let work = test.temp_dir(ctx, name:)?
  let root = fp"{work}/repository"
  let tools = fp"{work}/tools"
  root.mkdir()
  tools.mkdir()
  let log = fp"{work}/created"
  let _ = git(root, "init", "--quiet")?
  fp"{root}/.gitignore".write("target\n")
  let _ = git(root, "add", ".")?
  let _ = git(root, "commit", "--quiet", "-m", "fixture")?
  let sha = git(root, "rev-parse", "HEAD")?
  fp"{work}/releases".write(f"release-{sha}\n")
  fp"{work}/tags".write("")
  fp"{tools}/gh".write(f"""#!/bin/sh
case "$1 $2" in
  "release view") grep -qx "$3" '{work}/releases' || exit 1; echo false ;;
  "api "*) grep -cx "${{2##*/}}" '{work}/tags' || true ;;
  "release create") printf '%s\\n' "$@" > '{log}' ;;
  *) exit 9 ;;
esac
""", mode: 0o755)
  for product in ["xsh", "xsht"] {
    let binary = fp"{root}/target/portable/assets/{product}-portable-{sha}-x86_64-linux-musl"
    binary.parent().mkdir()
    binary.write(f"#!/bin/sh\necho '{product} 0.0.1 ({sha})'\n", mode: 0o755)
    fp"{binary}.sha256".write(f"{hash.sha256(binary)?.hex()}  {binary.name()}\n")
  }
  Checkout(root:, sha:, log:, path: f"{tools}:{env.get("PATH")?}")
}

proc expect_refusal(fixture: Checkout, tag: Str, reason: Str) [fs, process, env, error, io] {
  let outcome = env ({PATH: fixture.path}) { try { portable.publish(fixture.root, tag)? } }?
  match outcome {
    Ok(_) => test.fail(f"published although {reason}")
    Err(stages.StageError.Failed {detail: detail}) => assert reason in detail, detail
    Err(cause) => assert reason in cause.message, cause.message
  }
  assert ! fixture.log.exists()?
}

test test_publishing_creates_the_portable_prerelease_of_a_release { |ctx|
  let fixture = checkout(ctx, "portable-publish")?
  env ({PATH: fixture.path}) {
    portable.publish(fixture.root, f"release-{fixture.sha}")
  }
  let created = fixture.log.read_lines()?.collect()
  let assets = fp"{fixture.root}/target/portable/assets"
  assert created[..13] == ["release", "create", f"portable-{fixture.sha}",
    fp"{assets}/xsh-portable-{fixture.sha}-x86_64-linux-musl".display(),
    fp"{assets}/xsh-portable-{fixture.sha}-x86_64-linux-musl.sha256".display(),
    fp"{assets}/xsht-portable-{fixture.sha}-x86_64-linux-musl".display(),
    fp"{assets}/xsht-portable-{fixture.sha}-x86_64-linux-musl.sha256".display(),
    "--repo", "laputa-systems/xsh", "--target", fixture.sha, "--prerelease", "--title"]
}

test test_publishing_refuses_what_is_not_this_release { |ctx|
  let fixture = checkout(ctx, "portable-refusals")?
  let work = fixture.root.parent()
  let tag = f"release-{fixture.sha}"
  expect_refusal(fixture, fixture.sha, "must name a release-SHA")
  expect_refusal(fixture, "release-" + "0".repeat(40)?, "the checkout is at")

  fp"{fixture.root}/stray".write("")
  expect_refusal(fixture, tag, "the checkout has changes")
  fp"{fixture.root}/stray".remove()

  fp"{work}/releases".write("")
  expect_refusal(fixture, tag, "gh")
  fp"{work}/releases".write(f"{tag}\n")

  fp"{work}/tags".write(f"portable-{fixture.sha}\n")
  expect_refusal(fixture, tag, f"the tag portable-{fixture.sha} exists")
  fp"{work}/tags".write("")

  let binary = fp"{fixture.root}/target/portable/assets/xsh-portable-{fixture.sha}-x86_64-linux-musl"
  binary.write("#!/bin/sh\necho 'xsh 0.0.1'\n", mode: 0o755)
  expect_refusal(fixture, tag, "does not match")
  fp"{binary}.sha256".write(f"{hash.sha256(binary)?.hex()}  {binary.name()}\n")
  expect_refusal(fixture, tag, "is xsh 0.0.1")
}
