const SQLITE_STEPS = [
  ["CREATE TABLE task (id TEXT NOT NULL, state TEXT NOT NULL)", "INSERT INTO task VALUES ('a', 'open')"],
  ["ALTER TABLE task ADD COLUMN ended INTEGER", "INSERT INTO task VALUES ('b', 'done', 5)"],
]

type SqlTestCell = Union[Int, Float, Str, Bytes]?

pure sqlite_rows(actual: List[List[SqlTestCell]], expected: List[List[SqlTestCell]]) -> Bool {
  actual == expected
}

test test_sqlite_memory_is_private_and_preserves_table_shape {
  with first = sqlite.memory()? {
    with second = sqlite.memory()? {
      let _ = first.execute("CREATE TABLE item (value INTEGER)")?
      assert second.query("SELECT value FROM item") is Err(_)
      let empty = first.query("SELECT value AS repeated, value AS repeated FROM item")?
      assert empty.columns == ["repeated", "repeated"]
      assert empty.rows == []
      let _ = first.execute("INSERT INTO item VALUES (2), (1)")?
      let result = first.query("SELECT value FROM item ORDER BY value")?
      assert sqlite_rows(result.rows, [[1], [2]])
    }
  }
}

test test_sqlite_keeps_engine_detail_in_structured_errors {
  with db = sqlite.memory()? {
    if let Err(.Engine {message, operation, code, extended_code}) = db.execute("UPDATE meta SET value = ? WHERE key = ?", ["new", "version"]) {
      assert "no such table: meta" in message
      assert operation == "execute"
      assert code == 1
      assert extended_code == 1
    } else {
      test.fail("expected SqliteError.Engine for a missing table")
    }
    let _ = db.execute("CREATE TABLE item (value INTEGER CONSTRAINT positive_value CHECK (value > 0))")?
    if let Err(.Constraint {message, operation, code, extended_code}) = db.execute("INSERT INTO item VALUES (0)") {
      assert "CHECK constraint failed: positive_value" in message
      assert operation == "execute"
      assert code == 19
      assert extended_code == 275
    } else {
      test.fail("expected SqliteError.Constraint for a failed CHECK")
    }
  }
}

test test_sqlite_renders_engine_detail { |ctx|
  let failed = test.expect(ctx, """
with db = sqlite.memory()? {
  let _ = db.execute("UPDATE meta SET value = ? WHERE key = ?", ["new", "version"])?
}
""", status: 3, stderr: ["sqlite.execute:", "no such table: meta"])?
  assert failed.stdout == ""
}

test test_sqlite_binds_an_optional_value {
  with db = sqlite.memory()? {
    let _ = db.execute("CREATE TABLE item (name TEXT, size INTEGER)")?
    let name: Str? = "a"
    let size: Int? = null
    let _ = db.execute("INSERT INTO item VALUES (?, ?)", [name, size])?
    assert sqlite_rows(db.query("SELECT name, size FROM item WHERE name = ?", [name])?.rows, [["a", null]])
    assert db.query("SELECT name FROM item WHERE size = ?", [size])?.rows == []
  }
}

test test_sqlite_binds_values_without_interpreting_text {
  with db = sqlite.memory()? {
    let _ = db.execute("CREATE TABLE item (value)")?
    let text = "'); DROP TABLE item; --"
    let _ = db.execute("INSERT INTO item VALUES (?)", [text])?
    let _ = db.execute("INSERT INTO item VALUES (?)", [null])?
    let _ = db.execute("INSERT INTO item VALUES (?)", [b"\x00\xff"])?
    let _ = db.execute("INSERT INTO item VALUES (?)", [b""])?
    let _ = db.execute("INSERT INTO item VALUES (?)", [""])?
    let _ = db.execute("INSERT INTO item VALUES (?)", [true])?
    let result = db.query("SELECT value FROM item ORDER BY rowid")?
    assert sqlite_rows(result.rows, [[text], [null], [b"\x00\xff"], [b""], [""], [1]])
    assert sqlite_rows(db.query("SELECT ?2, ?2, ?1", [11, 22])?.rows, [[22, 22, 11]])
    assert db.query("SELECT ?", []) is Err(.InvalidArgument {..})
    assert db.query("SELECT 1", [1]) is Err(.InvalidArgument {..})
    assert db.query("SELECT :named", [1]) is Err(.InvalidArgument {..})
  }
}

