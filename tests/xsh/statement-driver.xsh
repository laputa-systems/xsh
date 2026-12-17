# Loop bodies the verifier admits for immediate execution, and their
# neighbours that stay on frames. Each program runs on the default route and,
# under XSH_INTERNAL_TEST_FORCE_FRAMES=1, on frames; both must agree.
# Tests named `frames_only` run under an open deadline, which keeps every
# iteration on frames until the driver services live contexts. An armed but
# idle signal hook does not; its signal is served at the driver's statement
# checkpoints.

pure timed_out(result: Result[Int]) -> Bool {
  match result {
    Ok(_) => false
    Err(failure) => failure is Timeout and "did not finish within 50ms" in failure.message
  }
}

proc compare_routes(ctx: TestContext, source: Str, status: Int, stdout: Str, stderr: List[Str] = []) [fs, process, error] {
  let xsh = ctx.xsh_bin
  let script = test.temp_file(ctx, name: "routes.xsh", contents: bytes.from_text(source))?
  let frames = run.capture --bytes XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off $xsh $script
  let direct = run.capture --bytes XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES $xsh $script
  assert frames.status.shell_code()? == status, frames.stderr as Str
  assert direct.status.shell_code()? == status, direct.stderr as Str
  assert direct.stdout == frames.stdout, direct.stdout as Str
  assert direct.stderr == frames.stderr, direct.stderr as Str
  assert frames.stdout as Str == stdout, frames.stdout as Str
  for expected in stderr {
    assert expected in frames.stderr as Str, frames.stderr as Str
  }
}

test test_admitted_bodies_compute_in_procedures_and_at_top_level { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work(n: Int) [io] {
  var x = 0
  var seen = false
  for i in range(n) { }
  for i in range(n) { x = x + i }
  for i in range(n) {
    let t = i * 2
    let odd = i % 2 == 1
    x += t
    seen = odd
  }
  print $x $seen
}
work(10)
var y = 0
var flag = false
for i in range(5) {
  let doubled = i + i
  y = y + doubled
  flag = doubled > 6
}
print $y $flag
""",
    status: 0,
    stdout: ["135 true", "20 true"],
  )?
}

test test_admitted_body_overflow_reports_the_operator { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 9223372036854775800
  for i in range(10) {
    let t = i
    x = x + t
  }
  print $x
}
work()
""",
    status: 3,
    stderr: ["err: integer-overflow: integer overflow", ":5:9"],
  )?
  assert output.stdout == "", output.stdout
}

test test_admitted_body_failure_runs_enclosing_cleanup_once { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] -> Result[Int] {
  defer { print "cleanup" }
  var x = 9223372036854775800
  for i in range(10) { x += i }
  return Ok(x)
}
match work() {
  Ok(value) => print $value
  Err(failure) => print "failed" $failure.message
}
""",
    status: 3,
    stdout: ["cleanup"],
    stderr: ["err: integer-overflow: integer overflow"],
  )?
}

test test_top_level_admitted_body_publishes_to_callees { |ctx|
  let output = test.expect(
    ctx,
    r"""var total = 0
proc show() [io] { print $total }
for i in range(4) { total = total + i }
show()
for i in range(3) {
  total += 10
}
show()
""",
    status: 0,
    stdout: ["6", "36"],
  )?
}

test test_break_and_continue_leave_an_immediate_body { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 0
  for i in range(10) {
    if i == 3 { continue }
    if i == 7 { break }
    x = x + i
  }
  var y = 0
  for i in range(10) {
    y += i
    if y > 10 { break }
  }
  print $x $y
}
work()
""",
    status: 0,
    stdout: ["18 15"],
  )?
}

test test_immediate_iterations_hand_later_iterations_to_frames { |ctx|
  let output = test.expect(
    ctx,
    r"""stream items() [process, error] -> Stream[Int] {
  for i in range(4) { yield i }
  let child = spawn run sleep 5 ?
  for i in range(4, 8) { yield i }
  child.cancel(signal: "KILL", kill_after: 0ms)
}
proc work() [io, process, error] {
  var total = 0
  var last = 0
  for i in items() {
    let t = i * 10
    total = total + t
    last = i
  }
  print $total $last
}
work()
""",
    status: 0,
    stdout: ["280 7"],
  )?
}

test test_one_procedure_agrees_across_live_contexts { |ctx|
  let output = test.expect(
    ctx,
    r"""pure sum(n: Int) -> Int {
  var x = 0
  for i in range(n) {
    let t = i + 1
    x = x + t
  }
  x
}
print ${sum(100)}
let bounded = within 5s { sum(100) }
match bounded {
  Ok(value) => print $value
  Err(failure) => print $failure.message
}
let child = spawn run sleep 5 ?
print ${sum(100)}
child.cancel(signal: "KILL", kill_after: 0ms)
print ${sum(100)}
""",
    status: 0,
    stdout: ["5050", "5050", "5050", "5050"],
  )?
}

