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

For ports, start with the [shell](shell-porting-guide.md), [Python](python-porting-guide.md)
or [TypeScript and JavaScript](typescript-porting-guide.md) porting guide, which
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
  Both branches of an `if` must have the same type.
- A binding or parameter named after a standard module (`path`, `map`, `set`, `time`,
  `user`, `group`, `hash`, `bytes`, `json`, `fs`, `env`, `process`; `xsht api summary` lists
  every module) hides that module: after `let json = ...`, `json.encode(v)` in that scope is
  an error. Pick another name where the scope needs the module. Keywords are reserved as
  well: `stream`, `type`, `match`, `run`, `retry`, `loop`, `use`, `when` and `spawn` cannot
  name a binding either. `Command`, `Status`, `Record` and `Digest` are built-in types, so
  `type Command = {...}` is an error. `type`, `error` and function declarations appear only
  at the top level, never inside a function.
- Nothing converts implicitly: `"8" + 1` is an error, `"8" as Int` converts or fails,
  `text.parse_int() ?? 0` falls back. `as` converts from `Str` only: format a number with
  `f"{n}"`, never `n as Str`; write `n.float()`, and `v.require(Int)?` for an `Any`.
- Booleans combine with `and`, `or` and prefix `!`, never `&&` or `||`: `if !done`,
  `!line.starts_with("#") and ok`. `not` appears only in `x not in xs`; `not done` does
  not parse. Mixing `and` with `or` needs parentheses: `a or (b and c)`.
- Labels are bare: `{debug: 0, "a-b": 1}`. Quote only what is not an identifier;
  `{[name]: 1}` computes a label.
- A line goes on after an operator or inside brackets, never after `=`. `else` stands on the
  line of the `}` before it.
- `Str` has `byte_len()` and `count_chars()`, not `len()`; lists have `len()`. `"." in name`
  tests a substring (there is no `.contains`); `s.replace(" ", with: "_")` labels its second
  argument. A `Str` cannot be indexed: slice it by character, `s[i..i + 1]`, or drop
  characters with `s.delete("0123456789")`. Loop over indices with `for i in range(n)`;
  `0..n` is only a slice bound, as in `xs[1..3]`.
- A closed choice is an enum written with a leading dot where the parameter's type is
  known: `archive.create(dest, root, entries, .Tar, collision: .Replace)`.
  `archive.Format.Tar` and `Format.Tar` do not resolve.
- Strings use double quotes only. `f"{expr}"` interpolates; plain `"..."` never does.
  Lists and records cannot appear in `f"..."`: use `xs.join(",")` or `json.encode(v)?`.
  `print` takes a literal, an f-string, `$name`, or a parenthesized expression such as
  `print (n + 1)`, never a bare name; `eprint` is the same for standard error. A raw string
  has no escapes: with a quote inside write `rx"""^"[a-z]*"$"""`.
- Paths: `p"/etc/hosts"`, `fp"{dir}/{name}"`; methods include `read_text()`, `lines()` (a
  stream to loop over or pipe), `write(text)`, `write_atomic(text)`, `exists()`, `is_dir()`,
  `name()`, `parent()`, `remove()`, `readlink()`, `relative_to(base)`, `display()`.
  `fp"{dir}/{name}"` is also `dir / name`. Durations: `100ms`, `2s`. Host queries return
  `Result`, predicates included: `if file.exists()? { ... }` or `file.is_dir() ?? false`,
  never `file.exists() == false`.

## Results and optionals

Anything that can fail returns `Result[T]`. `expr?` unwraps it or returns the error to the
caller; at top level a failure stops the script. `expr ?? fallback` recovers. `try { ... }`
and `try run ...` turn failures into a `Result` value. A call that can fail already returns
its `Result`: bind it without `try` (`let placed = svc.place(x)`, then `match placed`);
`try svc.place(x)` does not parse. Handle one with `match r { Ok(v) => ..., Err(e) => ... }`
(the catch-all arm is `else =>`, never `_ =>`), test it with `r is Err(_)`, or bind it with
`guard let v = r else { continue }`. A `Result[Unit]` call in statement position fails its
function when it fails; discard another value with `let _ = f()?`. Optionals: `x ?? d`,
`if x != null { ... }` narrows `x`.

Declare failures as a family, `error FetchError = Busy | Gone(url: Str)`; construct
`FetchError.Busy("message")` or `FetchError.Gone(url: u)`, and give it back with
`return Err(FetchError.Busy("message"))` from a function declared `-> Result[T]`; `fail`
takes only text. Match `Err(FetchError.Busy {..})`, read `.message`. End such a match with
`else =>` or `Err(e) =>`: a failure that no arm covers stops the script. `Error("...")` and
`error.kind` were removed, and an error is not displayable: `f"{error}"` is a check error,
`f"{error.message}"` works. An imported family is qualified, as in
`Err(stock.StockError.Timeout {..})`. An `Err(e)` arm binds `e` as `Error`, never as the
family: a helper takes `e: Error` and matches inside
(`match e { FetchError.Busy {..} => ..., else => ... }`). `return` works only inside a
function; a script ends with `exit N`, also `exit 4 unless ok` or `exit 4 if bad`. `when`
and `if` guard `fail MSG` and `return VALUE` too; a bare `return` takes only `when`. A
function that can fail and has a value is declared `-> Result[T]`.

