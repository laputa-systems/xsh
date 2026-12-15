##! Presentation for the native and blended coverage reports. Collection
##! and persistence remain outside these pure formatting operations.

## A count of covered API identifiers in one group.
export type ApiTotal = {group: Str, covered: Int, total: Int}

## A hit count for one API identifier.
export type ApiCount = {api_id: Str, total: Int}

## Both report entry points use this view of API observations.
export type ApiReport = {totals: List[ApiTotal], uncovered: List[Str], covered: List[ApiCount]}

## A source file and the counters used in the native terminal report.
export type SourceFile = {
  file: Str, basis: Str, category: Str, executable_lines: Int, covered_lines: Int, total_procs: Int, covered_procs: Int,
}

## The native terminal report's source and optional API observations.
export type NativeReport = {
  complete: Int, incomplete: Int, missing: Int, observed: Int, files: List[SourceFile], unavailable: List[Str], api: ApiReport?,
}

## Render the API section; native truncation historically adds an ellipsis
## at exactly 80 rows, while the blended report does so only above 80.
export pure render_api(report: ApiReport, native: Bool) -> List[Str] {
  let {totals: api_totals, uncovered, covered, ..} = report
  let heading = if native { "APIs covered by tests" } else { "APIs covered by examples/tests" }
  let totals_lines = [f"{row.group}: {row.covered}/{row.total}" for row in api_totals]
  let uncovered_lines = if uncovered.is_empty() { ["  none"] } else { [f"  {id}" for id in uncovered[..80]] }
  let ellipsis = if uncovered.len() > 80 or (native and uncovered.len() == 80) { ["  ..."] } else { [] }
  let covered_lines = if covered.is_empty() { ["  none"] } else { [f"  {row.api_id}: {row.total}" for row in covered] }
  ["API coverage", @totals_lines, "", "uncovered standard APIs", @uncovered_lines, @ellipsis, "", heading, @covered_lines]
}

pure percent(covered: Int, total: Int) -> Str {
  return "n/a" when total == 0
  let tenths = covered * 1000 / total
  f"{tenths / 10}.{tenths % 10}%"
}

pure pad(text: Str, width: Int, align_left: Bool) -> Str {
  let count = width - text.count_chars()
  return text when count <= 0
  let blanks = [" " for _ in range(count)].join("")
  if align_left { text + blanks } else { blanks + text }
}

pure source_label(row: SourceFile) -> Str {
  let label = row.file + (if row.category == "outside_root" { " (outside_root)" } else { "" })
  return label when label.count_chars() <= 32
  label[..15] + "..." + label[-16..]
}

pure totals(files: List[SourceFile], basis: Str) -> List[Str] {
  let executable = files |> map .executable_lines |> sum()
  let lines = files |> map .covered_lines |> sum()
  let declared = files |> map .total_procs |> sum()
  let procs = files |> map .covered_procs |> sum()
  [f"source lines{basis}: {lines}/{executable} ({percent(lines, executable)})",
    f"proc entries{basis}: {procs}/{declared} ({percent(procs, declared)})"]
}

## Render the existing native terminal view from one coverage snapshot.
export pure render_native(report: NativeReport) -> Str {
  let {files, unavailable, ..} = report
  let ast = files |> where { .basis == "ast" } |> collect
  let lines = files |> where { .basis == "lines" } |> collect
  let common = if ast.len() == files.len() or lines.len() == files.len() { totals(files, "") } else { [] }
  let ranked = files |> where { .executable_lines != 0 } |> sort-by .file |> sort-by { -.executable_lines }
    |> sort-by { .covered_lines * 10000 / .executable_lines } |> take(20) |> collect
  let least = if ranked.is_empty() { ["  none"] } else {
    [f"  {pad(source_label(row), 32, true)} lines {pad(percent(row.covered_lines, row.executable_lines), 6, false)} procs {pad(percent(row.covered_procs, row.total_procs), 6, false)}" for row in ranked]
  }
  let absent = if unavailable.is_empty() { ["  none"] } else { [f"  {name} (unreadable)" for name in unavailable] }
  let api = if let report_api = report.api { ["", @render_api(report_api, true)] } else { [] }
  [
    "coverage report",
    f"coverage traces complete: {report.complete}",
    f"coverage traces incomplete: {report.incomplete}",
    f"coverage traces missing: {report.missing}",
    "Source coverage",
    f"scope: {files.len()} source files ({report.observed} observed)",
    @totals(ast, " (ast)"), @totals(lines, " (lines)"), @common,
    "", "least covered source files", @least,
    "", "unavailable source files", @absent, @api, "",
  ].join("\n")
}