test test_frames_only_empty_iterations_stop_at_a_deadline {
  let result = within 50ms {
    for i in range(4000000000) { }
    0
  }
  assert timed_out(result)
}

test test_frames_only_scalar_iterations_stop_at_a_deadline {
  let result = within 50ms {
    var x = 0
    for i in range(4000000000) {
      let t = i % 7
      x = x + t
    }
    x
  }
  assert timed_out(result)
}

test test_frames_only_deadline_inside_one_long_iteration {
  let result = within 50ms {
    var x = 0
    for round in range(2) {
      for i in range(4000000000) { x = x + 1 }
    }
    x
  }
  assert timed_out(result)
}

test test_empty_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
for i in range(4000000000) { }
print "finished"
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}

test test_scalar_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 0
  for i in range(4000000000) {
    let t = i % 3
    x += t
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}

test test_signal_hook_runs_inside_one_long_iteration { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [io] {
  print "hook"
}
proc work() [io] {
  var x = 0
  for round in range(2) {
    for i in range(4000000000) { x = x + 1 }
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -USR1 $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 128 + process.signal("USR1")?.number,
  )?
  assert output.stdout == "hook\n", output.stdout
}

test test_signal_hook_interrupts_empty_iterations { |ctx|
  let output = test.expect(
    ctx,
    r"""on USR1 [io] {
  print "hook"
}
run sh -c r"(sleep 0.1; kill -USR1 $PPID) >/dev/null 2>&1 &"
for i in range(4000000000) { }
print "finished"
""",
    status: 128 + process.signal("USR1")?.number,
  )?
  assert output.stdout == "hook\n", output.stdout
}

test test_if_and_while_bodies_select_their_arms { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work(n: Int) [io] {
  var x = 0
  var small = 0
  for i in range(n) {
    if i < 3 {
      small += 1
    } else if i % 2 == 0 {
      x = x + i
    } else {
      x = x + 1
      if x > 20 { continue }
      x = x + 100
    }
  }
  var count = 0
  while count < n {
    count += 1
    if count == 7 { break }
  }
  var steps = 0
  while steps < 5 { steps += 1 }
  print $x $small $count $steps
}
work(12)
""",
    status: 0,
    stdout: ["133 3 7 5"],
  )?
}

test test_frames_only_while_iterations_stop_at_a_deadline {
  let result = within 50ms {
    var x = 0
    while x >= 0 {
      x = (x + 1) % 1000
    }
    x
  }
  assert timed_out(result)
}

test test_while_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  var x = 0
  while x >= 0 {
    if x > 100 { x = 0 }
    x += 1
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}

test test_while_continue_and_nested_loops_agree_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(n: Int) [io] {
  var i = 0
  var odd = 0
  while i < n {
    i += 1
    if i % 2 == 0 { continue }
    odd += 1
  }
  var k = 0
  for j in range(4) {
    var m = 0
    while m < j { m += 1; k += 1 }
  }
  var outer = 0
  while outer < 3 {
    outer += 1
    for j in range(outer) { k += j }
  }
  print $i $odd $k
}
work(9)
var t = 0
while t < 6 { t += 2 }
print $t
""", status: 0, stdout: "9 5 10\n6\n")
}

test test_failing_while_condition_keeps_its_span_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(n: Int) -> Int {
  var i = 0
  var d = 3
  while 12 / (d - i) > 0 {
    i += 1
  }
  i
}
print ${work(5)}
""", status: 3, stdout: "", stderr: ["division-by-zero", ":4:9-4:21"])
}

test test_failing_if_condition_keeps_its_span_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(n: Int) -> Int {
  var x = 0
  for i in range(n) {
    if 12 / (3 - i) > 1 { x += 1 }
  }
  x
}
print ${work(5)}
""", status: 3, stdout: "", stderr: ["division-by-zero", ":4:8-4:20"])
}

test test_failure_in_a_called_loop_body_keeps_the_traceback { |ctx|
  compare_routes(ctx, r"""proc inner(n: Int) -> Int {
  var x = 0
  for i in range(n) {
    let t = 10 / (3 - i)
    x += t
  }
  x
}
proc middle(n: Int) -> Int {
  var k = 0
  while k < 2 { k += inner(n) }
  k
}
print ${middle(5)}
""", status: 3, stdout: "", stderr: ["division-by-zero", ":4:13-4:25"])
}

