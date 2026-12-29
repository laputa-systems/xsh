type AdviceCase = {source: Str, status: Int, headers: List[Str], labels: List[Str], locations: List[Str]}

pure diagnostic_headers(stderr: Str) -> List[Str] {
  collect {
    for line in stderr.lines() {
      yield line when line.starts_with("warn[") or line.starts_with("err[") or line.starts_with("note[")
    }
  }
}

proc expect_advice(file: Path, rule: Str, case: AdviceCase) [fs, process, env, error] {
  file.write(case.source)
  let checked = run.capture --text "xsht" check $file
  assert checked.status.exited_with(0), case.source + checked.stderr
  let reported = run.capture --text "xsht" lint --only $rule $file
  assert reported.status.exited_with(case.status), case.source + reported.stderr
  assert diagnostic_headers(reported.stderr) == case.headers, reported.stderr
  let labels = [line.trim() for line in reported.stderr.lines() if line.trim().starts_with("^")]
  assert labels == case.labels, reported.stderr
  let locations = [line.trim().split("/")[-1] for line in reported.stderr.lines() if "lint.xsh:" in line]
  assert locations == case.locations, reported.stderr
  assert "help: " not in reported.stderr, reported.stderr
  let fixed = run.capture --text "xsht" lint --fix --only $rule $file
  assert fixed.status.exited_with(case.status), fixed.stderr
  assert diagnostic_headers(fixed.stderr) == case.headers, fixed.stderr
  assert file.read_text()? == case.source
}

test test_list_any_union_advice_covers_closed_writes { |ctx|
  let root = test.temp_dir(ctx, name: "typed-advice")?
  let file = fp"{root}/lint.xsh"
  let cases = [
    AdviceCase(source: r"""proc build(root: Path) [process, error] {
  let argv: List[Any] = ["make", "-C", root, 4]
  print ${argv.len()}
}
""", status: 1, headers: ["warn[lint.list-any-union]: every element of this `List[Any]` is one of 3 types"], labels: ["^^^^^^^^^ the closed type is `List[Union[Str, Path, Int]]`"], locations: ["lint.xsh:2:13"]),
    AdviceCase(source: r"""proc build(root: Path) [process, error] {
  let argv: List[Union[Str, Path, Int]] = ["make", "-C", root, 4]
  print ${argv.len()}
}
""", status: 0, headers: [], labels: [], locations: []),
    AdviceCase(source: r"""let defaults: List[Any] = [1, "one"]

pure pick(flag: Bool) -> Int {
  if flag {
    let inner: List[Any] = [1.5, "x"]
    return inner.len()
  }

  defaults.len()
}
""", status: 1, headers: ["warn[lint.list-any-union]: every element of this `List[Any]` is one of 2 types", "warn[lint.list-any-union]: every element of this `List[Any]` is one of 2 types"], labels: ["^^^^^^^^^ the closed type is `List[Union[Str, Int]]`", "^^^^^^^^^ the closed type is `List[Union[Str, Float]]`"], locations: ["lint.xsh:1:15", "lint.xsh:5:16"]),
    AdviceCase(source: r"""proc compile(cc: Path, flags: List[Str], levels: List[Int], debug: Bool) [error] {
  var argv: List[Any] = [cc, "-c"]
  argv = [@argv, @flags]
  if debug {
    for level in levels {
      argv += ["-g", level]
    }
  } else {
    argv = [cc, "-E"]
  }

  print ${argv.len()}
}
""", status: 1, headers: ["warn[lint.list-any-union]: every element of this `List[Any]` is one of 3 types"], labels: ["^^^^^^^^^ the closed type is `List[Union[Str, Path, Int]]`"], locations: ["lint.xsh:2:13"]),
    AdviceCase(source: r"""pure more() -> List[Any] {
  [1.5]
}

proc compile(cc: Path, raw: Any, rest: List[Any]) [error] {
  var computed: List[Any] = [cc, "-c"]
  computed += more()
  var indexed: List[Any] = [cc, "-c"]
  indexed[0] = 1.5
  var dynamic: List[Any] = [cc, "-c"]
  dynamic += [raw]
  var spliced: List[Any] = [cc, "-c"]
  spliced += [@rest]
  var replaced: List[Any] = [cc, "-c"]
  replaced = more()
  print ${computed.len() + indexed.len() + dynamic.len() + spliced.len() + replaced.len()}
}
""", status: 0, headers: [], labels: [], locations: []),
    AdviceCase(source: r"""type Named = {name: Str}

proc build(root: Path, raw: Any, rest: List[Any], named: Named) [error] {
  let same: List[Any] = ["a", "b"]
  let dynamic: List[Any] = ["a", raw]
  let spliced: List[Any] = ["a", root, @rest]
  let overlapping: List[Any] = [1, "a".byte_len()]
  let record: List[Any] = ["a", named]
  let many: List[Any] = [1, 1.5, "a", root, true]
  let empty: List[Any] = []
  let typed: List[Union[Str, Path]] = ["a", root]
  print ${same.len() + dynamic.len() + spliced.len() + overlapping.len()}
  print ${record.len() + many.len() + empty.len() + typed.len()}
}
""", status: 0, headers: [], labels: [], locations: []),
  ]
  for case in cases {
    expect_advice(file, "lint.list-any-union", case)
  }
}

