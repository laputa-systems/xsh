use json

type Hook = {name: Str, call: pure(n: Int) -> Int}

pure double(n: Int) -> Int {
  n * 2
}

pure pick(hooks: Map[Hook], name: Str) -> Hook? {
  hooks.get(name) ?? null
}

proc contents(path: Path) [fs] -> Str? {
  path.read_text() ?? null
}

test test_null_fallback_keeps_a_success_and_replaces_an_error { |_|
  let ports: Map[Int] = {web: 80}
  let present = ports.get("web") ?? null
  let missing = ports.get("db") ?? null
  assert present == 80
  assert missing == null
  assert ("12".parse_int() ?? null) == 12
}

test test_null_fallback_narrows_like_any_optional { |_|
  let ports: Map[Int] = {web: 80}
  let port = ports.get("web") ?? null
  var next = 0
  if port != null {
    next = port + 1
  }

  assert next == 81

  var bound = 0
  if let found = ports.get("web") ?? null {
    bound = found
  }

  assert bound == 80
  assert ((ports.get("db") ?? null) ?? 7) == 7
}

test test_null_fallback_crosses_calls_records_and_lists { |_|
  let hooks: Map[Hook] = {double: {name: "double", call: double}}
  let hook = pick(hooks, "double")
  assert hook != null
  assert hook.call(4) == 8
  assert pick(hooks, "none") == null

  let row = {spare: "x".parse_int() ?? null}
  assert row.spare == null
  let codes = [(run sh -c "exit 0").exit_code() ?? null, (run sh -c "exit 4").exit_code() ?? null]
  assert (codes[0] ?? 9) == 0
  assert (codes[1] ?? 9) == 4
}

test test_null_fallback_covers_a_failed_effect { |ctx|
  let present = test.temp_file(ctx, name: "present", contents: b"kept")?
  assert contents(present) == "kept"
  assert contents(fp"{present}.missing") == null
}

test test_null_fallback_keeps_an_optional_or_dynamic_value { |_|
  let sizes: Map[Int?] = {web: null, db: 5}
  let web: Int? = sizes.get("web") ?? null
  let db: Int? = sizes.get("db") ?? null
  assert web == null
  assert db == 5

  let fields = json.decode("{\"run\": \"build\"}")?.require(Map[Any])?
  assert (fields.get("run") ?? null).require(Str)? == "build"
}