test test_escaping_conditions_run_errdefer_and_defer { |ctx|
  compare_routes(ctx, r"""error StepError = Failed(message: Str)
proc work(r: Result[Int, StepError]) [io, error] -> Result[Int, StepError] {
  errdefer { print "rolled back" }
  defer { print "cleanup" }
  var x = 0
  for i in range(5) {
    if r? > i { x += 1 }
  }
  var k = 0
  while r? > k { k += 1 }
  Ok(x + k)
}
print ${work(Ok(3))?}
match work(Err(StepError.Failed(message: "nope"))) {
  Ok(v) => print $v
  Err(failure) => print "failed" $failure.message
}
""", status: 0, stdout: "cleanup\n6\ncleanup\nrolled back\nfailed nope\n")
}

test test_call_method_and_frame_conditions_drive_while { |ctx|
  compare_routes(ctx, r"""pure id(n: Int) -> Int { n }
proc step(n: Int) -> Int { n + 1 }
proc work(n: Int) [io] {
  var i = 0
  while id(i) < n { i += 1 }
  var j = 0
  while step(j) < n { j += 1 }
  let xs = [1, 2, 3, 4]
  var k = 0
  while xs.len() > k { k += 1 }
  var s = 0
  while f"{s}" != "5" { s += 1 }
  print $i $j $k $s
}
work(6)
""", status: 0, stdout: "6 5 4 5\n")
}

test test_break_and_failure_in_a_stream_loop_run_producer_cleanup { |ctx|
  compare_routes(ctx, r"""stream items(limit: Int) [io] -> Stream[Int] {
  defer { print "producer cleanup" }
  for i in range(limit) { yield i }
}
proc work() [io] {
  var x = 0
  for i in items(10) {
    if i == 4 { break }
    x += i
  }
  print $x
  var y = 9223372036854775800
  for i in items(10) {
    y += i
  }
  print $y
}
work()
""", status: 3, stdout: "producer cleanup\n6\nproducer cleanup\n", stderr: ["integer-overflow", ":14:5"])
}

type ProfiledSite = {kind: Str, name: Str, calls: Int}
type ProfiledSites = {sites: List[ProfiledSite]}

test test_profile_sites_and_counts_match_forced_frames { |ctx|
  let root = test.temp_dir(ctx, name: "profile")?
  let script = fp"{root}/profiled.xsh"
  script.write(r"""pure id(n: Int) -> Int { n }
proc work(n: Int) [io] -> Int {
  var x = 0
  let s = " abcz "
  let xs = [1, 2, 3]
  for i in range(n) {
    if s.trim().count_chars() > 2 { x += 1 }
    if xs.len() > i { x += 1 }
    x = x + i
  }
  var k = 0
  while id(k) < n { k += 1 }
  while s.trim() != "" and k < 30 { k += 1 }
  x + k
}
print ${work(20)}
""")
  let frames_report = fp"{root}/frames.json"
  let direct_report = fp"{root}/direct.json"
  let frames = run.capture --text XSH_INTERNAL_TEST_FORCE_FRAMES=1 XSH_PREPARED_CACHE=off "xsht" profile --json $frames_report $script
  let direct = run.capture --text XSH_PREPARED_CACHE=off env -u XSH_INTERNAL_TEST_FORCE_FRAMES "xsht" profile --json $direct_report $script
  assert frames.status.exited_with(0), frames.stderr
  assert direct.status.exited_with(0), direct.stderr
  let frame_sites = json.read(frames_report)?.require(ProfiledSites)?.sites |> map { |site| f"{site.kind} {site.name} {site.calls}" } |> collect()
  let direct_sites = json.read(direct_report)?.require(ProfiledSites)?.sites |> map { |site| f"{site.kind} {site.name} {site.calls}" } |> collect()
  assert direct_sites == frame_sites
  assert "method count_chars 20" in frame_sites, frame_sites.join(", ")
  assert "pure id 21" in frame_sites, frame_sites.join(", ")
}

test test_value_assignments_agree_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(n: Int) [io] {
  var x = 0
  var text = ""
  var f = 0.5
  var xs: List[Int] = []
  var last: Str? = null
  for i in range(n) {
    x += i
    text = text + "a"
    f = f + 1.5
    xs += [i]
    if i % 2 == 0 { last = text } else { last = null }
  }
  print $x $text $f ${xs.len()} ${last ?? "none"}
}
work(5)
var total = 0
for i in range(4) { total += i }
print $total
""", status: 0, stdout: "10 aaaaa 8 5 aaaaa\n6\n")
}

test test_list_sums_extend_in_place_and_keep_aliases { |ctx|
  compare_routes(ctx, r"""proc work(n: Int) [io] {
  var xs: List[Int] = []
  var ys: List[Int] = [7]
  let before = ys
  for i in range(n) {
    xs = xs + [i]
    ys = ys + [i * 2]
    xs += [0]
  }
  print ${xs.len()} ${ys.len()} ${before.len()} ${xs[2]}
}
work(4)
var top: List[Int] = []
let alias = top
for i in range(3) { top = top + [i] }
print ${top.len()} ${alias.len()} ${top[2]}
""", status: 0, stdout: "8 5 1 1\n3 0 2\n")
}

test test_failing_value_assignment_keeps_its_span_and_traceback { |ctx|
  compare_routes(ctx, r"""proc inner(n: Int) -> Int {
  var x = 9223372036854775800
  for i in range(n) {
    x += i
  }
  x
}
proc outer() -> Int { inner(10) }
print ${outer()}
""", status: 3, stdout: "", stderr: ["err: integer-overflow: integer overflow", ":4:5", "x += i"])
}

test test_string_and_tag_matches_select_their_arms_across_routes { |ctx|
  compare_routes(ctx, r"""enum Mode { Fast, Slow, Off }
