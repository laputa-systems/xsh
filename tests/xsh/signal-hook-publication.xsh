# What a signal hook and the cleanup after it observe while top-level
# bindings change after the hook is armed. SPEC 12.2: the hook sees binding
# values captured when it is armed, and its signal starts shutdown, so the
# script's own `defer` actions are the only later readers. Each program runs on
# the default route and, under XSH_INTERNAL_TEST_FORCE_FRAMES=1, on frames;
# both must print the same. Programs that signal themselves from a background
# shell print only facts that hold wherever the signal lands.

const CONSISTENT = r"""defer {
  let last = xs.len() - 1
  print f"defer {xs.len() > 0} {xs[last] == last} {n == xs.len() or n + 1 == xs.len()}"
}
on USR1 [io] {
  print f"hook {xs.len()} {n}"
}
run sh -c r"(sleep 0.2; kill -USR1 $PPID) >/dev/null 2>&1 &"
"""

proc compare_routes(ctx: TestContext, source: Str, status: Int, stdout: Str, stderr = "") [fs, process, error] {
  let xsh = ctx.xsh_bin
  let script = test.temp_file(ctx, name: "hooked.xsh", contents: bytes.from_text(source))?
  let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
  let direct = run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  assert frames.status.shell_code()? == status, frames.stderr
  assert direct.status.shell_code()? == status, direct.stderr
  assert frames.stdout == stdout, frames.stdout
  assert direct.stdout == stdout, direct.stdout
  assert stderr in frames.stderr, frames.stderr
  assert stderr in direct.stderr, direct.stderr
}

proc usr1_status() [process, error] -> Result[Int] {
  Ok(128 + process.signal("USR1")?.number)
}

test test_a_hook_sees_the_collections_captured_when_it_was_armed { |ctx|
  compare_routes(ctx, r"""let me = process.current_pid()?
var xs: List[Int] = []
var table: Map[Str, Int] = {}
var seen: Set[Int] = set.empty()
var n = 0
defer { print f"defer {xs.len()} {table.len()} {seen.len()} {n}" }
while n < 40 {
  xs += [n]
  table[f"k{n}"] = n
  seen = seen.add(n)
  n += 1
}
on USR1 [io] {
  print f"hook {xs.len()} {table.len()} {seen.len()} {n} {xs[39]} {table["k39"]}"
}
while n < 60 {
  xs += [n]
  xs = xs.push(n)
  table[f"k{n}"] = n
  table = table.set(f"j{n}", n)
  seen = seen.add(n)
  if n == 50 { process.kill(me, signal: "USR1")? }
  n += 1
}
print "unreachable"
""", usr1_status()?, "hook 40 40 40 40 39 39\ndefer 62 62 51 50\n")
}

test test_a_hooks_writes_stay_in_its_snapshot { |ctx|
  let fixture = fp"{ctx.core_dir.parent()}/formal/Xsh/Host/SignalBindingFixture.lean".read_text()?
  let opening = fixture.split("r#\"")
  assert opening.len() == 2
  let closing = opening[1].split("\"#")
  assert closing.len() == 2
  let binding_rows = closing[0].split("\n")
  assert binding_rows.len() == 4 and binding_rows[3] == ""
  let expected = f"{binding_rows[0]}\n{binding_rows[1]}\nhook 42 41 -2 -3\n{binding_rows[2]}\ndefer 51 51 50\n"
  compare_routes(ctx, r"""let me = process.current_pid()?
var xs: List[Int] = []
var table: Map[Str, Int] = {}
var n = 0
defer {
  print f"defer live {n}"
  print f"defer {xs.len()} {table.len()} {xs[xs.len() - 1]}"
}
while n < 40 {
  xs += [n]
  table[f"k{n}"] = n
  n += 1
}
on USR1 [io] {
  print f"hook before {n}"
  n = 1000
  print f"hook after {n}"
  xs = xs.push(-1)
  xs += [-2]
  table["hook"] = -3
  print f"hook {xs.len()} {table.len()} {xs[xs.len() - 1]} {table["hook"]}"
}
while n < 60 {
  xs += [n]
  table[f"k{n}"] = n
  if n == 50 { process.kill(me, signal: "USR1")? }
  n += 1
}
print "unreachable"
""", usr1_status()?, expected)
}

