type Counts = {requests: Int, records: Int, reuses: Int, checks: Int, hits: Int}
type OwnedCounts = {kind: Str, counts: Counts}
type CacheSummary = {owners: Int, totals: Counts}
type TraceSummary = {shared: CacheSummary, private: CacheSummary, repeated_private_keys: Int}

const EMPTY = Counts(requests: 0, records: 0, reuses: 0, checks: 0, hits: 0)
const DECIMAL = rx"^[0-9]+$"

pure summarize(owners: Map[Str], keys: Map[OwnedCounts], kind: Str) -> CacheSummary {
  var totals = EMPTY
  for entry in keys.values() {
    if entry.kind == kind {
      let count = entry.counts
      totals = {
        requests: totals.requests + count.requests,
        records: totals.records + count.records,
        reuses: totals.reuses + count.reuses,
        checks: totals.checks + count.checks,
        hits: totals.hits + count.hits,
      }
    }
  }

  {owners: [value for value in owners.values() if value == kind].len(), totals}
}

# The fixture validates the actual wire trace, including per-key sequencing.
# A key is all six tab-separated identity fields, not merely the module name.
proc reconcile_trace(rows: List[Str]) -> Result[TraceSummary] {
  var owners: Map[Str] = {}
  var keys: Map[OwnedCounts] = {}
  var shared: Map[Str] = {}
  var private: Map[Str] = {}
  var repeats: Set[Str] = set.empty()
  var sequence = null
  var entry_requested = false
  for row in rows {
    let fields = row.split("\t")
    assert fields.len() == 13 and fields[0..2] == ["W9CACHE", "2"], row
    assert DECIMAL.matches(fields[2]) and DECIMAL.matches(fields[3]) and DECIMAL.matches(fields[4]), row
    let id = fields[3] as UInt
    if let previous = sequence {
      assert previous < id, row
    }
    sequence = id

    let owner = fields[4]
    let kind = fields[5]
    let event = fields[6]
    assert kind in ["shared", "private"], row
    if event == "cache" {
      assert owner not in owners and fields[7..] == ["-", "-", "-", "-", "-", "-"], row
      owners[owner] = kind
      continue
    }
    assert (owners.get(owner) ?? "") == kind, row

    let role = fields[11]
    assert fields[7] != "" and fields[8] != "", row
    assert DECIMAL.matches(fields[9]) and DECIMAL.matches(fields[10]), row
    assert role in ["Entry", "User", "Embedded"] and fields[12] in ["Str", "Bytes"], row
    let key = fields[7..].join("\t")
    let owned_key = owner + "\t" + key
    var counts = (keys.get(owned_key) ?? {kind, counts: EMPTY}).counts
    match event {
      "requested" => {
        counts.requests += 1
        if role == "Entry" {
          entry_requested = true
        } else if kind == "shared" {
          assert (shared.get(key) ?? owner) == owner, row
          shared[key] = owner
        } else {
          repeats = repeats.add(key) when (private.get(key) ?? owner) != owner
          private[key] = owner
        }
      }
      "prepared" => {
        assert counts.records == 0 and counts.records + counts.reuses < counts.requests, row
        counts.records += 1
      }
      "reuse" => {
        assert counts.records + counts.reuses < counts.requests, row
        counts.reuses += 1
      }
      "checked" => {
        assert counts.checks == 0 and counts.checks + counts.hits < counts.requests, row
        counts.checks += 1
      }
      "check_hit" => {
        assert counts.checks > 0 and counts.hits < counts.reuses and counts.checks + counts.hits < counts.requests, row
        counts.hits += 1
      }
      else => fail f"unknown cache event: {row}"
    }
    keys[owned_key] = {kind, counts}
  }

  assert entry_requested, "trace has no requested entry"
  for {key, value} in keys {
    let counts = value.counts
    assert counts.records == 1 and counts.checks == 1, key
    assert counts.records + counts.reuses == counts.requests, key
    assert counts.checks + counts.hits == counts.requests and counts.reuses == counts.hits, key
  }
  Ok({
    shared: summarize(owners, keys, "shared"),
    private: summarize(owners, keys, "private"),
    repeated_private_keys: repeats.len(),
  })
}