proc work(n: Int, mode: Mode, word: Str) [io] {
  var x = 0
  var y = 0
  for i in range(n) {
    match mode {
      Fast => x += 2
      Slow => {
        x += 1
        if x > 3 { continue }
        y += 1
      }
      Off => break
    }
    match word.trim() {
      "a" => y += 10
      "b" => { y += 20 }
      else => y += 1
    }
  }
  print $x $y
}
work(4, Fast, " a ")
work(5, Slow, "b")
work(3, Off, "a")
work(2, Fast, "zzz")
""", status: 0, stdout: "8 40\n5 63\n0 0\n4 2\n")
}

test test_failure_in_a_match_arm_keeps_its_span_across_routes { |ctx|
  compare_routes(ctx, r"""enum Mode { Fast, Slow }
proc inner(n: Int, mode: Mode) -> Int {
  var x = 0
  for i in range(n) {
    match mode {
      Fast => x += 10 / (2 - i)
      Slow => x += 1
    }
  }
  x
}
print ${inner(4, Fast)}
""", status: 3, stdout: "", stderr: ["division-by-zero", ":6:20"])
}

test test_plain_data_lets_agree_across_routes { |ctx|
  compare_routes(ctx, r"""type Pair = {left: Int, right: Int}
proc work(n: Int, words: List[Str]) [io] {
  var total = 0
  var text = ""
  var f = 0.0
  for i in range(n) {
    let value: Int = i * 2 + 1
    let pair = Pair(left: i, right: i + 1)
    let word = words[i % words.len()].trim()
    let scaled = f + 0.5
    let maybe: Int? = if i % 2 == 0 { i } else { null }
    let parts = [i, value]
    total += value + pair.left + pair.right + parts.len() + (maybe ?? 0)
    text = text + word
    f = scaled
    if i > 1 {
      let late = word + "!"
      text = text + late
    }
  }
  print $total $text $f
}
work(4, [" a", "b "])
var top = 0
for i in range(3) {
  let doubled: Int = i + i
  let label = "x"
  top += doubled + label.byte_len()
}
print $top
""", status: 0, stdout: "42 abaa!bb! 2\n9\n")
}

test test_failing_and_escaping_lets_keep_their_spans_across_routes { |ctx|
  compare_routes(ctx, r"""proc pick(items: List[Int], n: Int) -> Int {
  var total = 0
  for i in range(n) {
    let item = items[i]
    total += item
  }
  total
}
print ${pick([1, 2], 2)}
print ${pick([1, 2], 3)}
""", status: 3, stdout: "3\n", stderr: ["index-out-of-range", ":4:16"])
  compare_routes(ctx, r"""proc parse_all(words: List[Str]) [io, error] -> Result[Int] {
  defer { print "deferred" }
  errdefer { print "failed" }
  var total = 0
  for i in range(words.len()) {
    let value = words[i].parse_int()?
    total += value
  }
  Ok(total)
}
print ${parse_all(["1", "2"])?}
print ${parse_all(["1", "x"]) is Err(_)}
""", status: 0, stdout: "deferred\n3\nfailed\ndeferred\ntrue\n")
}

test test_lets_of_streams_and_handles_stay_on_frames { |ctx|
  compare_routes(ctx, r"""proc work(n: Int) [io] {
  var total = 0
  for i in range(n) {
    let s = range(i)
    let t = s.collect()
    total += t.len()
  }
  print $total
}
work(4)
""", status: 0, stdout: "6\n")
}

test test_list_loop_bodies_compute_in_procedures_and_at_top_level { |ctx|
  compare_routes(ctx, r"""type Pair = {name: Str, size: Int}
