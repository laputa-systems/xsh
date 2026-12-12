##! Records the host trace corpus that `lake exe host-trace-corpus` checks.
##!
##! Each case is `cases/<set>/<name>.xsh`, whose first line is
##! `# host-trace {"section": "...", "model": {...}}`. The recorder copies the
##! case into an empty directory, runs `xsh <name>.xsh` there for its exit
##! status, stdout and stderr, and runs `xsht trace --raw --trace-format jsonl`
##! on it for the host events. It writes one JSON line per case, in name order,
##! to `<set>.jsonl` next to this script.
##!
##! A recorded line holds `case`, `section`, `model`, `exit`, `stdout` and
##! `stderr` (hex), `diagnostics` (the codes of the `err[...]` and `warn[...]`
##! lines of stderr) and `events`. An event is its `kind` and the fields of its
##! payload, normalized: bytes are hex, an `error` is its kind, a signal is its
##! name (`signal`), and pids, event ids, timings and spans are dropped, as are
##! the evaluator's own events (calls, procedures, coverage). The case's
##! directory reads as `<case>` and the `xsh` executable as `xsh`, in events and
##! output alike.
##!
##! `--check` records again and fails when any `<set>.jsonl` differs.
##! `docs/TESTING.md` (Host trace corpus) says how to run it.

type Options = {check: Bool, xsh: Str, xsht: Str}

# The evaluator's own events, which say nothing about the host boundary.
const INTERNAL_KINDS = [
  "script.enter",
  "script.exit",
  "proc.enter",
  "proc.exit",
  "pure.enter",
  "pure.exit",
  "core.call",
  "core.result",
  "module.call",
  "module.result",
  "method.call",
  "method.result",
  "result.propagate",
  "coverage.statement",
  "coverage.branch",
]

# Payload fields that differ between runs of the same case.
const VOLATILE_FIELDS = ["type", "pid"]

const CASE_PLACEHOLDER = "<case>"
const HEADER = "# host-trace "
const HEX_DIGITS = "0123456789abcdef"

pure hex(data: Bytes) -> Str {
  let digits: List[Str] = collect {
    for index in range(data.len()) {
      let byte = data.byte_at(index) ?? 0
      yield HEX_DIGITS.byte_slice(byte / 16, 1) + HEX_DIGITS.byte_slice(byte % 16, 1)
    }
  }
  digits.join("")
}

# Hex text with each machine-specific spelling replaced by its placeholder.
type Replacement = {from: Str, to: Str}

pure replaced(text: Str, replacements: List[Replacement]) -> Str {
  var result = text
  for replacement in replacements {
    result = result.replace(replacement.from, with: replacement.to)
  }

  result
}

# A trace value in the shape `scripts/HostTrace/Decode.lean` reads.
pure normalized(value: Any, replacements: List[Replacement]) -> Result[Any] {
  match value {
    entries is Map[Any] => {
      let keys = entries.keys()
      if "hex" in keys and "display" in keys and keys.len() == 2 {
        return Ok(replaced(entries.get("hex")?.require()?, replacements))
      }

      var result: Map[Any] = {}
      for key in keys {
        continue when key in VOLATILE_FIELDS
        let field = entries.get(key)?
        if key == "error" {
          if let details is Map[Any] = field {
            result = result.set("error", details.get("kind")?)
            continue
          }
        }

        let name = if key == "signal_name" { "signal" } else { key }
        result = result.set(name, normalized(field, replacements)?)
      }

      Ok(result)
    }
    items is List[Any] => {
      let result = [normalized(item, replacements)? for item in items]
      Ok(result)
    }
    else => Ok(value)
  }
}

# The host events of one `xsht trace --raw --trace-format jsonl` file.
proc events(trace: Path, replacements: List[Replacement]) [fs, error] -> Result[List[Any]] {
  guard trace.exists() else { return Ok([]) }
  let result: List[Any] = collect {
    for line in trace.lines()? {
      continue when line.trim() == ""
      let event = json.decode(line)?.require(Map[Any])?
      let kind = event.get("kind")?.require(Str)?
      continue when kind in INTERNAL_KINDS
      var fields: Map[Any] = {kind: kind}
      let payload = normalized(event.get("payload")?, replacements)?.require(Map[Any])?
      for key in payload.keys() {
        fields = fields.set(key, payload.get(key)?)
      }

      yield fields
    }
  }
  Ok(result)
}