test test_sqlite_statement_checks_happen_before_execution {
  with db = sqlite.memory()? {
    let _ = db.execute("CREATE TABLE item (value INTEGER)")?
    assert db.execute("INSERT INTO item VALUES (1) RETURNING value") is Err(.InvalidArgument {..})
    assert db.query("SELECT value FROM item")?.rows == []
    assert sqlite_rows(db.query("INSERT INTO item VALUES (2), (3) RETURNING value")?.rows, [[2], [3]])
    assert db.execute("DELETE FROM item; DELETE FROM item") is Err(_)
    assert sqlite_rows(db.query("SELECT value FROM item ORDER BY value; -- trailing comment\n")?.rows, [[2], [3]])
  }
}

test test_sqlite_transactions_and_aliases {
  with db = sqlite.memory()? {
    let _ = db.execute("CREATE TABLE item (value INTEGER)")?
    assert ! db.in_transaction()?
    db.begin(mode: .Immediate)
    assert db.in_transaction()?
    assert db.begin() is Err(_)
    let _ = db.execute("INSERT INTO item VALUES (1)")?
    db.rollback()
    assert ! db.in_transaction()?
    assert db.query("SELECT value FROM item")?.rows == []
    db.begin()
    let _ = db.execute("INSERT INTO item VALUES (2)")?
    db.commit()
    assert sqlite_rows(db.query("SELECT value FROM item")?.rows, [[2]])
    let alias = db
    db.close()
    assert alias.query("SELECT 1") is Err(.Closed {..})
  }
}

test test_sqlite_persists_and_rolls_back_scope { |ctx|
  let dir = test.temp_dir(ctx)?
  let file = fp"{dir}/state.sqlite"
  with db = sqlite.open(file)? {
    let _ = db.execute("CREATE TABLE item (value INTEGER)")?
    let _ = db.execute("INSERT INTO item VALUES (1)")?
    db.begin()
    let _ = db.execute("INSERT INTO item VALUES (2)")?
  }
  with db = sqlite.open(file, mode: .ReadWrite)? {
    assert sqlite_rows(db.query("SELECT value FROM item")?.rows, [[1]])
  }
  with db = sqlite.open(file, mode: .ReadOnly)? {
    assert db.execute("INSERT INTO item VALUES (3)") is Err(.Open {..})
  }
  assert sqlite.open(fp"{dir}/missing", mode: .ReadOnly) is Err(.Open {..})
}

test test_sqlite_failed_commit_keeps_transaction_open {
  with db = sqlite.memory()? {
    let _ = db.execute("CREATE TABLE parent (id INTEGER PRIMARY KEY)")?
    let _ = db.execute("CREATE TABLE child (id INTEGER REFERENCES parent(id) DEFERRABLE INITIALLY DEFERRED)")?
    db.begin()
    let _ = db.execute("INSERT INTO child VALUES (1)")?
    assert db.commit() is Err(.Constraint {..})
    assert db.in_transaction()?
    db.rollback()
    assert ! db.in_transaction()?
  }
}

test test_sqlite_closed_scope_and_external_process { |ctx|
  let dir = test.temp_dir(ctx)?
  let file = fp"{dir}/state.sqlite"
  let stale = with db = sqlite.open(file)? {
    let _ = db.execute("CREATE TABLE item (value INTEGER)")?
    run true
    let _ = db.execute("INSERT INTO item VALUES (7)")?
    db
  }?
  assert stale.query("SELECT 1") is Err(.Closed {..})
  with db = sqlite.open(file)? {
    assert sqlite_rows(db.query("SELECT value FROM item")?.rows, [[7]])
    assert stale.query("SELECT 1") is Err(.Closed {..})
  }
}