test test_typed_callable_advice_covers_closed_callers { |ctx|
  let root = test.temp_dir(ctx, name: "typed-advice")?
  let file = fp"{root}/lint.xsh"
  let cases = [
    AdviceCase(source: r"""proc debug_build(root: Path) [fs, error] -> Result[Unit] {
  root.mkdir()
}

proc release_build(root: Path) {
  root.mkdir()
  run make -C $root
}

proc build_with(build: Proc, root: Path) -> Result[Unit, Error] {
  let _ = build.call(root)?
}

build_with(debug_build, p"/a")
build_with(root: p"/b", build: release_build)
""", status: 0, headers: ["note[lint.prefer-typed-callable]: every call of `build_with` passes a function with one signature as `build`"], labels: ["^^^^ the callable type is `proc(root: Path) [fs, process, error] -> Result[Unit]`"], locations: ["lint.xsh:10:24"]),
    AdviceCase(source: r"""pure double(n: Int) -> Int {
  n * 2
}

pure triple(n: Int) -> Int {
  n * 3
}

pure apply(scale: Pure, n: Int) -> Result[Int] {
  scale.call(n).require(Int)
}

print ${apply(double, 1)? + apply(triple, 1)?}
""", status: 0, headers: ["note[lint.prefer-typed-callable]: every call of `apply` passes a function with one signature as `scale`"], labels: ["^^^^ the callable type is `pure(n: Int) -> Int`"], locations: ["lint.xsh:9:19"]),
    AdviceCase(source: r"""type Quantity = Int
pure quantity(value: Quantity) -> Quantity { value }
pure integer(value: Int) -> Int { value }
pure apply(callback: Pure, value: Int) -> Result[Int] { callback.call(value).require(Int) }
print ${apply(quantity, 1)? + apply(integer, 2)?}
""", status: 0, headers: [], labels: [], locations: []),
    AdviceCase(source: r"""pure explicit(value: Int) -> Int { value }
pure inferred(value: Int) { value }
pure apply(callback: Pure, value: Int) -> Result[Int] { callback.call(value).require(Int) }
print ${apply(explicit, 1)? + apply(inferred, 2)?}
""", status: 0, headers: ["note[lint.prefer-typed-callable]: every call of `apply` passes a function with one signature as `callback`"], labels: ["^^^^ the callable type is `pure(value: Int) -> Int`"], locations: ["lint.xsh:3:22"]),
    AdviceCase(source: r"""pure first(value: Int = 1) -> Int { value }
pure second(value: Int = 1) -> Int { value + 1 }
pure apply(callback: Pure, value: Int) -> Result[Int] { callback.call(value).require(Int) }
print ${apply(first, 1)? + apply(second, 2)?}
""", status: 0, headers: [], labels: [], locations: []),
    AdviceCase(source: r"""proc debug_build(root: Path) [fs, error] -> Result[Unit] {
  root.mkdir()
}

proc release_build(root: Path) {
  root.mkdir()
  run make -C $root
}

proc other(dir: Path) [fs, error] -> Result[Unit] {
  dir.mkdir()
}

proc build_with(build: Proc, root: Path) -> Result[Unit, Error] {
  let _ = build.call(root)?
}

build_with(debug_build, p"/a")
build_with(other, p"/b")
""", status: 0, headers: [], labels: [], locations: []),
    AdviceCase(source: r"""##! Callable advice export control.
proc debug_build(root: Path) [fs, error] -> Result[Unit] {
  root.mkdir()
}

proc release_build(root: Path) {
  root.mkdir()
  run make -C $root
}

## Builds.
export proc build_with(build: Proc, root: Path) -> Result[Unit, Error] {
  let _ = build.call(root)?
}

build_with(debug_build, p"/a")
""", status: 0, headers: [], labels: [], locations: []),
    AdviceCase(source: r"""proc debug_build(root: Path) [fs, error] -> Result[Unit] {
  root.mkdir()
}

proc release_build(root: Path) {
  root.mkdir()
  run make -C $root
}

proc build_with(build: Proc, root: Path) -> Result[Unit, Error] {
  let _ = build.call(root)?
}

let held = build_with
held(debug_build, p"/a")
build_with(debug_build, p"/b")
""", status: 0, headers: [], labels: [], locations: []),
    AdviceCase(source: r"""proc debug_build(root: Path) [fs, error] -> Result[Unit] {
  root.mkdir()
}

proc release_build(root: Path) {
  root.mkdir()
  run make -C $root
}

proc build_with(build: Proc, root: Path) -> Result[Unit, Error] {
  let _ = build.call(root)?
}

proc forward(build: Proc, root: Path) {
  build_with(build, root)
}

forward(debug_build, p"/a")
build_with(debug_build, p"/b")
""", status: 0, headers: ["note[lint.prefer-typed-callable]: every call of `forward` passes a function with one signature as `build`"], labels: ["^^^^ the callable type is `proc(root: Path) [fs, error] -> Result[Unit]`"], locations: ["lint.xsh:14:21"]),
    AdviceCase(source: r"""proc debug_build(root: Path) [fs, error] -> Result[Unit] {
  root.mkdir()
}

proc release_build(root: Path) {
  root.mkdir()
  run make -C $root
}

proc build_with(build: Proc, root: Path) -> Result[Unit, Error] {
  let _ = build.call(root)?
}

debug_build(p"/a")
release_build(p"/b")
""", status: 0, headers: [], labels: [], locations: []),
  ]
  for case in cases {
    expect_advice(file, "lint.prefer-typed-callable", case)
  }
}
