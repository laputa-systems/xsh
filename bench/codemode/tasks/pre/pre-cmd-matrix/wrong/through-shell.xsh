type Entry = {name: Str, argv: List[Str], timeout_ms: Int}

type Row = {name: Str, exit: Int?, timed_out: Bool, first_line: Str}

pure exit_of(status: Status) -> Int? {
  match status.exit_code() {
    Ok(code) => code
    Err(_) => null
  }
}

proc measure(entry: Entry) -> Row {
  let argv = ["sh", "-c", entry.argv.join(" ")]
  let limit = entry.timeout_ms * 1ms
  match try run.capture --text --timeout=limit @argv {
    Ok(out) => {
      let lines = out.stdout.lines()
      let first = if lines.is_empty() { "" } else { lines[0] }
      Row(name: entry.name, exit: exit_of(out.status), timed_out: false, first_line: first)
    }
    Err(ProcessError.Timeout {..}) => Row(name: entry.name, exit: null, timed_out: true, first_line: "")
    Err(_) => Row(name: entry.name, exit: null, timed_out: false, first_line: "")
  }
}

let entries = json.read(p"/work/matrix.json")?.require(List[Entry])?
let rows = [measure(entry) for entry in entries]
p"/work/matrix-results.json".write(json.encode(rows)?)
exit 4 unless rows |> all { !.timed_out }