test test_lint_trace_validator_accepts_two_roots_reusing_one_shared_module { |ctx|
  let root = test.temp_dir(ctx, name: "lint-cache-trace")?
  fp"{root}/shared.xsh".write("##! A shared module.\n\n## The shared answer.\nexport pure answer() -> Int { 42 }\n")
  for name in ["a.xsh", "b.xsh"] {
    fp"{root}/{name}".write("use shared\nprint shared.answer()\n")
  }

  let xsht = fp"{ctx.xsh_bin.parent()}/xsht"
  let trace = fp"{root}/cache.tsv"
  let stdout = fp"{root}/stdout"
  let stderr = fp"{root}/stderr"
  let command = process.command_argv(
    xsht, [xsht, "lint", "a.xsh", "b.xsh"],
    cwd: root, env: {XSH_W9_CACHE_TRACE: trace}, env_clear: true, stdout:, stderr:, timeout: 10s,
  )
  let status = process.run(command)?
  let diagnostics = stderr.read_text()?
  assert status.exited_with(0), diagnostics
  assert diagnostics.ends_with("\n"), diagnostics
  let lines = diagnostics.split("\n")
  assert lines.len() == 2 and lines[0].starts_with("xsht lint: ") and " (thread time by stage: " in lines[0], diagnostics

  let rows = trace.read_text()?.split("\n")
  assert rows[-1] == "", "trace must end with a complete row"
  let trace_rows = rows[..-1]
  let summary = reconcile_trace(trace_rows)?
  assert summary == {
    shared: {owners: 1, totals: {requests: 4, records: 3, reuses: 1, checks: 3, hits: 1}},
    private: {owners: 1, totals: {requests: 1, records: 1, reuses: 0, checks: 1, hits: 0}},
    repeated_private_keys: 0,
  }, json.encode(summary)?

  let fields = [row.split("\t") for row in trace_rows]
  let policy = [row for row in fields if row[5] == "private"]
  assert [row[6] for row in policy] == ["cache", "requested", "prepared", "checked"]
  for row in policy {
    assert row[4] == policy[0][4], row.join("\t")
    if row[6] != "cache" {
      assert row[7] == "\"<entry>\"" and row[11..] == ["Entry", "Str"], row.join("\t")
    }
  }

  let events = [row[6] for row in fields if row[7].ends_with("/shared.xsh\"") and row[11..] == ["User", "Str"]]
  for expected in [{event: "requested", count: 2}, {event: "prepared", count: 1}, {event: "reuse", count: 1}, {event: "checked", count: 1}, {event: "check_hit", count: 1}] {
    assert [event for event in events if event == expected.event].len() == expected.count, events.join(", ")
  }

  let duplicate_shared = another_owner(fields, 1000, "999", "shared")
  let first_private = another_owner(fields, 1000, "999", "private")
  let second_private = another_owner(fields, 1010, "1000", "private")
  let private_repetition = reconcile_trace([@trace_rows, @first_private, @second_private])?
  assert private_repetition.shared == summary.shared
  assert private_repetition.repeated_private_keys == 1
  assert private_repetition.private == {owners: 3, totals: {requests: 3, records: 3, reuses: 0, checks: 3, hits: 0}}

  for invalid in [
    [@trace_rows, @duplicate_shared],
    [],
    trace_rows[1..],
    [@trace_rows, trace_rows[0]],
    [row for row in trace_rows if "\tcheck_hit\t" not in row],
    [row.replace("\tUser\t", with: "\tUnknown\t") for row in trace_rows],
  ] {
    assert try { reconcile_trace(invalid)? } is Err(_), "accepted invalid cache trace"
  }
}

# Re-emit one real module key under a new owner to exercise cross-owner
# isolation independently from the ordinary two-root fixture's fixed totals.
pure another_owner(rows: List[List[Str]], sequence: Int, owner: Str, kind: Str) -> List[Str] {
  let module_rows = [row for row in rows if row[7].ends_with("/shared.xsh\"")]
  let selected = [rows[0], @[[row for row in module_rows if row[6] == event][0] for event in ["requested", "prepared", "checked"]]]
  [
    [@selected[index][..3], f"{sequence + index}", owner, kind, @selected[index][6..]].join("\t")
    for index in range(selected.len())
  ]
}
