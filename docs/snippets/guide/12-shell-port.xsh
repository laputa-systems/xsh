proc pack(source: Path, target: Path) -> Result[Int] {
  let logs = source.glob("*.log")?
  return 0 when logs.is_empty()

  let staged = fp"{target}.partial"
  defer { staged.remove() }
  run tar -cf - -C $source @([log.name() for log in logs]) | run gzip -c > $staged
  staged.rename(to: target, overwrite: true)
  logs.len()
}

tempdir dir {
  fp"{dir}/web 1.log".write("GET /\n")
  fp"{dir}/db.log".write("SELECT 1\n")
  let target = fp"{dir}/logs.tar.gz"
  let count = pack(dir, target)?
  let names = run.text tar -tzf $target |> lines() |> sort()
  print f"{count} archived: {names.join(", ")}"

  let found = run.status grep -q ERROR fp"{dir}/db.log"
  exit 2 when found.exit_code()? > 1
  print f"errors: {found.ok}"
}
