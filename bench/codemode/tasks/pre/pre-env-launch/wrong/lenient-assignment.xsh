var environment: Map[Str] = {PATH: e"PATH" ?? ""}
var number = 0
var malformed: List[Int] = []
for line in p"/work/app.env".read_text()?.lines() {
  number += 1
  let text = line.trim()
  if text.is_empty() or text.starts_with("#") {
    continue
  }

  let sides = text.split("=", 1)
  if sides.len() != 2 {
    malformed += [number]
    continue
  }

  let value = sides[1].trim()
  let double = value.starts_with("\"") and value.ends_with("\"")
  let single = value.starts_with("'") and value.ends_with("'")
  let inner = if value.byte_len() >= 2 and (double or single) {
    value.byte_slice(1, value.byte_len() - 2)
  } else {
    value
  }

  environment = environment.set(sides[0].trim(), inner)
}

if ! malformed.is_empty() {
  for bad in malformed {
    eprint f"app.env:{bad}: malformed line"
  }

  exit 2
}

match unix.exec_env(process.command_argv(args[0], args), environment) {
  Ok(_) => {}
  Err(error) => {
    eprint f"cannot start {args[0]}: {error.message}"
    exit 127
  }
}