test test_sqlite_write_lock_timeout_and_recovery { |ctx|
  let dir = test.temp_dir(ctx)?
  let file = fp"{dir}/state.sqlite"
  with first = sqlite.open(file)? {
    let _ = first.execute("CREATE TABLE item (value INTEGER)")?
    with second = sqlite.open(file, busy_timeout: 0ms)? {
      first.begin(mode: .Immediate)
      assert second.begin(mode: .Immediate) is Err(.Busy {..})
      first.rollback()
      second.begin(mode: .Immediate)
      let _ = second.execute("INSERT INTO item VALUES (9)")?
      second.commit()
      assert sqlite_rows(first.query("SELECT value FROM item")?.rows, [[9]])
    }
  }
}

test test_sqlite_caught_error_does_not_abort_transaction {
  with db = sqlite.memory()? {
    let _ = db.execute("CREATE TABLE item (value INTEGER UNIQUE)")?
    db.begin()
    let _ = db.execute("INSERT INTO item VALUES (1)")?
    assert db.execute("INSERT INTO item VALUES (1)") is Err(.Constraint {..})
    assert db.in_transaction()?
    let _ = db.execute("INSERT INTO item VALUES (2)")?
    db.commit()
    assert sqlite_rows(db.query("SELECT value FROM item ORDER BY value")?.rows, [[1], [2]])
  }
}

proc sqlite_early_return(file: Path) [fs, error] -> Result[Int] {
  with db = sqlite.open(file)? {
    db.begin()
    let _ = db.execute("INSERT INTO item VALUES (8)")?
    return 8
  }
}

test test_sqlite_early_return_rolls_back { |ctx|
  let dir = test.temp_dir(ctx)?
  let file = fp"{dir}/state.sqlite"
  with db = sqlite.open(file)? {
    let _ = db.execute("CREATE TABLE item (value INTEGER)")?
  }
  assert sqlite_early_return(file)? == 8
  with db = sqlite.open(file)? {
    assert db.query("SELECT value FROM item")?.rows == []
  }
}

test test_sqlite_result_limit_and_deadline {
  with db = sqlite.memory()? {
    assert db.query("SELECT zeroblob(16777217)") is Err(.Limit {..})
    let interrupted = within 50ms {
      db.query("WITH RECURSIVE n(x) AS (VALUES(0) UNION ALL SELECT x + 1 FROM n WHERE x < 1000000000) SELECT sum(x) FROM n")?
    }
    assert interrupted is Err(_)
    assert sqlite_rows(db.query("SELECT 1")?.rows, [[1]])
  }
}

test test_sqlite_effects_and_argument_checking { |ctx|
  let memory = test.run_script(ctx, "pure probe() { let _ = sqlite.memory() }\n")?
  assert ! memory.success
  let method = test.run_script(ctx, "proc probe(db: SqliteDb) [error] { let _ = db.query(\"SELECT 1\") }\n")?
  assert ! method.success
  assert "requires the `fs` effect" in method.stderr
  let invalid = test.run_script(ctx, "proc probe(db: SqliteDb) [fs, error] { let _ = db.execute(\"SELECT ?\", [{value: 1}]) }\n")?
  assert ! invalid.success
}

test test_sqlite_scalar_boundaries_and_embedded_nul {
  with db = sqlite.memory()? {
    let cells = db.query("SELECT ?1, ?2, ?3, ?4, ?5", [-9223372036854775807 - 1, 9223372036854775807, 1.25, "雪\0text", b"\0\xff"])?
    assert cells.rows.len() == 1
    assert cells.rows[0][0] == -9223372036854775807 - 1
    assert cells.rows[0][1] == 9223372036854775807
    assert cells.rows[0][2] == 1.25
    assert cells.rows[0][3] == "雪\0text"
    assert cells.rows[0][4] == b"\0\xff"
    assert db.query("SELECT ?3", [1, 2, 3])?.rows[0][0] == 3
  }
}

proc sqlite_foreign() [fs, error] -> Result[SqliteDb] {
  let databases = [1, 2] |> par-map(jobs: 2) { |_| sqlite.memory()? }
  databases[0]
}

