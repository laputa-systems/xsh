type Finding = {path: Str, problem: Str}

const root = p"/work/root"

var findings: List[Finding] = []
for entry in fs.walk(root, gitignore: false, hidden: true, stat: false)? {
  if entry.kind != "symlink" {
    continue
  }

  let relative = entry.path.strip_prefix(root)?
  let link = entry.path.readlink()?
  let target = fp"{entry.path.parent()}/{link}".normalize()
  if ! target.exists()? {
    findings += [Finding(path: f"{relative}", problem: "missing")]
  } else if ! target.starts_with(root) {
    findings += [Finding(path: f"{relative}", problem: "outside")]
  }
}

for finding in findings |> sort-by .path {
  print (json.encode(finding)?)
}

if ! findings.is_empty() {
  exit 4
}
