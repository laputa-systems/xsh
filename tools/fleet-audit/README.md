# Fleet surface audit

Static surface extraction for pinned XSH repositories uses `xsht surface`, the
Rust frontend's extractor. It parses and checks each file with the same loader,
checker and lowering path as `xsht check`, then reports the file's imports,
resolved API ids, language constructs, effects and type forms as JSON Lines.

## Manifest

`fleet-manifest.json` lists the 25 pinned repositories (24 fleet repositories
and `xsh` as the reference):

```json
{
  "schema": "xsh-fleet-surface/manifest/v1",
  "paths": "$HOME is expanded to the current user's home directory; a revision of worktree:<sha> names a non-git worktree snapshot.",
  "repos": [
    {"name": "example", "path": "$HOME/repos/example", "revision": "40-digit commit", "tree": "40-digit tree", "xsh_files": 12, "role": "software"}
  ]
}
```

- `name`: stable repository name.
- `path`: local checkout path; `$HOME` is expanded by the driver.
- `revision`: pinned commit the audit ran at, or `worktree:<sha>` for a
  non-git worktree snapshot.
- `tree`: the pinned tree id.
- `xsh_files`: count of `.xsh` files at that revision.
- `role`: `automation`, `software`, `donor`, `campaign` for audited
  repositories, `reference` for comparison repositories.

The list stays in this file so one run uses the same repository set and
revisions across machines.

## Running

Build `xsht` from the checkout under audit or from a fixed build:

```sh
cargo build -p xsht
```

Extract one repository with the sorted discovery of `xsht check`:

```sh
xsht surface --format jsonl --root "$repo_path" > "$repo_name.jsonl"
```

Extract explicit files in argument order:

```sh
xsht surface --format jsonl path/to/one.xsh path/to/two.xsh
```

Aggregate rows per repository, then sum `api`, `language`, `effects` and
`type_forms` entries by `id`.

## Row schema

One JSON object per input file is written to stdout. Exit status is 0 when every
file produced a row, including files with `parse_error` or `check_error`;
status 2 reports tool failures on stderr.

- `file`: input path as given or discovered, the same spelling `xsht check`
  uses.
- `status`: `ok`, `parse_error` or `check_error`.
- `diagnostics`: array of `{"code", "severity"}`, using the codes and severities
  of `xsht check --format json`; a diagnostic without a code uses
  `diagnostic.uncoded`. An unreadable file yields `parse_error` with
  `io.read-error`.
- `imports`: direct resolved import source paths. `deps`: their transitive
  closure, including direct imports, without the file itself. Paths are
  normalized relative to the working directory when below it. Embedded
  standard-library modules are not file paths and are omitted.
- `api`: sorted `{"id", "kind", "count"}` entries using the `xsht api` catalog
  namespace: `module.MODULE`, `module.MODULE.FUNCTION`, `method.RECEIVER.METHOD`,
  `record.NAME`, `enum.NAME`, `error.NAME`, and `language.GROUP.ITEM`.
  `module_function` ids and `module.MODULE` come from the checker's API call
  table, including specialized factories such as `set.empty` and `map.empty`;
  method ids use the checker's receiver type, falling back to a unique catalog
  method name only when the receiver type is unavailable or unresolved.
- `language`: sorted `{"id", "kind"}` entries. Construct tags such as
  `language.control.if`, `language.expr.pipe` and `language.decl.record` have
  kind `construct`; effect tags such as `language.effect.fs` have kind
  `effect`.
- `effects`: sorted capability family names (`fs`, `io`, `net`, `process`,
  `time`, `env`, `error`) from effect clauses, resolved API call signatures and
  command forms.
- `type_forms`: sorted type forms referenced by annotations, declarations,
  patterns and checked expression types, such as `record`, `enum`, `error`,
  `Result`, `Optional`, `List`, `Map`, `Set`, `Str`, `Int`, `Bytes`, `Path`.

A parsed file whose check fails keeps its syntactic surface. A parse failure
keeps recovered syntactic facts when the parser produced statements and
otherwise reports empty arrays. `repo` is not derived; consumers join rows with
the manifest by repository path.
