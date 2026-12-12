##! Erases the selected inventory annotation spans from reduced copies of the practical corpus.
##!
##!     xsh dev/performance/corpus/apply_spans.xsh -- INVENTORY SITE_IDS XSH_REV LAPUTA_REV \
##!       XSH_ROOT LAPUTA_ROOT
##!
##! `SITE_IDS` is a comma-separated list of inventory ids or exact
##! `project|path|kind|line|owner` selectors. Each selected site must be a private local or
##! function type annotation of the four-file practical corpus at the pinned revisions; the
##! inventory and both roots must lie under this checkout's `.work/tmp`. A refusal exits 1
##! before any file changes.

use pycompat

const ALLOWED_XSH = ["core/wc.xsh", "core/sort.xsh", "core/awk.xsh"]
const ALLOWED_LAPUTA = ["pm/generation.xsh"]
const REQUIRED = [
  "site",
  "project",
  "source_commit",
  "path",
  "kind",
  "declaration_kind",
  "visibility",
  "initializer",
  "line",
  "owner",
  "edit_start",
  "edit_end",
  "edit",
]

type Span = {start: Int, end: Int, site: Str}

pure parser() -> pycompat.Parser {
  let usage = """
    usage: apply_spans.xsh [-h]
                           inventory site_ids xsh_revision laputa_revision
                           xsh_root laputa_root
    """
  let help = """
    usage: apply_spans.xsh [-h]
                           inventory site_ids xsh_revision laputa_revision
                           xsh_root laputa_root

    positional arguments:
      inventory
      site_ids         comma-separated inventory ids or exact
                       project|path|kind|line|owner selectors
      xsh_revision
      laputa_revision
      xsh_root
      laputa_root

    options:
      -h, --help       show this help message and exit
    """
  pycompat.Parser(
    prog: "apply_spans.xsh",
    options: [],
    positionals: ["inventory", "site_ids", "xsh_revision", "laputa_revision", "xsh_root", "laputa_root"],
    order: ["inventory", "site_ids", "xsh_revision", "laputa_revision", "xsh_root", "laputa_root"],
    usage:,
    help:,
  )
}

## Whether `candidate` lies under `ROOT/.work/tmp`, both resolved.
export proc under_work_tmp(root: Path, candidate: Path) [fs, error] -> Result[Bool, Error] {
  Ok(pycompat.is_under(pycompat.resolve(candidate)?, pycompat.resolve(fp"{root}/.work/tmp")?))
}

## An inventory field with its `\\`, `\\t`, `\\r` and `\\n` escapes decoded.
export pure unescape(value: Str) -> Result[Str, Error] {
  var output = ""
  var start = 0
  while true {
    guard let at = value.find("\\", start:) else {
      output += value.byte_slice(start)
      break
    }

    output += value.byte_slice(start, length: at - start)
    let decoded = match value.byte_at(at + 1) ?? -1 {
      92 => "\\",
      116 => "\t",
      114 => "\r",
      110 => "\n",
      else => "",
    }
    if decoded.is_empty() {
      return Err(pycompat.ScriptError.Value("inventory contains an invalid escaped field"))
    }

    output += decoded
    start = at + 2
  }

  Ok(output)
}

## The inventory rows by site id; every required column must be present.
export proc read_sites(inventory: Path) [fs, error] -> Result[Map[Map[Str]], Error] {
  let text = inventory.read_text()?
  let rows = pycompat.tsv_records(text)?
  let header = pycompat.tsv_rows(text)?
  let columns = if header.is_empty() { [] } else { header[0] }
  if rows.is_empty() or ! (REQUIRED |> all { |column| column in columns }) {
    return Err(pycompat.ScriptError.Value("inventory has no rows or is missing required columns"))
  }

  var sites: Map[Map[Str]] = {}
  for row in rows {
    let site = pycompat.py_int(pycompat.field(row, "site"))?
    if f"{site}" in sites {
      return Err(pycompat.ScriptError.Value(f"duplicate inventory site {site}"))
    }

    sites[f"{site}"] = row
  }

  Ok(sites)
}