test test_sqlite_rejects_foreign_evaluator_handle {
  let foreign = sqlite_foreign()?
  with local = sqlite.memory()? {
    assert foreign.query("SELECT 1") is Err(.Closed {..})
    assert local.query("SELECT 1")?.rows[0][0] == 1
  }
}

test test_sqlite_file_paths_follow_scoped_working_directory { |ctx|
  let dir = test.temp_dir(ctx)?
  cd (dir) {
    with db = sqlite.open(p"relative.sqlite")? {
      let _ = db.execute("CREATE TABLE item (value INTEGER)")?
    }
    if system.uname()?.sysname == "Linux" {
      let raw = b"db-\xff.sqlite" as Path
      with db = sqlite.open(raw)? {
        let _ = db.execute("CREATE TABLE marker (value INTEGER)")?
      }
      with db = sqlite.open(raw, mode: .ReadWrite)? {
        assert db.query("SELECT value FROM marker")?.rows == []
      }
    }
  }
  assert fp"{dir}/relative.sqlite".exists()?
  with db = sqlite.open(fp"{dir}/relative.sqlite", mode: .ReadWrite)? {
    assert db.query("SELECT value FROM item")?.rows == []
  }
}

test test_sqlite_trace_names_operation_without_bound_values { |ctx|
  let trace = test.run_xsht_trace(ctx, """
let db = sqlite.memory()?
let _ = db.query("SELECT ?", ["sqlite-secret-972"])?
db.close()?
""", ["--raw", "--trace-format", "jsonl"])?
  assert trace.success, trace.stderr
  assert "SqliteDb.query" in trace.stderr
  assert "sqlite-secret-972" not in trace.stderr
}

proc sqlite_fails_after_write(file: Path) [fs, error] {
  with db = sqlite.open(file)? {
    db.begin()
    let _ = db.execute("INSERT INTO item VALUES (3)")?
    let _ = db.execute("INSERT INTO missing VALUES (1)")?
  }
}

test test_sqlite_propagated_error_rolls_back { |ctx|
  let dir = test.temp_dir(ctx)?
  let file = fp"{dir}/state.sqlite"
  with db = sqlite.open(file)? {
    let _ = db.execute("CREATE TABLE item (value INTEGER)")?
  }
  assert sqlite_fails_after_write(file) is Err(_)
  with db = sqlite.open(file)? {
    assert db.query("SELECT value FROM item")?.rows == []
  }
}

test test_sqlite_repeated_close_releases_connections {
  for _ in range(512) {
    with db = sqlite.memory()? {
      assert db.query("SELECT 1")?.rows[0][0] == 1
      db.close()
    }
  }
}

test test_sqlite_cleanup_failure_preserves_primary_error { |ctx|
  let failed = test.expect(ctx, """
proc foreign() [fs, error] -> Result[SqliteDb] {
  let handles = [1, 2] |> par-map(jobs: 2) { |_| sqlite.memory()? }
  handles[0]
}
proc body_fails(db: SqliteDb) [fs, error] {
  with held = db {
    fail "body failed first"
  }
}
body_fails(foreign()?)
""", status: 3, stderr: ["body failed first", "cleanup error", "database handle is closed or belongs to another evaluator"])?
  assert failed.stdout == ""
}

test test_sqlite_database_cannot_be_built_from_a_record { |ctx|
  let forged = test.run_script(ctx, "proc probe() [fs, error] { let db: SqliteDb = {id: 1}\n  let _ = db.query(\"SELECT 1\") }\n")?
  assert ! forged.success
  assert "`SqliteDb` is an opaque runtime capability" in forged.stderr
  assert forged.stderr.split("err[").len() == 2, forged.stderr
}

enum SqliteTaskState: Str { Open = "open", Done = "done" }
type SqliteTask = {id: Str, state: SqliteTaskState, ended: Int?}

proc sqlite_version(db: SqliteDb) -> Result[Int] {
  db.query("PRAGMA user_version")?.rows[0][0].require()
}