proc work(xs: List[Int], words: List[Str], pairs: List[Pair]) [io] {
  var total = 0
  var text = ""
  var big = 0
  for x in xs { }
  for x in xs { total += x }
  for w in words {
    match w { "a" => total += 100, "b" => total += 200, else => text = text + w }
  }
  for {name, size} in pairs {
    let doubled = size * 2
    if doubled > 4 { big += 1 } else { text = text + name }
  }
  for x in [] { total += 1000 }
  print $total $text $big
}
work([1, 2, 3, 4], ["a", "q", "b", "r"], [{name: "p", size: 1}, {name: "s", size: 5}])
var y = 0
var names = ""
for x in [5, 6, 7] { y = y + x }
for {name, size} in [{name: "u", size: 1}, {name: "v", size: 2}] {
  names = names + name
  y += size
}
print $y $names
""", status: 0, stdout: "310 qrp 1\n21 uv\n")
}

test test_list_loops_iterate_a_snapshot_of_the_list { |ctx|
  compare_routes(ctx, r"""proc work() [io] {
  var xs = [1, 2, 3]
  var seen = 0
  for x in xs {
    xs += [x]
    seen += 1
  }
  var ys = [1, 2, 3]
  var sum = 0
  for y in ys {
    ys = []
    sum += y
  }
  print $seen ${xs.len()} $sum ${ys.len()}
}
work()
var zs = [4, 5]
var count = 0
for z in zs {
  zs = zs + [z]
  count += z
}
print $count ${zs.len()}
""", status: 0, stdout: "3 6 6 0\n9 4\n")
}

test test_break_continue_and_the_loop_variable_in_list_loops { |ctx|
  compare_routes(ctx, r"""proc work() [io] {
  var x = 0
  for i in [0, 1, 2, 3, 4, 5, 6, 7, 8, 9] {
    if i == 3 { continue }
    if i == 7 { break }
    x = x + i
  }
  var last = -1
  for i in [10, 20, 30] {
    last = i
    for j in [1, 2, 3] {
      if j == 2 { break }
      x += j
    }
  }
  print $x $last
}
work()
""", status: 0, stdout: "21 30\n")
}

test test_failing_list_loop_bodies_keep_their_spans_across_routes { |ctx|
  compare_routes(ctx, r"""proc inner(xs: List[Int]) -> Int {
  var x = 9223372036854775800
  for i in xs {
    x += i
  }
  x
}
proc outer() -> Int { inner([1, 2, 3, 4]) }
print ${outer()}
""", status: 3, stdout: "", stderr: ["err: integer-overflow: integer overflow", ":4:5", "x += i"])
  compare_routes(ctx, r"""proc pick(xs: List[Str]) [io] {
  var n = 0
  for w in xs {
    match w { "a" => n += 1 }
  }
  print $n
}
pick(["a", "b"])
""", status: 3, stdout: "", stderr: [":4:5"])
}

test test_failing_list_loop_body_runs_enclosing_cleanup_once { |ctx|
  compare_routes(ctx, r"""proc work(xs: List[Int]) [io] -> Int {
  defer { print "cleanup" }
  var x = 9223372036854775806
  for i in xs { x += i }
  x
}
print ${work([1, 1, 1])}
""", status: 3, stdout: "cleanup\n", stderr: ["err: integer-overflow: integer overflow", ":4:17"])
}

test test_list_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""proc work() [io] {
  let xs = [0, 1, 2, 3, 4, 5, 6, 7]
  var x = 0
  for i in range(4000000000) {
    for v in xs { x += v }
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}

test test_counted_ranges_agree_across_routes { |ctx|
  compare_routes(ctx, r"""const MAX = 9223372036854775807
const MIN = -9223372036854775807 - 1
proc work(n: Int) [io] {
  var bound = n
  var total = 0
  var turns = 0
  for i in range(bound) {
    bound += 1
    total += i
  }
  var down = 0
  for i in range(5, 2) { down = down * 10 + i }
  var negative = 0
  for i in range(-3) { negative = negative * 10 + i }
  for i in range(3, 3) { turns += 1 }
  for i in range(0) { turns += 1 }
  var high = 0
  for i in range(MAX - 2, MAX) { high = i }
  var low = 0
  for i in range(MIN + 2, MIN) { low = i }
  var nested = 0
  for i in range(n) {
    if i == 1 { continue }
    if i == 3 { break }
    nested += i
  }
  print $total $bound $down $negative $turns ${high == MAX - 1} ${low == MIN + 1} $nested
}
work(4)
var top = 0
var limit = 3
for i in range(1, limit) {
  limit = 10
  top += i
}
print $top
""", status: 0, stdout: "6 8 543 -12 0 true true 2\n3\n")
}

test test_counted_range_bound_failures_agree_across_routes { |ctx|
  compare_routes(ctx, r"""const MIN = -9223372036854775807 - 1
