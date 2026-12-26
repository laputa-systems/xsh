# Fleet surface audit

`xsht surface` is the static surface extractor in the Rust XSH frontend. It
parses and checks each input file through the same loader, checker and lowering
path as `xsht check`, then emits one JSON object per file on stdout.

## Command

```sh
xsht surface --format jsonl FILE...
xsht surface --format jsonl --root DIR
xsht surface --help
```

`--format jsonl` is the only format and is the default. With `--root DIR`,
discovery follows `xsht check` discovery of `*.xsh` files and rows print in
sorted path order; explicit files print in argument order. The exit status is 0
when every input file produced a row, even when files have parse or check
errors. Status 2 reports bad arguments, configuration or discovery errors on
stderr.

## Row fields

- `file`: input path as given or discovered.
- `status`: `ok`, `parse_error` or `check_error`.
- `diagnostics`: each diagnostic's stable `code` and `severity`, matching
  `xsht check --format json`; a diagnostic without a code uses
  `diagnostic.uncoded`. A file that cannot be read produces a `parse_error` row
  with code `io.read-error`.
- `imports` and `deps`: direct resolved import source paths and the transitive
  closure including direct imports, excluding the file itself. Paths are
  normalized relative to the working directory when below it; embedded
  standard-library modules are not file paths and are omitted.
- `api`: sorted `id`, `kind` and `count` entries in the `xsht api` catalog
  namespace (`module.MODULE`, `module.MODULE.FUNCTION`,
  `method.RECEIVER.METHOD`, `record.NAME`, `enum.NAME`, `error.NAME`, and
  `language.GROUP.ITEM`). Module function ids come from the checker's API call table, including specialized factories such as `set.empty` and `map.empty`.
  Method ids use the checker's receiver type; when that type is unavailable or
  unresolved, the extractor emits a method id only if exactly one catalog
  receiver defines the method name.
- `language`: sorted construct tags such as `language.control.if`,
  `language.expr.pipe`, `language.expr.comprehension.list`,
  `language.decl.record` and `language.expr.lambda`, plus effect tags such as
  `language.effect.fs`. Construct tags live in their own stable namespace and
  are not `xsht api` catalog items; effect tags reuse the catalog's
  `language.effect.*` ids.
- `effects`: capability families from effect clauses, resolved API call
  signatures and command forms: `fs`, `io`, `net`, `process`, `time`, `env`,
  `error`.
- `type_forms`: type forms referenced by annotations, declarations, patterns and
  checked expression types, including `record`, `enum`, `error`, `Result`,
  `Optional`, `List`, `Map`, `Set`, `Bytes`, `Path`, `Str` and `Int`.

`repo` is not derivable from source and is omitted; consumers join rows with
the pinned manifest in `tools/fleet-audit/fleet-manifest.json`.

A file with a parse failure reports `parse_error` and whatever syntactic facts
the recovered arena exposes; a file that cannot be read reports `parse_error`
with `io.read-error` and empty surface arrays.

## Fleet recipe

The manifest schema and run recipe live in
[`tools/fleet-audit/README.md`](../tools/fleet-audit/README.md):

```sh
cargo build -p xsht
target/debug/xsht surface --format jsonl --root "$repo_path" > "$repo_name.jsonl"
```

Rows from each pinned repository are aggregated by `id` across `api`,
`language`, `effects` and `type_forms`. The manifest keeps the repository set
and pinned revisions in one place for repeatable comparisons between fleet
repositories and reference repositories.