test test_sqlite_rows_become_typed_records {
  with db = sqlite.memory()? {
    sqlite.migrate(db, SQLITE_STEPS)
    let tasks = sqlite.rows(db, "SELECT ended, state, id FROM task ORDER BY id")?.require(List[SqliteTask])?
    assert tasks == [SqliteTask("a", Open, null), SqliteTask("b", Done, 5)]
    assert sqlite.rows(db, "SELECT id FROM task WHERE id = ?", ["b"])?.len() == 1
    assert sqlite.rows(db, "SELECT id FROM task WHERE id = ?", ["none"])?.is_empty()
    let _ = db.execute("UPDATE task SET state = 'bogus' WHERE id = 'b'")?
    assert sqlite.rows(db, "SELECT * FROM task")?.require(List[SqliteTask]) is Err(_)
    assert sqlite.rows(db, "SELECT nope FROM task") is Err(.Engine {..})
  }
}

test test_sqlite_rows_refuses_two_columns_with_one_name {
  with db = sqlite.memory()? {
    if let Err(.InvalidArgument {message, operation, ..}) = sqlite.rows(db, "SELECT 1 AS id, 2 AS other, 3 AS id WHERE 0") {
      assert "\"id\"" in message
      assert operation == "rows"
    } else {
      test.fail("expected SqliteError.InvalidArgument for a repeated column")
    }
  }
}

test test_sqlite_migrate_applies_only_the_missing_steps { |ctx|
  let file = test.temp_dir(ctx)? / "state.sqlite"
  with db = sqlite.open(file)? {
    sqlite.migrate(db, SQLITE_STEPS[..1])
    assert sqlite_version(db)? == 1
    sqlite.migrate(db, SQLITE_STEPS)
    assert sqlite_version(db)? == 2
    assert ! db.in_transaction()?
    assert db.query("SELECT id FROM task")?.rows.len() == 2
  }
}

test test_sqlite_migrate_only_reads_a_current_database { |ctx|
  let file = test.temp_dir(ctx)? / "state.sqlite"
  with db = sqlite.open(file)? { sqlite.migrate(db, SQLITE_STEPS) }
  with writer = sqlite.open(file)? {
    writer.begin(mode: .Immediate)
    with db = sqlite.open(file, busy_timeout: 0ms)? {
      sqlite.migrate(db, SQLITE_STEPS)
      assert sqlite.migrate(db, [@SQLITE_STEPS, ["CREATE TABLE later (id)"]]) is Err(.Busy {..})
      assert ! db.in_transaction()?
    }
  }
  with db = sqlite.open(file, mode: .ReadOnly)? { sqlite.migrate(db, SQLITE_STEPS) }
}

test test_sqlite_migrate_refuses_a_newer_database {
  with db = sqlite.memory()? {
    sqlite.migrate(db, SQLITE_STEPS)
    if let Err(.Newer {message, operation, ..}) = sqlite.migrate(db, SQLITE_STEPS[..1]) {
      assert "version 2" in message
      assert operation == "migrate"
    } else {
      test.fail("expected SqliteError.Newer")
    }
    assert sqlite_version(db)? == 2
    let _ = db.execute("PRAGMA user_version = -1")?
    assert sqlite.migrate(db, SQLITE_STEPS) is Err(.InvalidData {..})
  }
}

test test_sqlite_failed_migration_changes_nothing {
  with db = sqlite.memory()? {
    sqlite.migrate(db, SQLITE_STEPS[..1])
    let broken = [@SQLITE_STEPS, ["CREATE TABLE extra (id)", "INSERT INTO missing VALUES (1)"]]
    if let Err(.Engine {message, ..}) = sqlite.migrate(db, broken) {
      assert "no such table: missing" in message
    } else {
      test.fail("expected SqliteError.Engine")
    }
    assert ! db.in_transaction()?
    assert sqlite_version(db)? == 1
    assert db.query("SELECT name FROM sqlite_schema WHERE type = 'table'")?.rows.len() == 1
  }
}

test test_sqlite_migrate_joins_the_transaction_of_its_caller {
  with db = sqlite.memory()? {
    db.begin(mode: .Immediate)
    sqlite.migrate(db, SQLITE_STEPS)
    assert db.in_transaction()?
    assert sqlite_version(db)? == 2
    db.rollback()
    assert sqlite_version(db)? == 0
  }
}