proc work(n: Int) [io] {
  var total = 0
  for i in range(MIN, n) { total += 1 }
  print $total
}
work(9223372036854775807)
""", status: 3, stdout: "", stderr: [":4:12"])
  compare_routes(ctx, r"""proc work(n: Int) [io] {
  var total = 0
  for i in range(n + 9223372036854775807) { total += 1 }
  print $total
}
work(1)
""", status: 3, stdout: "", stderr: ["err: integer-overflow: integer overflow", ":3:18"])
}

test test_returns_leave_admitted_bodies_across_routes { |ctx|
  compare_routes(ctx, r"""type Rule = {package: Str, dependency: Str, native: Bool}
pure applies(rules: List[Rule], package: Str, dependency: Str, native: Bool) -> Bool {
  for rule in rules {
    if rule.package == package and rule.dependency == dependency and (! rule.native or native) {
      return true
    }
  }
  false
}
proc first_over(xs: List[Int], limit: Int) [io] -> Int {
  defer { print "left" $limit }
  var seen = 0
  for x in xs {
    seen += 1
    if x > limit { return x * 10 + seen }
  }
  -1
}
proc wrapped(xs: List[Int]) [error] -> Result[Int] {
  for x in xs {
    if x < 0 { return x }
  }
  Ok(0)
}
let rules = [{package: "a", dependency: "b", native: true}, {package: "c", dependency: "d", native: false}]
print ${applies(rules, "a", "b", false)} ${applies(rules, "a", "b", true)} ${applies(rules, "c", "d", false)} ${applies(rules, "c", "x", true)}
print ${first_over([1, 5, 9, 12], 6)} ${first_over([1, 2], 6)}
print ${wrapped([3, -4, -5])?} ${wrapped([1])?}
var total = 0
for i in range(10) {
  total += first_over([i, i + 1], i)
}
print $total
""", status: 0, stdout: "false true true false\nleft 6\nleft 6\n93 -1\n-4 0\nleft 0\nleft 1\nleft 2\nleft 3\nleft 4\nleft 5\nleft 6\nleft 7\nleft 8\nleft 9\n570\n")
}

test test_lazy_conditions_short_circuit_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(xs: List[Int]) [io] {
  var hits = 0
  var misses = 0
  for x in xs {
    if x != 0 and 12 / x > 2 { hits += 1 }
    if x == 0 or 12 / x < 4 { misses += 1 }
    let both = x > 1 and x < 4
    let either = x < 1 or (x > 3 and x != 5)
    if both { hits += 10 }
    if either { misses += 10 }
  }
  print $hits $misses
}
work([0, 1, 2, 3, 4, 5, 6])
var count = 0
for i in range(6) {
  if i % 2 == 0 and (i > 2 or i == 0) { count += 1 }
}
print $count
""", status: 0, stdout: "24 34\n2\n")
  compare_routes(ctx, r"""proc work(xs: List[Int]) [io] -> Int {
  var hits = 0
  for x in xs {
    if x > 0 and 12 / (x - 3) > 1 { hits += 1 }
  }
  hits
}
print ${work([1, 2, 0, 3])}
""", status: 3, stdout: "", stderr: ["division-by-zero", ":4:18-4:30"])
}

test test_path_lets_and_try_operands_agree_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(names: List[Str]) [io, error] -> Result[Int] {
  var total = 0
  for name in names {
    let place = fp"/tmp/{name}"
    let value = name.parse_int()?
    if place.name == "7" { total += 100 }
    total += value
  }
  Ok(total)
}
print ${work(["1", "7", "3"])?}
print ${work(["1", "x"]) is Err(_)}
""", status: 0, stdout: "111\ntrue\n")
}

test test_calls_hand_their_statements_to_frames_and_resume_the_driver { |ctx|
  compare_routes(ctx, r"""pure double(v: Int) -> Int { v * 2 }
proc noisy(v: Int) [io] -> Int {
  print "noisy" $v
  v + 1
}
proc work(xs: List[Int]) [io] {
  var total = 0
  var seen: Set[Int] = set.empty()
  let bump: pure(v: Int) -> Int = double
  for x in xs {
    let a = x + 1
    let d = double(a)
    total += d
    let n = noisy(x)
    seen = seen.add(n % 3)
    total = total + bump(n)
    if d > 4 { total += noisy(d) }
    print "row" $x $total
  }
  print $total ${seen.len()}
}
work([1, 2, 3])
var top = 0
for i in range(3) {
  top += double(i)
  top = top + noisy(i)
}
print $top
""", status: 0, stdout: "noisy 1\nrow 1 8\nnoisy 2\nnoisy 6\nrow 2 27\nnoisy 3\nnoisy 8\nrow 3 52\n52 3\nnoisy 0\nnoisy 1\nnoisy 2\n12\n")
}

test test_escapes_from_handed_off_calls_run_cleanup_across_routes { |ctx|
  compare_routes(ctx, r"""error StepError = Failed(message: Str)