test test_a_later_hook_captures_the_bindings_at_its_own_arming { |ctx|
  compare_routes(ctx, r"""let me = process.current_pid()?
var xs: List[Int] = []
var n = 0
defer { print f"defer {xs.len()} {n}" }
on USR1 [io] {
  print f"usr1 {xs.len()}"
}
while n < 40 {
  xs += [n]
  n += 1
}
on USR2 [io] {
  print f"usr2 {xs.len()} {n}"
}
while n < 60 {
  xs += [n]
  if n == 50 {
    process.kill(me, signal: "USR2")?
    process.kill(me, signal: "USR1")?
  }
  n += 1
}
print "unreachable"
""", 128 + process.signal("USR2")?.number, "usr2 40 40\ndefer 51 50\n")
}

test test_a_failing_hook_leaves_the_live_bindings_to_cleanup { |ctx|
  compare_routes(ctx, r"""let me = process.current_pid()?
var xs: List[Int] = []
var n = 0
defer { print f"defer {xs.len()} {n}" }
on USR1 [io, error] {
  print f"hook {xs.len()}"
  error.fail("hook failed")?
}
while n < 60 {
  xs += [n]
  if n == 50 { process.kill(me, signal: "USR1")? }
  n += 1
}
print "unreachable"
""", 3, "hook 0\ndefer 51 50\n", stderr: "hook failed")
}

test test_a_hook_delivered_inside_a_procedure_that_writes_top_level_bindings { |ctx|
  compare_routes(ctx, r"""let me = process.current_pid()?
var xs: List[Int] = []
var n = 0
defer { print f"defer {xs.len()} {n}" }
proc grow(limit: Int) [process, error] -> Result[Int] {
  while n < limit {
    xs += [n]
    if n == 50 { process.kill(me, signal: "USR1")? }
    n += 1
  }
  Ok(n)
}
let _ = grow(40)?
on USR1 [io] {
  print f"hook {xs.len()} {n}"
}
let _ = grow(60)?
print "unreachable"
""", usr1_status()?, "hook 40 40\ndefer 51 50\n")
}

test test_a_hook_delivered_while_a_stream_loop_pulls { |ctx|
  compare_routes(ctx, r"""let me = process.current_pid()?
var xs: List[Int] = []
defer { print f"defer {xs.len()} {xs[49]}" }
xs += [-1]
on USR1 [io] {
  print f"hook {xs.len()}"
}
xs = []
stream nums() [process, error] -> Stream[Int] {
  for i in range(100) {
    if i == 50 { process.kill(me, signal: "USR1")? }
    yield i
  }
}
for v in nums() { xs += [v] }
print "unreachable"
""", usr1_status()?, "hook 1\ndefer 50 49\n")
}

test test_a_hook_delivered_during_an_immediate_loop_body { |ctx|
  compare_routes(ctx, r"""var xs: List[Int] = [0]
var n = 1
""" + CONSISTENT + r"""while true {
  xs += [n]
  n += 1
}
""", usr1_status()?, "hook 1 1\ndefer true true true\n")
}

test test_a_hook_delivered_during_in_place_statements { |ctx|
  compare_routes(ctx, r"""var xs: List[Int] = [0]
var n = 1
var items: List[Str] = []
""" + CONSISTENT + r"""while true {
  let line = f"  row {n}  "
  items = items.push(line.trim())
  xs = xs.push(n)
  n += 1
}
""", usr1_status()?, "hook 1 1\ndefer true true true\n")
}

test test_a_hook_delivered_inside_a_long_procedure_loop { |ctx|
  compare_routes(ctx, r"""var xs: List[Int] = [0]
var n = 1
""" + CONSISTENT + r"""proc grow() {
  while true {
    xs += [n]
    n += 1
  }
}
grow()
""", usr1_status()?, "hook 1 1\ndefer true true true\n")
}

test test_a_hook_delivered_during_an_integer_pipeline { |ctx|
  compare_routes(ctx, r"""var xs: List[Int] = [0]
var n = 1
""" + CONSISTENT + r"""n = range(4000000000) |> map { |i| i * 2 + 1 } |> where { |v| v % 3 != 0 } |> reduce(0) { |t, v| t + v }
print "unreachable"
""", usr1_status()?, "hook 1 1\ndefer true true true\n")
}
