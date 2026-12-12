##! Checks the GitHub workflows: each file decodes as YAML, has a name, a
##! trigger and jobs, and each job has `runs-on` and steps that run or use
##! something. Each run script may name only dev commands that `dev/main.xsh`
##! lists in its help, Makefile targets that exist, and scripts and unittest
##! modules that exist, so that a rename cannot leave a workflow calling
##! nothing.
##!
##!     xsh dev/check_workflows.xsh -- [--root DIR]

use yaml

const WORKFLOWS = ".github/workflows"
const HELP_LINE = rx"^\s+(\S+)(?: ([a-z][a-z|-]*))?(?: |$)"
const MAKE_TARGET = rx"(?m)^([A-Za-z0-9_.-]+)[ \t]*:([^=]|$)"
# A command word counts only where a shell command can start.
const COMMAND_STARTS = ["&&", "||", ";", "|", "then", "do"]

type Options = {root: Str}

## A help line under `commands:` in `dev/main.xsh` that names no command.
export error WorkflowCheckError = HelpLine(line: Str)

## A dev command and the actions its help line lists; null actions accept any
## action.
export type DevCommand = {name: Str, actions: List[Str]?}

## The dev commands listed under `commands:` in the help text of `dev/main.xsh`.
export proc dev_commands(main: Str) [error] -> Result[List[DevCommand], Error] {
  var commands: List[DevCommand] = []
  var inside = false
  for line in main.lines() {
    if line.trim() == "commands:" {
      inside = true
      continue
    }

    continue when ! inside
    break when line.trim() == ""
    let found = HELP_LINE.captures(line)
    return Err(WorkflowCheckError.HelpLine(line:)) when found.is_empty()
    let actions: List[Str]? = if found[2] == "" { null } else { found[2].split("|") }
    commands += [DevCommand(name: found[1], actions:)]
  }

  Ok(commands)
}

## The targets a Makefile defines; `NAME :=` assignments are not targets.
export pure make_targets(makefile: Str) -> List[Str] {
  [MAKE_TARGET.captures(found.text)[1] for found in MAKE_TARGET.find(makefile)]
}

## Splits one shell line into words like POSIX `sh` does for quotes and
## backslashes, without expansion. Operators stay inside words unless spaces
## separate them. Returns null for an unterminated quote.
export pure shell_words(line: Str) -> List[Str]? {
  var word = ""
  var started = false
  var quote = ""
  var escaped = false
  let words: List[Str] = collect {
    for ch in line {
      if escaped {
        word += ch
        escaped = false
      } else if quote == "'" {
        if ch == "'" { quote = "" } else { word += ch }
      } else if quote == "\"" {
        if ch == "\"" {
          quote = ""
        } else if ch == "\\" {
          escaped = true
        } else {
          word += ch
        }
      } else if ch == "'" or ch == "\"" {
        quote = ch
        started = true
      } else if ch == "\\" {
        escaped = true
        started = true
      } else if ch == " " or ch == "\t" {
        yield word when started
        word = ""
        started = false
      } else {
        word += ch
        started = true
      }
    }

    return null when quote != "" or escaped
    yield word when started
  }
  words
}

# The lines a run script executes: continuations joined, blanks and comments dropped.
pure logical_lines(script: Str) -> List[Str] {
  [line.trim() for line in script.replace("\\\n", with: " ").lines()
    |> where ! .trim().is_empty() and ! .trim().starts_with("#")]
}

pure tail(words: List[Str], from: Int) -> List[Str] {
  if from >= words.len() { [] } else { words[from..] }
}

proc is_file(file: Path) [fs, error] -> Result[Bool, Error] {
  Ok(file.exists()? and file.is_file()?)
}

# Problems with the target of a `python3` command: a script that does not exist,
# or a unittest module or discovery pattern that finds nothing.
proc python_problems(root: Path, label: Str, words: List[Str]) [fs, error] -> Result[List[Str], Error] {
  let args = [word for word in words |> where . != "-B"]
  if ! args.is_empty() and args[0] == "-m" and args.len() > 1 {
    return Ok([]) when args[1] != "unittest"
    let rest = tail(args, 2)
    if ! rest.is_empty() and rest[0] == "discover" {
      var start = "."
      var pattern = "test*.py"
      for index in range(rest.len() - 1) {
        if rest[index] == "-s" { start = rest[index + 1] }
        if rest[index] == "-p" { pattern = rest[index + 1] }
      }

      let base = if start == "." { root } else { fp"{root}/{start}" }
      return Ok(
        if base.glob(pattern)?.is_empty() {
          [f"{label}: unittest discovery {start}/{pattern} finds no file"]
        } else {
          []
        },
      )
    }

    let missing: List[Str] = collect {
      for name in rest {
        continue when name.starts_with("-") or "$" in name
        var parts = name.split(".")
        var found = false
        while ! parts.is_empty() and ! found {
          let stem = parts.join("/")
          found = is_file(fp"{root}/{stem}.py")? or (parts.len() == name.split(".").len() and is_file(
            fp"{root}/{stem}/__init__.py",
          )?)
          parts = parts[..parts.len() - 1] when ! found
        }

        yield f"{label}: unittest module {name} does not exist" when ! found
      }
    }
    return Ok(missing)
  }

  if ! args.is_empty() and ! args[0].starts_with("-") and "$" not in args[0] and ! is_file(fp"{root}/{args[0]}") {
    return Ok([f"{label}: script {args[0]} does not exist"])
  }

  Ok([])
}

