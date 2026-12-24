type Task = {id: Str, ended: Int?}
const STEPS = [["CREATE TABLE task (id TEXT NOT NULL)"], ["ALTER TABLE task ADD COLUMN ended INTEGER"]]

with db = sqlite.memory()? {
  sqlite.migrate(db, STEPS)
  let _ = db.execute("INSERT INTO task (id) VALUES (?)", ["write"])?
  let tasks = sqlite.rows(db, "SELECT id, ended FROM task")?.require(List[Task])?
  assert tasks == [Task("write", null)]
}
assert sqlite.check(STEPS, [{sql: "SELECT id FROM task WHERE ended > ?", params: 1}])? == []
