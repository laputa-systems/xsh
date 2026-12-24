# CLI admission and discovery contracts that run without isolation workers.
# The worker execution and process-group tests remain covered by Rust.
type Captured = {status: Status, stdout: Str, stderr: Str}

proc project(ctx: TestContext, files: Map[Str, Str]) -> Result[Path] {
  let root = test.temp_dir(ctx)?.resolve()?
  fp"{root}/tests".mkdir()
  fp"{root}/tmp".mkdir()
  for name in files.keys() {
    fp"{root}/tests/{name}".write(files[name])
  }

  root
}

proc invoke(ctx: TestContext, root: Path, args: List[Str], isolated: Bool) -> Result[Captured] {
  let tool = fp"{ctx.xsh_bin.parent()}/xsht"
  let out = fp"{root}/stdout"
  let err = fp"{root}/stderr"
  let extra = if isolated { ["--isolate-files"] } else { [] }
  let command = process.command_argv(
    tool,
    [tool, "test", @args, @extra],
    cwd: root,
    env: {TMPDIR: f"{root}/tmp"},
    stdout: out,
    stderr: err,
    timeout: 10s,
  )
  let status = process.run(command)?
  {status, stdout: out.read_text()?, stderr: err.read_text()?}
}

# Match Rust's removal of only the duration suffix on result lines.
pure untimed(stdout: Str) -> Str {
  let lines = [
    if " ... " in line {
      let words = line.split(" ")
      words[..words.len() - 1].join(" ")
    } else {
      line
    }
    for line in stdout.split("\n")
  ]
  lines.join("\n")
}

proc compare_discovery(ctx: TestContext, root: Path, args: List[Str], status: Int) -> Result[Captured] {
  let ordinary = invoke(ctx, root, args, false)?
  let isolated = invoke(ctx, root, args, true)?
  assert ordinary.status.exited_with(status), ordinary.stdout + ordinary.stderr
  assert isolated.status.exited_with(status), isolated.stdout + isolated.stderr
  assert untimed(isolated.stdout) == untimed(ordinary.stdout), isolated.stdout
  assert isolated.stderr == ordinary.stderr, isolated.stderr
  let children = fs.children(fp"{root}/tmp")? |> collect()
  assert children.is_empty()
  ordinary
}

test test_isolation_without_workers_preserves_discovery_results { |ctx|
  for case in [{source: "", status: 0}, {source: "test never { let n: Int = \"text\" }\n", status: 1}] {
    let root = project(ctx, {"one.xsh": case.source})?
    let _ = compare_discovery(ctx, root, ["--jobs", "1"], case.status)?
  }

  let root = project(
    ctx,
    {
      "broken.xsh": "test never { let n: Int = \"text\" }\n",
      "peer.xsh": "test peer { assert true }\n",
    },
  )?
  let events = fp"{root}/events.jsonl"
  let output = compare_discovery(
    ctx,
    root,
    [
      "--exact-id",
      "tests/broken.xsh::never",
      "--exact-id",
      "tests/peer.xsh::peer",
      "--events-jsonl",
      events.display(),
    ],
    2,
  )?
  assert "invalid selected native test module tests/broken.xsh" in output.stderr, output.stderr
  assert ! events.exists()?, "invalid exact selection opened the event ledger"
}

test test_isolation_refuses_only_listing { |ctx|
  let root = project(ctx, {"peer.xsh": "test peer { assert true }\n"})?
  for listing in ["--list", "--list-json"] {
    let output = invoke(ctx, root, [listing], true)?
    assert output.status.exited_with(2), output.stderr
    assert output.stderr == f"xsht: `--isolate-files` cannot combine with `{listing}`, which runs no test\n", output.stderr
  }
}