## The problems in one run script: dev commands, Makefile targets, scripts and
## unittest modules that do not exist.
export proc command_problems(
  root: Path,
  label: Str,
  script: Str,
  dev: List[DevCommand],
  targets: List[Str],
) [fs, error] -> Result[List[Str], Error] {
  let found: List[Str] = collect {
    for line in logical_lines(script) {
      guard let words = shell_words(line) else { continue }
      for index in range(words.len()) {
        let word = words[index]
        let rest = tail(words, index + 1)
        let starts = index == 0 or words[index - 1] in COMMAND_STARTS
        if word == "cargo" and ! rest.is_empty() and rest[0] == "dev" {
          let name = if rest.len() > 1 { rest[1] } else { "" }
          let action: Str? = if rest.len() > 2 and ! rest[2].starts_with("-") { rest[2] } else { null }
          let matching = [command for command in dev |> where .name == name]
          if matching.is_empty() {
            yield f"{label}: `cargo dev {name}` is not a dev command"
          } else if action != null and action not in (matching[0].actions ?? [action]) {
            yield f"{label}: `cargo dev {name} {action}` is not a dev command"
          }
        } else if word == "make" and starts {
          for name in rest {
            continue when name.starts_with("-") or "=" in name
            yield f"{label}: `make {name}` names no Makefile target" when name not in targets
          }
        } else if (word == "python3" or word == "python") and starts {
          yield @python_problems(root, label, rest)?
        } else if (word == "sh" or word == "bash") and starts and ! rest.is_empty() and ! rest[0].starts_with("-") {
          if "$" not in rest[0] and ! is_file(fp"{root}/{rest[0]}") {
            yield f"{label}: script {rest[0]} does not exist"
          }
        }
      }
    }
  }
  Ok(found)
}

# Whether a decoded mapping holds a non-null value under `key`.
pure has(fields: Map[Any], key: Str) -> Bool {
  (fields.get(key) ?? null) != null
}

## The problems in the workflows below `root`, one line each, in file order.
export proc problems(root: Path) [fs, error] -> Result[List[Str], Error] {
  let files = fp"{root}/{WORKFLOWS}".glob("*.yml")?
  return Ok([f"{WORKFLOWS}: no workflow file"]) when files.is_empty()
  let dev = dev_commands(fp"{root}/dev/main.xsh".read_text()?)?
  let makefile = fp"{root}/Makefile"
  let targets = if makefile.exists() { make_targets(makefile.read_text()?) } else { [] }
  var found = []
  for file in files {
    let label = f"{WORKFLOWS}/{file.name()}"
    let decoded = match yaml.decode(file.read_text()?) {
      Ok(value) => value,
      Err(error) => {
        found += [f"{label}: {error.message}"]
        continue
      },
    }
    let document = if let Ok(value) = decoded.require(Map[Any]) { value } else { {} }
    if ! [key for key in ["name", "on", "jobs"] |> where ! has(document, .)].is_empty() {
      found += [f"{label}: expected top-level name, on and jobs"]
      continue
    }

    let jobs: Map[Any] = if let Ok(value) = (document.get("jobs") ?? null).require(Map[Any]) { value } else { {} }
    if jobs.is_empty() {
      found += [f"{label}: jobs must be a non-empty mapping"]
      continue
    }

    for job_id in jobs.keys() {
      let where = f"{label} job {job_id}"
      let job = if let Ok(value) = (jobs.get(job_id) ?? null).require(Map[Any]) { value } else { {} }
      let steps = if let Ok(list) = (job.get("steps") ?? null).require(List[Any]) { list } else { null }
      if (job.get("runs-on") ?? null) == null or steps == null {
        found += [f"{where}: needs runs-on and a steps sequence"]
        continue
      }

      for index in range(steps.len()) {
        let number = index + 1
        let step = steps[index]
        let fields = if let Ok(value) = step.require(Map[Any]) { value } else { {} }
        let script_value = fields.get("run") ?? null
        if script_value == null and ! has(fields, "uses") {
          found += [f"{where} step {number}: needs run or uses"]
        } else if let Ok(script) = script_value.require(Str) {
          found += command_problems(root, f"{where} step {number}", script, dev, targets)?
        }
      }
    }
  }

  Ok(found)
}

proc main(...argv: List[Str]) [fs, error, io] {
  let options: Options = cli.parse(argv, {root: {form: "--root PATH", default: "."}})?
  let found = problems(fp"{options.root}")?
  for line in found {
    eprint $line
  }

  exit 1 when ! found.is_empty()
}
