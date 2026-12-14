var kept: List[Str] = []
if args.len() != 1 {
  eprint "usage: path-dedupe LIST"
  exit 2
}

for entry in args[0].split(":") {
  var reason: Str? = null
  if entry == "" {
    reason = "empty"
  } else if ! entry.starts_with("/") {
    reason = "relative"
  } else if ! (fp"{entry}".resolve() is Ok(_)) {
    reason = "missing"
  } else if entry in kept {
    reason = "duplicate"
  }

  if reason == null {
    kept += [entry]
  } else {
    eprint f"dropped [{entry}] {reason}"
  }
}

print kept.join(":")