proc check(v: Int) [error] -> Result[Int, StepError] {
  if v == 3 { return Err(StepError.Failed(message: "three")) }
  Ok(v)
}
proc work(xs: List[Int]) [io, error] -> Result[Int, StepError] {
  defer { print "cleanup" }
  errdefer { print "failed" }
  var total = 0
  for x in xs {
    total += 1
    let v = check(x)?
    total += v
    print "after" $x
  }
  Ok(total)
}
print ${work([1, 2])?}
match work([1, 3, 4]) {
  Ok(v) => print $v
  Err(failure) => print "failed" $failure.message
}
""", status: 0, stdout: "after 1\nafter 2\ncleanup\n5\nafter 1\nfailed\ncleanup\nfailed three\n")
}

test test_control_flow_after_handed_off_calls_agrees_across_routes { |ctx|
  compare_routes(ctx, r"""pure inc(v: Int) -> Int { v + 1 }
proc work(xs: List[Int]) [io] -> Int {
  var total = 0
  for x in xs {
    let y = inc(x)
    if y == 3 { continue }
    if y == 6 { break }
    total += y
    if y > 100 { return y }
    let z = inc(y)
    if z == 5 { return total * 100 }
    total += z
  }
  total
}
print ${work([1, 2, 5, 9])} ${work([0, 1, 2, 3])} ${work([150])}
var acc = 0
while acc < 20 {
  acc = inc(acc)
  if acc % 5 == 0 { acc = inc(acc) }
}
print $acc
""", status: 0, stdout: "5 1200 151\n21\n")
}

test test_handed_off_defers_run_at_the_end_of_each_iteration { |ctx|
  compare_routes(ctx, r"""proc noisy(v: Int) [io] -> Int {
  print "noisy" $v
  v
}
proc work(xs: List[Int]) [io] {
  for x in xs {
    let a = x * 2
    defer { print "defer" $x $a }
    let b = noisy(a)
    print "body" $b
  }
  print "done"
}
work([1, 2])
""", status: 0, stdout: "noisy 2\nbody 2\ndefer 1 2\nnoisy 4\nbody 4\ndefer 2 4\ndone\n")
}

test test_failure_in_a_handed_off_call_keeps_its_traceback { |ctx|
  compare_routes(ctx, r"""proc inner(v: Int) -> Int {
  let parts = [1, 2, 3]
  parts[v]
}
proc work(xs: List[Int]) [io] -> Int {
  var total = 0
  for x in xs {
    total += 1
    total += inner(x)
  }
  total
}
print ${work([0, 1, 5])}
""", status: 3, stdout: "", stderr: ["index-out-of-range", ":3:3-3:11"])
}

test test_yields_after_calls_resume_the_producer_body { |ctx|
  compare_routes(ctx, r"""pure square(v: Int) -> Int { v * v }
stream squares(limit: Int) -> Stream[Int] {
  for i in range(limit) {
    let s = square(i)
    if s % 2 == 0 { yield s }
    let t = square(s)
    yield t
  }
}
var total = 0
for v in squares(5) {
  total += v
  total = total + square(v) % 7
}
print $total
""", status: 0, stdout: "389\n")
}

test test_handed_off_iterations_stop_at_a_signal { |ctx|
  let output = test.expect(
    ctx,
    r"""pure step(v: Int) -> Int { v % 3 }
proc work() [io] {
  var x = 0
  for i in range(4000000000) {
    x += step(i)
    let t = i % 5
    x += t
  }
  print $x
}
run sh -c r"(sleep 0.1; kill -TERM $PPID) >/dev/null 2>&1 &"
work()
""",
    status: 3,
  )?
  assert output.stdout == "", output.stdout
}

test test_call_rows_store_escape_and_fail_like_frames { |ctx|
  compare_routes(ctx, r"""pure divide(v: Int) -> Int { 10 / (3 - v) }
error HalfError = Odd(value: Int)
pure half(v: Int) -> Result[Int, HalfError] {
  if v % 2 == 0 { return Ok(v / 2) }
  Err(HalfError.Odd(value: v))
}
proc halves(xs: List[Int]) [io, error] -> Result[Int, HalfError] {
  defer { print "halves done" }
  var total = 0
  for x in xs {
    let h = half(x)?
    total += h
    total = total + divide(x % 3)
  }
  Ok(total)
}
print ${halves([2, 4, 8])?}
print ${halves([2, 3]) is Err(_)}
var x = 0
for i in range(5) { x = divide(i) }
print $x
""", status: 3, stdout: "halves done\n32\nhalves done\ntrue\n", stderr: ["division-by-zero", ":1:30-1:42"])
  compare_routes(ctx, r"""pure divide(v: Int) -> Int { 10 / (3 - v) }