pure refuse(message: Str) -> Error {
  pycompat.ScriptError.Exit(message)
}

## The site ids that `value` selects, in selector order.
export pure select_sites(value: Str, sites: Map[Map[Str]], order: List[Int]) -> Result[List[Int], Error] {
  var selected = []
  for selector in value.split(",") {
    if pycompat.is_decimal(selector) {
      selected += [selector as Int]
      continue
    }

    let pieces = selector.split("|")
    let fields = if pieces.len() > 5 { [@pieces[0..4], pieces[4..].join("|")] } else { pieces }
    if fields.len() != 5 {
      return Err(refuse("site selectors must be ids or project|path|kind|line|owner"))
    }

    let matches: List[Int] = collect {
      for site in order {
        let row = sites.get(f"{site}")?
        if pycompat.field(row, "project") == fields[0] and pycompat.field(row, "path") == fields[1] and pycompat.field(
          row,
          "kind",
        ) == fields[2] and pycompat.field(row, "line") == fields[3] and unescape(pycompat.field(row, "owner"))? == fields[4] {
          yield site
        }
      }
    }

    if matches.len() != 1 {
      return Err(refuse(f"site selector matched {matches.len()} rows: {selector}"))
    }

    selected += matches
  }

  let distinct = selected |> unique-by { |site| site } |> count()
  if selected.is_empty() or selected.len() != distinct {
    return Err(refuse("select at least one unique inventory site"))
  }

  Ok(selected)
}

pure check_site(site: Int, row: Map[Str], revisions: Map[Str]) -> Result[Unit, Error] {
  let project = pycompat.field(row, "project")
  let allowed = match project {
    "xsh" => ALLOWED_XSH,
    "laputa" => ALLOWED_LAPUTA,
    else => [],
  }
  let kind = pycompat.field(row, "kind")
  let declaration = pycompat.field(row, "declaration_kind")
  if pycompat.field(row, "path") not in allowed {
    return Err(refuse(f"site {site} is outside the four-file practical corpus"))
  }

  if pycompat.field(row, "source_commit") != revisions.get(project)? {
    return Err(refuse(f"site {site} has a different pinned source revision"))
  }

  if pycompat.field(row, "visibility") != "private" or kind not in ["local", "parameter", "return"] {
    return Err(refuse(f"site {site} is not a private local or function type annotation"))
  }

  if declaration not in ["local", "pure"] and ! (declaration == "proc" and kind == "parameter") {
    return Err(refuse(f"site {site} is not a private local, pure, or proc-parameter type annotation"))
  }

  if kind == "local" and pycompat.field(row, "initializer") in ["map-typed", "require-target"] {
    return Err(refuse(f"site {site} carries a retained Map or .require() contract"))
  }

  Ok()
}

## Erases the spans of `rows` from `file`, after checking that each still holds its recorded
## bytes and that no two overlap.
export proc erase_file(file: Path, relative: Str, rows: List[Map[Str]]) [fs, error] -> Result[Unit, Error] {
  var content = file.read_bytes()?
  let spans: List[Span] = collect {
    for row in rows {
      let start = pycompat.py_int(pycompat.field(row, "edit_start"))?
      let end = pycompat.py_int(pycompat.field(row, "edit_end"))?
      let site = pycompat.field(row, "site")
      if start < 0 or end < start or end > content.len() {
        return Err(refuse(f"site {site} has an invalid byte span"))
      }

      let expected = bytes.from_text(unescape(pycompat.field(row, "edit"))?)
      if content[start..end] != expected {
        return Err(refuse(f"site {site} no longer matches its source bytes"))
      }

      yield Span(start:, end:, site:)
    }
  }

  let ordered = spans |> sort-by { |span| {a: span.start, b: span.end, c: span.site} }
  for index in range(ordered.len()) {
    continue when index == 0
    if ordered[index - 1].end > ordered[index].start {
      return Err(refuse(f"selected annotation spans overlap in {relative}"))
    }
  }

  for span in ordered |> sort-by(desc: true) { |span| {a: span.start, b: span.end, c: span.site} } {
    content = bytes.concat([content[0..span.start], content[span.end..]])
  }

  file.write(content)
}