## External data

Decoded JSON has type `Any`. Validate it before use: `json.read(path)?.require(Config)?` or
`json.decode(text)?.require(List[Row])?`. `.require` checks the whole value, allows extra
object fields, and names the first mismatch; `.require_exact` refuses extra fields at every
depth. `json.encode(v)?` writes compact JSON with record keys sorted. `json.schema(Config)`
is the JSON Schema of the values `.require(Config)` accepts.

## Functions and entry points

`pure f(x: Int) -> Int { ... }` cannot touch the host; `proc` can. The last expression is
the value, and a `proc` with a value tail returns `Result[T]`. A script reads its arguments
as the predeclared `args: List[Str]` (`let args = args` is a duplicate), or declares them:
`cli main(dir: Path, keep: Int = 3, dry_run = false) { ... }` parses
`[--keep N] [--dry-run] DIR` and exits 2 with usage text on bad input. `use stock` imports
`stock.xsh` from the script's directory (a script that calls `svc.NAME` starts with
`use svc`); its names are qualified, `stock.lookup(x)`. Use `export proc` for a procedure
called by another module; a bare `proc` is private. Use `##!` for module documentation, `##`
immediately before an export, and `#` for comments. Some library parameters take their
label: `src.rename(to: dest)?`, `csv.encode(rows, headers: true, columns: ["name", "id"])?`;
passing one by position is `check.named-arg`.

## Processes

There is no shell. A value is exactly one argument; words are never split or globbed.
Splice a list with `@name`, binding it first (`let argv = job.argv`, then `@argv`);
`@job.argv` is a check error.
Inside a command word `$name` interpolates even within quotes.

| Form | Result |
|---|---|
| `run cmd ...` | statement; fails on a nonzero exit |
| `run.status cmd ...` | `Status` for any exit, without `try`; `.kind` is `"exec"` if it cannot start |
| `run.text cmd ...` | stdout as `Str`; fails on a nonzero exit |
| `run.capture --text cmd ...` | `{status, stdout, stderr}`; fails only if it cannot start |
| `try run.capture --text cmd ...` | the same as a `Result`; `r.stdout` unwraps it as `?` would |

The mode comes first: `run.capture --text --timeout=limit cmd`. To read output, use
`run.capture --text` without `try`: it yields the record itself. Use `out.status.ok` and
`out.status.exit_code()?`. Options come first:
`run.text --timeout=2s --accept=[0, 1] grep -c x $file`. An option value is an expression:
`--timeout=limit`, not `--timeout=$limit`. Bind a run result with `let` before using it in
an expression. Scopes: `cd (dir) { ... }`, `env ({KEY: "v"}) { ... }` (a `Map[Str]` works
too), `tempdir dir { ... }` (removed afterwards). A `cd` or `env` block used as a value
yields a `Result` of its last expression: `let out = cd (dir) { run.capture --text ls }?`. A
scope nested as that last expression needs its own `?`:
`cd (dir) { env ({KEY: "v"}) { run.capture --text ls }? }?`. Prefer a standard-library
operation to an external program when one exists: tool options differ between
implementations such as GNU and BusyBox.

## Collections and pipelines

`|>` passes a list or stream through stages and yields a `List`: `where .size > 1`,
`map .name`, `sort()`, `sort-by(desc: true) .date`, `take(n)`, `drop(n)`, `unique-by .id`
(`unique-by .` for plain values), `count()`, `sum()`, `all { .ok }`, `any { . > 8 }`,
`group-by .kind`, `fold(init) { |acc, x| ... }`. A stage block reads its item as `.`; name
it (`{ |row| ... }`) when nesting. `par-map(jobs: 3) { |x| ... }` runs at most 3 blocks at
once and keeps input order. Stage options are always named: `par-map(jobs: 3)`, never
`par-map(3)`. A map is no stream: pipe `m.values()`. Also: `[x.id for x in xs if x.ok]`,
`x in xs`, `xs[1..]`, `xs += [y]`, `m[k] = v`, `m.get(k) ?? 0` (`get` returns a `Result`,
never `null`; test presence with `k in m`), and `for {key, value} in m` in key order (the
names are exactly `key` and `value`; rename with `{key: sku, value: n}`). With
`settle: true` a failed `par-map` item yields its `Err` instead of ending the stage.

## Cleanup, retries, timeouts

`defer { ... }` runs when its block exits, failures included. `path.write_atomic(text)`
writes a temporary sibling and renames it into place. `retry [100ms, 200ms] on
(FetchError.Busy {..} | FetchError.Gone {..}) { fetch()? }` makes at most three attempts,
retries only matching errors, and yields a `Result`; without `on` it retries every
failure. The `on` pattern joins variant patterns with `|`; `is A or is B` does not
parse. Keep `on (` on the `retry` line; inside the parentheses the patterns may continue
across lines after each `|`. `--timeout=` stops a run form with `ProcessError.Timeout`.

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
