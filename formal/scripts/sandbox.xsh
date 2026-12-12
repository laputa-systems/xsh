##! Lake's bubblewrap arguments for the bounded proof check; `check-sandbox.xsh` applies them.

## Lake's `bwrap` arguments with a private `/run`, the project's Lean thread and stack limits, and a job
## limit for the bundled kernel checkers: `con-leche` gets `threads` jobs and `con-ron` one job.
export pure sandbox_args(args: List[Str], threads: Str, stack_size_kb: Str) -> Result[List[Str], Error] {
  let boundary = index_of(args, "--") ?? -1
  if boundary < 0 { fail "'--' is not in list" }
  let mounts = args[..boundary]
  let root = index_of(mounts, "--ro-bind") ?? -1
  if root < 0 { fail "'--ro-bind' is not in list" }
  if mounts[root + 1..root + 3] != ["/", "/"] { fail "expected Lake's read-only root mount" }
  let command = args[boundary + 1..]
  if command.is_empty() { fail "list index out of range" }
  let program = command[0].split("/")[-1]
  let limited = if program == "con-leche" {
    [command[0], f"--jobs={threads}", @command[1..]]
  } else if program == "con-ron" {
    [command[0], "--jobs=1", @command[1..]]
  } else {
    command
  }
  Ok([@mounts[..root + 3], "--tmpfs", "/run", @mounts[root + 3..], "--setenv", "LEAN_NUM_THREADS", threads, "--setenv", "LEAN_STACK_SIZE_KB", stack_size_kb, "--", @limited])
}

pure index_of(items: List[Str], value: Str) -> Int? {
  for index in range(items.len()) {
    return index when items[index] == value
  }
  null
}