# Starts a program that migrates FILE and waits until it is about to.
proc sqlite_upgrader(ctx: TestContext, dir: Path, name: Str, steps: List[List[Str]]) [fs, process, time, error] -> Result[ProcessHandle] {
  let script = dir / f"{name}.xsh"
  script.write(r"""proc main(...args: List[Str]) {
  with db = sqlite.open(Path(args[0]))? {
    let steps = json.decode(args[2])?.require(List[List[Str]])?
    Path(args[1]).write("")
    sqlite.migrate(db, steps)?
  }?
}
""")
  let ready = dir / f"{name}.ready"
  let program = ctx.xsh_bin
  let file = dir / "state.sqlite"
  let encoded = json.encode(steps)?
  let child = spawn run $program $script -- $file $ready $encoded ?
  while !ready.exists() { time.sleep(5ms) }
  Ok(child)
}

test test_sqlite_two_processes_can_upgrade_at_once { |ctx|
  let dir = test.temp_dir(ctx)?
  with db = sqlite.open(dir / "state.sqlite")? {
    db.begin(mode: .Immediate)
    let first = sqlite_upgrader(ctx, dir, "first", SQLITE_STEPS)?
    let second = sqlite_upgrader(ctx, dir, "second", SQLITE_STEPS)?
    # Long enough for both to read the old version and wait for the lock.
    time.sleep(300ms)
    db.rollback()
    let one = wait first?
    let two = wait second?
    assert one.ok and two.ok
    assert sqlite_version(db)? == 2
    assert db.query("SELECT id FROM task")?.rows.len() == 2
  }
}

test test_sqlite_killed_upgrade_leaves_the_old_version { |ctx|
  let dir = test.temp_dir(ctx)?
  with db = sqlite.open(dir / "state.sqlite", busy_timeout: 0ms)? {
    sqlite.migrate(db, SQLITE_STEPS[..1])
    let endless = "INSERT INTO task WITH RECURSIVE n(x) AS (VALUES (0) UNION ALL SELECT x + 1 FROM n) SELECT 'x', 'open', x FROM n WHERE x < 0"
    let child = sqlite_upgrader(ctx, dir, "killed", [@SQLITE_STEPS, [endless]])?
    while db.begin(mode: .Immediate) is Ok(_) {
      db.rollback()
      time.sleep(5ms)
    }
    child.cancel(signal: "KILL")
    assert sqlite_version(db)? == 1
    sqlite.migrate(db, SQLITE_STEPS)
    assert db.query("SELECT id FROM task")?.rows.len() == 2
  }
}

test test_sqlite_check_reports_every_bad_statement {
  assert sqlite.check(SQLITE_STEPS, [
    {sql: "SELECT id, ended FROM task WHERE id = ?", params: 1},
    {sql: "DELETE FROM task", params: 0},
    {sql: "INSERT INTO task (id, state) VALUES (?, ?)", params: 2},
  ])? == []
  let problems = sqlite.check(SQLITE_STEPS, [
    {sql: "SELECT idd FROM task", params: 0},
    {sql: "SELECT id FROM task", params: 0},
    {sql: "DELETE FROM tasks", params: 0},
    {sql: "UPDATE task SET ended = ? WHERE id = ?", params: 1},
    {sql: "SELEC 1", params: 0},
  ])?
  let expected = ["no such column: idd", "no such table: tasks", "parameter count", "syntax error"]
  assert problems.len() == expected.len()
  for i in range(expected.len()) { assert expected[i] in problems[i] }
  assert "UPDATE task SET ended = ? WHERE id = ?" in problems[2]
  assert sqlite.check([["CREATE TABL task (id)"]], []) is Err(.Engine {..})
}

test test_sqlite_library_calls_need_the_fs_effect { |ctx|
  for call in ["sqlite.rows(db, \"SELECT 1\")", "sqlite.migrate(db, [])", "sqlite.check([], [])"] {
    let refused = test.run_script(ctx, "proc probe(db: SqliteDb) [error] { let _ = " + call + " }\n")?
    assert ! refused.success
    assert "requires the `fs` effect" in refused.stderr
  }
}
