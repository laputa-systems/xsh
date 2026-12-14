##! Prepares the signature views of the practical corpus: copies of the original
##! and the reduced views with a `reveal_type` probe appended for each probed
##! declaration. Run it from anywhere:
##!
##!     xsh dev/performance/corpus/append_probes.xsh -- INVENTORY XSH_REVISION LAPUTA_REVISION VIEWS OUTPUT
##!
##! VIEWS holds `original/{xsh,laputa}` and `reduced/{xsh,laputa}`, all below
##! this checkout's `.work/tmp`, as does the new OUTPUT directory. Each probed
##! file must still declare its `pure` function and must not carry its probe
##! already. A refused request exits 1 with its reason on standard error, a
##! refused command line exits 2, and nothing is printed on success.

use pycompat

const COMMAND = pycompat.CommandLine(
  program: "append_probes.xsh",
  usage: "usage: append_probes.xsh [-h]\n                         inventory xsh_revision laputa_revision views output",
  help: "usage: append_probes.xsh [-h]\n                         inventory xsh_revision laputa_revision views output\n\npositional arguments:\n  inventory\n  xsh_revision\n  laputa_revision\n  views\n  output\n\noptions:\n  -h, --help       show this help message and exit",
  positionals: ["inventory", "xsh_revision", "laputa_revision", "views", "output"],
  flags: [],
  required: [],
)

# The `pure` functions of one source file whose signatures are probed.
type Probe = {path: Str, names: List[Str]}

# The probed files of a project, in order.
pure probes(project: Str) -> List[Probe] {
  match project {
    "xsh" => [
      Probe("core/wc.xsh", ["byte_count"]),
      Probe("core/sort.xsh", ["padded_decimal"]),
      Probe("core/awk.xsh", ["directive_operand", "newlines"]),
    ]
    "laputa" => [Probe("pm/generation.xsh", ["generation_sorted_unique", "generation_plan_dto"])]
    else => []
  }
}

# Refuses an inventory whose rows for a probed file name another source revision.
proc verify_pins(inventory: Path, revisions: Map[Str]) [fs, error] {
  let table = pycompat.read_table(inventory)?
  fail "inventory has no source rows" when table.rows.is_empty()
  for project in ["xsh", "laputa"] {
    for probe in probes(project) {
      var matching = 0
      var pinned = true
      for row in table.rows {
        if row.get("project")? == project and row.get("path")? == probe.path {
          matching += 1
          if row.get("source_commit")? != revisions.get(project)? { pinned = false }
        }
      }

      fail f"inventory source pin does not match {project}:{probe.path}" when matching == 0 or ! pinned
    }
  }

  Ok()
}

# Appends the probes to the probed files below `root`, a copy of one project view.
proc append_probes(root: Path, project: Str) [fs, error] {
  for probe in probes(project) {
    let location = fp"{root}/{probe.path}"
    let linked = location.is_symlink() ?? false
    let escaped = linked or ! (location.is_file() ?? false) or ! pycompat.resolve(location)?.starts_with(root)
    fail f"probe source is missing or escapes its view: {probe.path}" when escaped
    let source = location.read_bytes()?
    let text = source as Str
    for name in probe.names {
      let declaration = regex.compile(f"(?m)^pure\\s+{name}\\s*\\(")?
      fail f"probe declaration is missing: {probe.path}:{name}" when ! declaration.matches(text)
    }

    let exists = probe.names |> any { |name| f"reveal_type({name})" in text }
    fail f"probe already exists in {probe.path}" when exists
    let revealed = [f"reveal_type({name})" for name in probe.names].join("\n")
    let separator = if source.ends_with(b"\n") { "" } else { "\n" }
    location.write(bytes.concat([source, bytes.from_text(f"{separator}{revealed}\n")]))
  }

  Ok()
}

# Copies the views below `views` to `output` and appends the probes there.
proc prepare(argv: List[Str], checkout: Path) [fs, error] {
  let parsed = pycompat.parse(COMMAND, argv)?
  let inventory = pycompat.resolve(fp"{parsed.positionals[0]}")?
  let views = pycompat.resolve(fp"{parsed.positionals[3]}")?
  let output = pycompat.resolve(fp"{parsed.positionals[4]}")?
  let nested = ! pycompat.under_work_tmp(checkout, inventory)? or ! pycompat.under_work_tmp(checkout, views)? or ! pycompat.under_work_tmp(
    checkout,
    output,
  )?
  fail "inventory and signature views must stay under this checkout's .work/tmp" when nested
  fail f"signature view output already exists: {output}" when output.exists() or (output.is_symlink() ?? false)
  verify_pins(inventory, {xsh: parsed.positionals[1], laputa: parsed.positionals[2]})
  for view in ["original", "reduced"] {
    for project in ["xsh", "laputa"] {
      let source = fp"{views}/{view}/{project}"
      fail f"signature source view is missing: {source}" unless source.is_dir() ?? false
      let destination = fp"{output}/{view}/{project}"
      let _ = fs.copy_tree(source, destination, parents: true, follow_symlinks: false)?
      append_probes(destination, project)
    }
  }

  Ok()
}

let checkout = process.script_path()?.resolve()?.parent().parent().parent().parent()
exit pycompat.finish(prepare(args, checkout))
