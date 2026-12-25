# Writing XSH

XSH is a checked scripting language. `xsht check main.xsh` parses and type-checks the
whole program without running it; `xsh main.xsh -- ARGS...` checks it again and runs it.
A check error exits 2 and nothing runs; a runtime failure exits 3 with a traceback. Look
up exact signatures with `xsht api api:fs.walk`, `xsht api method:Path.write_atomic`,
`xsht api language:core`, or `xsht api search:WORDS`.

This page teaches idioms; it defines nothing. The language is what `xsht check` accepts,
and its definition is code and Lean: the grammar and lexer in
[`formal/Xsh/Syntax/Grammar/`](../formal/Xsh/Syntax/Grammar) (`Productions.lean`,
`Lexer.lean`), signatures in `xsht api`, commands in `xsht help COMMAND` and lints in
`xsht lint --list`. Where this page disagrees with them, the page is wrong.

For ports, start with the [shell](shell-porting-guide.md), [Python](python-porting-guide.md) or
[TypeScript and JavaScript](typescript-porting-guide.md) porting guide, which
`xsht guide shell`, `xsht guide python` and `xsht guide typescript` print.

## Values

- `let` is immutable, `var` reassignable, `const` fixed at check time. Types are
  inferred; annotate parameters, empty collections and optionals:
  `var seen: List[Str] = []`, `var counts: Map[Int] = {}` (keys are `Str`),
  `var cursor: Str? = null`.
- Types: `Str Int Float Bool Duration Path Bytes List[T] Map[V] T?` and records
  `{name: Str, size: Int}`. Name a record type with `type Row = {...}` before putting it
  inside `List[...]`, `Map[...]` or `?`: `List[{a: Int}]` does not parse. Build records
  with `Row(name: "a", size: 1)` or `{name: n, size: 1}`; `{name, size}` puns locals.
  Both branches of an `if` must have the same type. In a binding's, a declared function's
  or a `type` alias's type, `>` may close a `[`: `List[Row>` is `List[Row]`; after `as` or
  `is` close with `]`.
- A binding or parameter may take a standard module's name, such as `path` or `csv`,
  but then hides that module: `path.absolute(p)` after `let path = ...` is an error.
- Nothing converts implicitly: `"8" + 1` is an error, `"8" as Int` converts or fails,
  `text.parse_int() ?? 0` falls back.
- Negate with prefix `!`: `if !done`, `!line.starts_with("#") and ok`. `not` appears
  only in `x not in xs`; `not done` does not parse.
- Parentheses that change nothing are accepted (`lint.redundant-parens`): write
  `x += a + "\n"` and `if ok and id not in seen`, not `(a + "\n")` or `(id not in seen)`.
  `()` is the Unit value: `Ok(_) => ()`.
- `Str` has `byte_len()` and `count_chars()`, not `len()`; lists have `len()`. Loop over
  indices with `for i in range(n)`; `0..n` is only a slice bound, as in `xs[1..3]`.
- A closed choice is an enum written with a leading dot where the parameter's type is
  known: `archive.create(dest, root, entries, .Tar, collision: .Replace)`.
  `archive.Format.Tar` and `Format.Tar` do not resolve.
- Strings use double quotes only. `f"{expr}"` interpolates; plain `"..."` never does.
  Lists and records cannot appear in `f"..."`: use `xs.join(",")` or `json.encode(v)?`.
  `print` takes a literal, an f-string, `$name`, or a parenthesized expression such as
  `print (n + 1)`, never a bare name. `eprint` writes to standard error.
- Paths: `p"/etc/hosts"`, `fp"{dir}/{name}"`, and `dir / name` for a Path joined with a
  Str or Path (the same join; `/` on two Strs stays an error); methods include `read_text()`, `lines()`
  (a stream to loop over or pipe), `write(text)`, `write_atomic(text)`, `exists()`,
  `is_dir()`, `name()`, `parent()`, `remove()`, `readlink()`, `relative_to(base)`,
  `display()`. Durations: `100ms`, `2s`. Host queries return `Result`, predicates
  included: `if file.exists()? { ... }` or `file.is_dir() ?? false`, never
  `file.exists() == false`.

## Results and optionals

Anything that can fail returns `Result[T]`. `expr?` unwraps it or returns the error to
the caller; at top level a failure stops the script. `expr ?? fallback` recovers.
`try { ... }` and `try run ...` turn failures into a `Result` value. Handle one with
`match r { Ok(v) => ..., Err(e) => ... }` (the catch-all arm is `else =>`, never `_ =>`),
test it with `r is Err(_)`, or bind it with
`guard let v = r else { continue }`. A `Result[Unit]` call in statement position fails
its function when it fails. `?` works in any function or block, `pure` ones included;
without a `Result` return the failure fails the function as such a statement does. A
field or method of a `Result` unwraps it as `?` would: `let out = cd (dir) { run.capture
--text ls }` then `out.stdout`. On a value that cannot fail, `v?` is `v`, `v?.f` is `v.f`,
`v ?? d` is `v`, and `match v { Ok(x) => ..., Err(e) => ... }` takes the `Ok` arm. Optionals: `x ?? d`, `if x != null { ... }` narrows `x`.

If `save()` returns a `Result`, match it directly. In `try { save() }`, a returned
`Err(e)` becomes `Ok(Err(e))`. Use `try { save()? }` to propagate it to the outer `Err` arm.

