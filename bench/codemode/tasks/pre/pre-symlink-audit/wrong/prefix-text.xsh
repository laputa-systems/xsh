type Finding = {path: Str, problem: Str}

const root = p"/work/root"

var findings: List[Finding] = []
for entry in fs.walk(root, gitignore: false, hidden: true, stat: false)? {
  if entry.kind != "symlink" {
    continue
  }

  let relative = entry.path.strip_prefix(root)?
  match entry.path.resolve() {
    Ok(target) => {
      if ! f"{target}".starts_with("/work/root") {
        findings += [Finding(path: f"{relative}", problem: "outside")]
      }
    }
    Err(_) => findings += [Finding(path: f"{relative}", problem: "missing")]
  }
}

for finding in findings |> sort-by .path {
  print (json.encode(finding)?)
}

if ! findings.is_empty() {
  exit 4
}
