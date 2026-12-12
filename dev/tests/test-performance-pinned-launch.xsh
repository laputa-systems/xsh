use performance.pinned_launch as pinned

test test_execs_only_a_runtime_with_the_pinned_length_and_digest { |ctx|
  let product = fp"{ctx.temp_root}/runtime"
  product.write(
    r"""#!/bin/sh
printf "%s|" "$@"
""",
    mode: 0o700,
  )
  let data = product.read_bytes()?
  let digest = hash.sha256(data).hex()
  let script = pinned.launcher(ctx.file.parent().parent().parent())
  let lock = fp"{ctx.temp_root}/lock"
  lock.write(f"{data.len()} {digest}\n")
  let accepted = run.capture --bytes $script $lock $product one two
  assert accepted.status.ok and accepted.stdout == b"one|two|"
  let zeros = ["0" for _ in range(64)].join("")
  for record in [f"{data.len() + 1} {digest}\n", f"{data.len()} {zeros}\n", f"{data.len()} {digest} x\n"] {
    lock.write(record)
    let refused = run.capture --bytes $script $lock $product one two
    assert refused.status.exit_code()? == 1 and refused.stdout.is_empty()
    assert (refused.stderr as Str).find("pinned-launch:") != null
  }
}

test test_check_and_executed_chain {
  pinned.check(0, b"ok\n", b"", "direct")
  assert pinned.check(0, b"ok\n", b"warn", "direct") is Err(_)
  assert pinned.check(1, b"ok\n", b"", "pinned") is Err(_)
  assert pinned.check(0, b"no\n", b"", "pinned") is Err(_)
  let trace = [
    """10 execve("/x/launch.sh", ["launch.sh"], 0x1 /* 3 vars */) = 0""",
    """11 execve("/usr/bin/wc", ["wc", "-c"], 0x2 /* 3 vars */) = 0""",
    """12 execve("/missing", ["missing"], 0x3 /* 3 vars */) = -1 ENOENT (No such file or directory)""",
    """10 execve("/rt/abc", ["abc", "ok.xsh"], 0x4 /* 3 vars */) = 0""",
  ].join("\n")
  assert pinned.executed(trace) == ["/x/launch.sh", "/usr/bin/wc", "/rt/abc"]
}
