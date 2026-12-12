##! Copies the original and reduced practical views and appends a `reveal_type` probe for each
##! compared signature to the copies, so that a check can compare the revealed signatures of
##! both views without editing either.
##!
##!     xsh dev/performance/corpus/append_probes.xsh -- INVENTORY XSH_REV LAPUTA_REV VIEWS OUTPUT
##!
##! The inventory, the views and the new output directory must lie under this checkout's
##! `.work/tmp`, and the inventory must pin every probed file to the given revisions. A refusal
##! exits 1.

use pycompat

type Probe = {project: Str, path: Str, names: List[Str]}

const PROBES = [
  Probe(project: "xsh", path: "core/wc.xsh", names: ["byte_count"]),
  Probe(project: "xsh", path: "core/sort.xsh", names: ["padded_decimal"]),
  Probe(project: "xsh", path: "core/awk.xsh", names: ["directive_operand", "newlines"]),
  Probe(project: "laputa", path: "pm/generation.xsh", names: ["generation_sorted_unique", "generation_plan_dto"]),
]

pure parser() -> pycompat.Parser {
  let usage = """
    usage: append_probes.xsh [-h]
                             inventory xsh_revision laputa_revision views output
    """
  let help = """
    usage: append_probes.xsh [-h]
                             inventory xsh_revision laputa_revision views output

    positional arguments:
      inventory
      xsh_revision
      laputa_revision
      views
      output

    options:
      -h, --help       show this help message and exit
    """
  pycompat.Parser(
    prog: "append_probes.xsh",
    options: [],
    positionals: ["inventory", "xsh_revision", "laputa_revision", "views", "output"],
    order: ["inventory", "xsh_revision", "laputa_revision", "views", "output"],
    usage:,
    help:,
  )
}

pure refuse(message: Str) -> Error {
  pycompat.ScriptError.Exit(message)
}

## Checks that every probed file has inventory rows and that all of them name the pinned revision.
export proc verify_pins(inventory: Path, revisions: Map[Str]) [fs, error] -> Result[Unit, Error] {
  let rows = pycompat.tsv_records(inventory.read_text()?)?
  return Err(refuse("inventory has no source rows")) when rows.is_empty()

  for probe in PROBES {
    let matches = [
      row
      for row in rows
      if pycompat.field(row, "project") == probe.project and pycompat.field(row, "path") == probe.path
    ]
    let pinned = revisions.get(probe.project)?
    if matches.is_empty() or (matches |> any { |row| pycompat.field(row, "source_commit") != pinned }) {
      return Err(refuse(f"inventory source pin does not match {probe.project}:{probe.path}"))
    }
  }

  Ok()
}

proc kind_of(entry: Path) [fs] -> Str {
  if let Ok(found) = fs.stat(entry, follow_symlinks: false) {
    found.kind
  } else {
    ""
  }
}

## Appends one `reveal_type(NAME)` line per probed declaration to each probed file of `root`.
export proc append_probes(root: Path, project: Str) [fs, error] -> Result[Unit, Error] {
  for probe in PROBES {
    guard probe.project == project else {
      continue
    }

    let file = fp"{root}/{probe.path}"
    if kind_of(file) != "file" or ! pycompat.is_under(pycompat.resolve(file)?, root) {
      return Err(refuse(f"probe source is missing or escapes its view: {probe.path}"))
    }

    let source = file.read_bytes()?
    let text = source as Str
    for name in probe.names {
      let declaration = regex.compile(f"(?m)^pure\\s+{name}\\s*\\(")?
      if declaration.find(text).is_empty() {
        return Err(refuse(f"probe declaration is missing: {probe.path}:{name}"))
      }
    }

    let probes = [f"reveal_type({name})" for name in probe.names]
    if probes |> any { |line| line in text } {
      return Err(refuse(f"probe already exists in {probe.path}"))
    }

    let separator = if source.ends_with(bytes.from_text("\n")) { "" } else { "\n" }
    file.write(bytes.concat([source, bytes.from_text(separator + probes.join("\n") + "\n")]))
  }

  Ok()
}

## Copies `views/{original,reduced}/{xsh,laputa}` to `output` and appends the probes to the copies.
export proc prepare_signature_views(
  root: Path,
  inventory_path: Path,
  xsh_revision: Str,
  laputa_revision: Str,
  views_path: Path,
  output_path: Path,
) [fs, error] -> Result[Unit, Error] {
  let inventory = pycompat.resolve(inventory_path)?
  let views = pycompat.resolve(views_path)?
  let output = pycompat.resolve(output_path)?
  let work = pycompat.resolve(fp"{root}/.work/tmp")?
  let contained = [inventory, views, output] |> all { |candidate| pycompat.is_under(candidate, work) }
  if ! contained {
    return Err(refuse("inventory and signature views must stay under this checkout's .work/tmp"))
  }

  if kind_of(output) != "" {
    return Err(refuse(f"signature view output already exists: {output}"))
  }

  verify_pins(inventory, {xsh: xsh_revision, laputa: laputa_revision})
  for view in ["original", "reduced"] {
    for project in ["xsh", "laputa"] {
      let source = fp"{views}/{view}/{project}"
      if ! (source.is_dir() ?? false) {
        return Err(refuse(f"signature source view is missing: {source}"))
      }

      let destination = fp"{output}/{view}/{project}"
      destination.parent().mkdir()
      let _ = fs.copy_tree(source, destination)?
      append_probes(destination, project)
    }
  }

  Ok()
}

proc execute(parsed: pycompat.Parsed) [fs, process, error] {
  prepare_signature_views(
    pycompat.script_root(4)?,
    fp"{pycompat.one(parsed, "inventory")}",
    pycompat.one(parsed, "xsh_revision"),
    pycompat.one(parsed, "laputa_revision"),
    fp"{pycompat.one(parsed, "views")}",
    fp"{pycompat.one(parsed, "output")}",
  )
}

proc run_main(argv: List[Str]) [fs, process, error, io] -> Result[Int, Error] {
  let parsed = pycompat.parse(parser(), argv) ?? { |refused| return pycompat.report(refused) }
  pycompat.finish(execute(parsed))
}

proc main(...argv: List[Str]) [fs, process, error, io] {
  exit run_main(argv)?
}