Declare failures as a family, `error FetchError = Busy | Gone(url: Str)`; construct
`FetchError.Busy("message")`, match `Err(FetchError.Busy {..})`, read `.message`. An
imported family is qualified, as in `Err(stock.StockError.Timeout {..})`. `return` works
only inside a function; a script ends with `exit N`, also `exit 4 unless ok`. `if` after
`exit N`, `fail MSG`, `return VALUE`, `break VALUE` or `continue` guards it like `when`
(`exit 1 if failed`); after a bare `return` or `break` it begins the value, so write
`return when done`.

## External data

Decoded JSON has type `Any`. Validate it before use:
`json.read(path)?.require(Config)?` or `json.decode(text)?.require(List[Row])?`.
`.require` checks the whole value, allows extra object fields, and names the first
mismatch; `.require_exact` refuses extra fields at every depth. `json.encode(v)?` writes compact JSON with record keys sorted.
`json.schema(Config)` is the JSON Schema of the values `.require(Config)` accepts.

## Functions and entry points

`pure f(x: Int) -> Int { ... }` cannot touch the host; `proc` can. The last expression is
the value, and a `proc` with a value tail returns `Result[T]`. A script reads its
arguments as `args: List[Str]`, or declares them:
`cli main(dir: Path, keep: Int = 3, dry_run = false) { ... }` parses
`[--keep N] [--dry-run] DIR` and exits 2 with usage text on bad input. `use stock` imports
`stock.xsh` from the script's directory; its names are qualified, `stock.lookup(x)`.
Use `export proc` for a procedure called by another module. A bare `proc` is private.
Use `##!` for module documentation, `##` immediately before an export, and ordinary
`#` comments for private helpers.

## Processes

There is no shell. A value is exactly one argument; words are never split or globbed.
Splice a list with `@name`, binding it first (`let argv = job.argv`, then `@argv`).
Inside a command word `$name` interpolates even within quotes.

| Form | Result |
|---|---|
| `run cmd ...` | statement; fails on a nonzero exit |
| `run.status cmd ...` | `Status` for any exit; `.kind` is `"exec"` if it cannot start |
| `run.text cmd ...` | stdout as `Str`; fails on a nonzero exit |
| `run.capture --text cmd ...` | `{status, stdout, stderr}`; fails only if it cannot start |
| `try run.capture --text cmd ...` | the same as a `Result` |

Use `out.status.ok` and `out.status.exit_code()?`. Options come first:
`run.text --timeout=2s --accept=[0, 1] grep -c x $file`. Bind a run result with `let`
before using it in an expression. Scopes: `cd (dir) { ... }`, `env ({KEY: "v"}) { ... }`
(a `Map[Str]` works too), `tempdir dir { ... }` (removed afterwards). A `cd` or `env`
block used as a value yields a `Result` of its last expression:
`let out = cd (dir) { run.capture --text ls }?`. A scope nested as that last expression
needs its own `?`: `cd (dir) { env ({KEY: "v"}) { run.capture --text ls }? }?`. Prefer a standard-library operation to
an external program when one exists: tool options differ between implementations
such as GNU and BusyBox.

## Collections and pipelines

`|>` passes a list or stream through stages and yields a `List`: `where .size > 1`,
`map .name`, `sort()`, `sort-by(desc: true) .date`, `take(n)`, `drop(n)`,
`unique-by .id`, `count()`, `sum()`, `all { .ok }`, `any { . > 8 }`, `group-by .kind`,
`fold(init) { |acc, x| ... }`. A stage block reads its item as `.`; name it
(`{ |row| ... }`) when nesting. `par-map(jobs: 3) { |x| ... }` runs at most 3 blocks at
once and keeps input order. Stage options are always named: `par-map(jobs: 3)`, never
`par-map(3)`. With `settle: true` a failed item yields its `Err` instead of ending the
stage. Also: `[x.id for x in xs if x.ok]`, `x in xs`, `xs[1..]`,
`xs += [y]`, `m[k] = v`, `m.get(k) ?? 0`, and `for {key, value} in m` in key order.

## Cleanup, retries, timeouts

`defer { ... }` runs when its block exits, failures included. `path.write_atomic(text)`
writes a temporary sibling and renames it into place. `retry [100ms, 200ms] on
(FetchError.Busy {..} | FetchError.Gone {..}) { fetch()? }` makes at most three attempts,
retries only matching errors, and yields a `Result`; without `on` it retries every
failure. The `on` pattern joins variant patterns with `|`; `is A or is B` does not
parse. `--timeout=` stops a run form with `ProcessError.Timeout`.

## Filesystem

`fs.children(dir)?` lists one directory, hidden entries included, as records with
`name`, `path`, `kind` (`"file"`, `"dir"`, `"symlink"`) and `size`.
`fs.walk(root, gitignore: false, hidden: true)?` walks a tree without following links;
by default it skips hidden entries and obeys `.gitignore` files. Entry paths begin with
the root you pass: `entry.path.relative_to(root)`.

`fs.open_root(dir)?` holds a directory open as an `FsRoot`. Its methods take a `RelPath`
and cannot leave the directory through `..`, an absolute path or a symlink. Use it when
the script runs as root, when a name comes from outside, such as an archive or a drive
label, or when someone else can write to the directory. It does not confine a program
you start.

```xsh
{{.guide.rooted_files.source}}
```

## Example

```xsh
{{.guide.hosts.source}}
```

```text
{{.guide.hosts.output}}
```