proc work(n: Int) -> Int {
  var x = 0
  for i in range(n) {
    x += 1
    x = divide(i)
  }
  x
}
print ${work(5)}
""", status: 3, stdout: "", stderr: ["division-by-zero", ":1:30-1:42"])
}

test test_method_and_call_rows_continue_on_frames_and_resume_the_driver { |ctx|
  compare_routes(ctx, r"""type Item = {name: Str, n: Int}
proc label(item: Item, sep: Str = "-") -> Str { f"{item.name}{sep}{item.n}" }
proc work(items: List[Item]) [io] -> Int {
  var total = 0
  var text = ""
  for item in items {
    text = item.name.trim()
    let shown = label(item)
    total += shown.byte_len()
    let n = text.byte_len()
    total = total + n
    text = label(item, sep: "+")
  }
  print $text
  total
}
print ${work([{name: " a ", n: 1}, {name: "bb", n: 22}])}
var words: List[Str] = []
for w in ["x", " y ", "z"] {
  words = words + [w.trim()]
  if w.trim() == "y" { continue }
  print ${words.len()}
}
""", status: 0, stdout: "bb+22\n13\n1\n3\n")
}

test test_decoded_operands_compute_like_frames { |ctx|
  compare_routes(ctx, r"""proc work(n: Int, label: Str) [io] {
  var x = 0
  var y = 7
  var hits = 0
  var named = 0
  var flag = false
  for i in range(n) {
    let t = (i * 3 + y) % 5 - (x - i * i) / 2
    x = x + t * 2 - i
    y = -y + i * 2
    flag = !(i < n - 1) or flag
    if i % 3 == 0 and !flag { hits += 1 } else if t >= y { hits = hits + 2 }
    if label == "a" { named = named + i }
    let same = label + "b" == "ab"
    if same and i > 2 { named -= 1 }
  }
  print $x $y $hits $named $flag
}
work(9, "a")
work(4, "z")
var total = 0
var s = 1
for i in range(6) {
  total = total + i * s - total % 7
  s = 0 - s
}
print $total $s
""", status: 0, stdout: "64 1 9 30 true\n14 11 3 0 true\n-5 1\n")
}

test test_decoded_operand_failures_keep_their_spans_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(n: Int) -> Int {
  var x = 0
  var d = 3
  for i in range(n) {
    x = x + 12 / (d - i)
  }
  x
}
print ${work(5)}
""", status: 3, stdout: "", stderr: ["division by zero", ":5:13"])
  compare_routes(ctx, r"""proc work(n: Int) -> Int {
  var big = 9223372036854775000
  var x = 0
  for i in range(n) {
    let t = i * 400
    x = 1 + (big + t)
  }
  x
}
print ${work(5)}
""", status: 3, stdout: "", stderr: ["integer overflow", ":6:14"])
  compare_routes(ctx, r"""proc work(n: Int) -> Bool {
  var big = 9223372036854775000
  var seen = false
  for i in range(n) {
    seen = big + i * 400 > 0
  }
  seen
}
print ${work(5)}
""", status: 3, stdout: "", stderr: ["integer overflow", ":5:12"])
}

test test_decoded_field_index_byte_and_text_operands_agree_across_routes { |ctx|
  compare_routes(ctx, r"""proc work(n: Int, words: List[Str], xs: List[Int]) [io] {
  let r = {count: 3, size: 10}
  var total = 0
  var hits = 0
  for i in range(n) {
    let w = words[i % words.len()]
    total = total + r.count * xs[i % 3] + w.byte_len()
    total += w.byte_at(i % 4) ?? 7
    if w.starts_with("ab") { hits += 1 }
    if "c" in w and w.trim() != "" { hits = hits + 10 }
    if w.trim().is_empty() { hits = hits + 100 }
    if w.ends_with("d") { hits -= 1 }
  }
  print $total $hits
}
work(9, ["abc", "  ", "abd", "x"], [1, 2, 3])
""", status: 0, stdout: "644 233\n")
  compare_routes(ctx, r"""proc work(n: Int, xs: List[Int]) -> Int {
  var total = 0
  for i in range(n) {
    total = total + xs[i] * 2
  }
  total
}
print ${work(5, [1, 2, 3])}
""", status: 3, stdout: "", stderr: ["index-out-of-range: list index", ":4:21"])
}

test test_explicit_wrapped_returns_agree_across_routes { |ctx|
  compare_routes(ctx, r"""pure optional(item: Int) -> Int? {
  if item < 0 { return null }
  return item
}
pure wrapped(item: Int) -> Result[Int] {
  return item
}
print (optional(12) ?? 0)
print (optional(-1) ?? -2)
print (wrapped(15)?)
""", status: 0, stdout: "12\n-2\n15\n")
}