## Checks the selection against the inventory and the reduced roots and erases its spans.
export proc apply(
  root: Path,
  inventory_path: Path,
  site_ids: Str,
  xsh_revision: Str,
  laputa_revision: Str,
  xsh_root_path: Path,
  laputa_root_path: Path,
) [fs, error] -> Result[Unit, Error] {
  let inventory = pycompat.resolve(inventory_path)?
  let xsh_root = pycompat.resolve(xsh_root_path)?
  let laputa_root = pycompat.resolve(laputa_root_path)?
  if ! under_work_tmp(root, inventory) or ! under_work_tmp(root, xsh_root) or ! under_work_tmp(root, laputa_root) {
    return Err(refuse("inventory and reduced roots must stay under this checkout's .work/tmp"))
  }

  let nested = xsh_root != laputa_root and (pycompat.is_under(laputa_root, xsh_root) or pycompat.is_under(
    xsh_root,
    laputa_root,
  ))
  if xsh_root == laputa_root or nested {
    return Err(refuse("XSH and Laputa reduced roots must be separate directories"))
  }

  let sites = read_sites(inventory)?
  let order = [pycompat.py_int(pycompat.field(row, "site"))? for row in pycompat.tsv_records(inventory.read_text()?)?]
  let selected = select_sites(site_ids, sites, order)?
  let missing = selected |> where { |site| f"{site}" not in sites } |> unique-by { |site| site } |> sort
  if ! missing.is_empty() {
    return Err(refuse(f"inventory site ids do not exist: {pycompat.int_list(missing)}"))
  }

  let roots: Map[Path] = {xsh: xsh_root, laputa: laputa_root}
  let revisions: Map[Str] = {xsh: xsh_revision, laputa: laputa_revision}
  var by_file: Map[List[Map[Str]]] = {}
  let files: List[Str] = collect {
    for site in selected {
      let row = sites.get(f"{site}")?
      let project = pycompat.field(row, "project")
      if project not in roots {
        return Err(refuse(f"site {site} is outside the four-file practical corpus"))
      }

      check_site(site, row, revisions)
      let name = f"{project}\0{pycompat.field(row, "path")}"
      yield name when name not in by_file

      let known = by_file.get(name) ?? []
      by_file[name] = [@known, row]
    }
  }

  for name in files {
    let parts = name.split("\0")
    let project_root = roots.get(parts[0])?
    let file = fp"{project_root}/{parts[1]}"
    if ! pycompat.is_under(pycompat.resolve(file)?, project_root) {
      return Err(refuse(f"source path escapes reduced root: {parts[1]}"))
    }

    erase_file(file, parts[1], by_file.get(name)?)
  }

  Ok()
}

proc execute(parsed: pycompat.Parsed) [fs, process, error] {
  apply(
    pycompat.script_root(4)?,
    fp"{pycompat.one(parsed, "inventory")}",
    pycompat.one(parsed, "site_ids"),
    pycompat.one(parsed, "xsh_revision"),
    pycompat.one(parsed, "laputa_revision"),
    fp"{pycompat.one(parsed, "xsh_root")}",
    fp"{pycompat.one(parsed, "laputa_root")}",
  )
}

proc run_main(argv: List[Str]) [fs, process, error, io] -> Result[Int, Error] {
  let parsed = pycompat.parse(parser(), argv) ?? { |refused| return pycompat.report(refused) }
  pycompat.finish(execute(parsed))
}

proc main(...argv: List[Str]) [fs, process, error, io] {
  exit run_main(argv)?
}
