##! Embedded part of the public `sqlite` module: rows by column name, numbered
##! migrations and the statement check.
#
# Internal implementation module. The public contract lives in the standard API
# registry. Connections, statements and transactions are native.

type Statement = {sql: Str, params: Int}

## Run a query and return each row as a map from column name to cell.
export proc rows(db: SqliteDb, sql: Str, params: List[Union[Int, Float, Str, Bytes, Bool]?] = []) -> Result[List[Map[Any]], SqliteError] {
  let table = db.query(sql, params)?
  let columns = table.columns
  for i in range(columns.len()) {
    if columns[i] in columns[..i] {
      let message = f"sqlite.rows: two result columns are named \"{columns[i]}\"; rename one with AS"
      fail .InvalidArgument(message:, operation: "rows", code: null, extended_code: null)
    }
  }
  Ok([{[columns[i]]: row[i] for i in range(columns.len())} for row in table.rows])
}

proc version_of(db: SqliteDb, steps: List[List[Str]]) -> Result[Int, SqliteError] {
  let cell: Any = db.query("PRAGMA user_version")?.rows[0][0]
  let version = if cell is Int { cell } else { -1 }
  if version < 0 {
    fail .InvalidData(message: "sqlite.migrate: user_version is negative", operation: "migrate", code: null, extended_code: null)
  }
  if version > steps.len() {
    let message = f"sqlite.migrate: the database has version {version}, but only {steps.len()} steps are known"
    fail .Newer(message:, operation: "migrate", code: null, extended_code: null)
  }
  Ok(version)
}

proc apply(db: SqliteDb, steps: List[List[Str]]) -> Result[Unit, SqliteError] {
  let version = version_of(db, steps)?
  return when version == steps.len()
  for step in steps[version..] {
    for statement in step { let _ = db.execute(statement)? }
  }
  let _ = db.execute(f"PRAGMA user_version = {steps.len()}")?
}

## Apply the steps that the database does not have yet.
export proc migrate(db: SqliteDb, steps: List[List[Str]]) -> Result[Unit, SqliteError] {
  return when version_of(db, steps)? == steps.len()
  return apply(db, steps) when db.in_transaction()
  db.begin(mode: .Immediate)
  # A failed statement can end the transaction by itself.
  defer { if db.in_transaction() { db.rollback() } }
  # Another process may have upgraded while this one waited, so apply reads the version again.
  apply(db, steps)
  db.commit()
}

## Compile statements against the migrated schema and return what is wrong with them.
export proc check(steps: List[List[Str]], statements: List[Statement]) -> Result[List[Str], SqliteError] {
  let db = sqlite.memory()?
  defer db.close()
  migrate(db, steps)
  Ok(collect {
    for statement in statements {
      let unset: List[Union[Int, Float, Str, Bytes, Bool]?] = [null for _ in range(statement.params)]
      if let Err(failure) = db.query(f"EXPLAIN {statement.sql}", unset) {
        yield f"{failure.message}: {statement.sql}"
      }
    }
  })
}