# The diagnostic codes of `err[code]` and `warn[code]` lines, in order.
pure diagnostics(stderr: Bytes) -> List[Str] {
  let text = if let Ok(text) = stderr.utf8() { text } else { "" }
  let codes: List[Str] = collect {
    for line in text.lines() {
      for prefix in ["err[", "warn["] {
        if line.starts_with(prefix) {
          let rest = line.byte_slice(prefix.byte_len(), line.byte_len() - prefix.byte_len())
          yield rest.split("]")[0]
        }
      }
    }
  }
  codes
}

type Header = {section: Str, model: Any}

proc header(case_path: Path) [fs, error] -> Result[Header] {
  let first = case_path.read_lines()?[0]
  guard first.starts_with(HEADER) else {
    fail f"{case_path}: the first line must start with `{HEADER}`"
  }
  let data = json.decode(first.byte_slice(HEADER.byte_len(), first.byte_len() - HEADER.byte_len()))?
  let fields = data.require(Map[Any])?
  Ok({section: fields.get("section")?.require()?, model: fields.get("model")?})
}

# One recorded line for the case `set_name/<name>`.
proc record(options: Options, set_name: Str, case_path: Path) [fs, process, env, error] -> Result[Str] {
  let name = case_path.name()
  let stem = name.byte_slice(0, name.byte_len() - ".xsh".byte_len())
  let {section, model} = header(case_path)?
  let xsh = process.which(options.xsh)?.resolve()?
  let xsht = process.which(options.xsht)?.resolve()?
  var line = ""
  tempdir scratch {
    let directory = fp"{scratch}/case"
    directory.mkdir()
    let resolved = directory.resolve()?
    let replacements: List[Replacement] = [
      {from: hex(resolved.bytes()), to: hex(bytes.from_text(CASE_PLACEHOLDER))},
      {from: hex(directory.bytes()), to: hex(bytes.from_text(CASE_PLACEHOLDER))},
      {from: hex(xsh.bytes()), to: hex(bytes.from_text("xsh"))},
    ]
    fp"{directory}/{name}".write(case_path.read_bytes()?)
    let trace = fp"{scratch}/events.jsonl"
    cd (directory) {
      let output = run.capture --bytes --timeout=60s $xsh $name
      run.capture --bytes --timeout=60s $xsht trace --raw --trace-format jsonl --trace-file $trace $name
      let fields: Map[Any] = {
        case: f"{set_name}/{stem}",
        section: section,
        model: model,
        exit: output.status.shell_code()?,
        stdout: replaced(hex(output.stdout), replacements),
        stderr: replaced(hex(output.stderr), replacements),
        diagnostics: diagnostics(output.stderr),
        events: events(trace, replacements)?,
      }
      line = json.encode(fields)?
    }
  }
  Ok(line)
}

proc execute(options: Options) [fs, process, env, error, io] -> Result[Int] {
  let corpus = process.script_path()?.resolve()?.parent()
  var differ = 0
  var total = 0
  let sets = fs.children(fp"{corpus}/cases", ordered: true)? |> where .kind == "dir" |> map .name |> collect()
  for set_name in sets {
    let cases = fp"{corpus}/cases/{set_name}".glob("*.xsh")?
    let lines = [record(options, set_name, case_path)? for case_path in cases]
    total += lines.len()
    let text = lines.join("\n") + "\n"
    let target = fp"{corpus}/{set_name}.jsonl"
    if options.check {
      let before = if target.exists() { target.read_text()? } else { "" }
      if before != text {
        let old_lines = before.lines()
        for line in lines {
          if ! (line in old_lines) {
            let case_name = json.decode(line)?.require(Map[Any])?.get("case")?.require(Str)?
            eprint f"{set_name}.jsonl: {case_name} differs"
          }
        }

        if old_lines.len() != lines.len() {
          eprint f"{set_name}.jsonl: {old_lines.len()} recorded cases, {lines.len()} now"
        }

        differ += 1
      }
    } else {
      target.write(text)
    }
  }

  if options.check {
    print f"{total} cases in {sets.len()} sets; {differ} sets differ"
  } else {
    print f"recorded {total} cases in {sets.len()} sets"
  }

  Ok(if differ == 0 { 0 } else { 1 })
}

proc main(...argv: List[Str]) [fs, process, env, error, io] {
  let options: Options = cli.parse(
    argv,
    {
      check: {form: "--check", default: false},
      xsh: {form: "--xsh PATH", default: "xsh"},
      xsht: {form: "--xsht PATH", default: "xsht"},
    },
  )?
  match execute(options) {
    Ok(status) => exit status
    Err(error) => {
      eprint $error.message
      exit 2
    }
  }
}
