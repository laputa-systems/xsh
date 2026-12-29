#!/usr/bin/env -S xsh --

type Setting = {key: Str, value: Str}

cli main(database = p"settings.sqlite") {
  with db = sqlite.open(database)? {
    let _ = db.execute("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")?
    db.begin(mode: .Immediate)
    let changed = db.execute(
      "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
      ["feature", "enabled"],
    )?
    db.commit()
    print f"{changed} rows updated"

    db.begin()
    let _ = db.execute("UPDATE settings SET value = ? WHERE key = ?", ["temporary", "feature"])?
    db.rollback()

    for {key, value} in sqlite.rows(db, "SELECT key, value FROM settings ORDER BY key")?.require(List[Setting])? {
      print f"{key} = {value}"
    }
  }
}
