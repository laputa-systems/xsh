type Row = {file: Str, exit: Int?}

proc run_one(file: Path, name: Str) -> Row {
  match try run.capture --text @args $file {
    Ok(out) => {
      let code = if let Ok(n) = out.status.exit_code() { n } else { null }
      Row(file: name, exit: code)
    }
    Err(_) => Row(file: name, exit: null)
  }
}

if args.is_empty() {
  eprint "usage: batch PROGRAM [ARGUMENT]..."
  exit 2
}

let files = fs.children(p"/work/in")?
  |> where { .kind == "file" }
  |> sort-by .name
  |> collect()

let rows = files |> par-map(jobs: 16) { |entry| run_one(entry.path, entry.name) }

for row in rows {
  print (json.encode(row)?)
}

exit 4 unless rows |> all { .exit == 0 }
