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

If you are porting Python, start with the [Python-to-XSH porting guide](python-porting-guide.md).

## Values

- `let` is immutable, `var` reassignable, `const` fixed at check time; a top-level
  `const` whose value needs the running program, such as `const home = env.get("HOME")`,
  is an immutable runtime binding like `let`. Types are inferred; annotate parameters, empty collections and optionals:
  `var seen: List[Str] = []`, `var counts: Map[Int] = {}` (keys are `Str`),
  `var cursor: Str? = null`, or `var cursor: Str?`, which starts as `null`; any other
  binding needs its value.
- Types: `Str Int Float Bool Duration Path Bytes List[T] Map[V] T?` and records
  `{name: Str, size: Int}`. Name a record type with `type Row = {...}` before putting it
  inside `List[...]`, `Map[...]` or `?`: `List[{a: Int}]` does not parse. Build records
  with `Row(name: "a", size: 1)` or `{name: n, size: 1}`; `{name, size}` puns locals.
  Both branches of an `if` must have the same type. Type arguments may also be written in
  angle brackets, `List<Str>`, `Map<List<Int>>`, `Result<T>`, with the same meaning. In a
  binding's, a declared function's or a `type` alias's type, `>` may close a `[`:
  `List[Row>` is `List[Row]`; after `as` or `is` close with `]`.
  A `type` may reuse a standard type name such as `Group`, `User`, `Command` or `Status`;
  in that module the name means yours.
- A binding or parameter may take a standard module's name, such as `path` or `csv`;
  in its scope the name means the binding, so `path.name()` calls the value's method.
  A proc, pure or stream may too (`proc process(...)`): a call or value read of the name
  means the function, and `process.member` still reads the module.
- `run`, `stream`, `type`, `match`, `retry`, `loop` and `spawn` may name a binding,
  parameter, pattern or assignment target (`let run = ...`, `Ok(run) =>`, `run += 1`). A use is a name when a
  closing bracket, `,`, `;`, a line end, `.field`, `[i]`, `?`, `??`, `|>`, `==`, `!=`, `<`, `>`,
  `<=`, `>=`, `+`, `*`, `%`, `and` or `or` follows; otherwise the keyword form is read:
  `run.text ...`, `retry [...]`, `loop {`, `match x {`.
- Nothing converts implicitly: `"8" + 1` is an error, `"8" as Int` converts or fails,
  `text.parse_int() ?? 0` falls back. An optional operand converts too: `s as Path` with
  `s: Str?` fails with a `schema` error on `null`.
- Comments start with `#`, or with `//` at the start of a line or after a space
  (`https://x` glued to a word stays a word); `xsht fmt` writes them as `#`.
- Parentheses that change nothing are a lint warning (`check.redundant-parens`): prefer
  `x += a + "\n"` and `if ok and id not in seen` to `(a + "\n")` or `(id not in seen)`.
  `()` is the Unit value: `Ok(_) => ()`. A Bool expression alone as a statement, such as a
  call `mark(x)` that returns `Bool`, runs and drops its value; `xsht lint` warns
  (`check.bool-statement`) in case `assert` was meant.
  `and` binds tighter than `or`; `xsht lint` suggests `(a and b) or c` for `a and b or c`.
- `Str` has `byte_len()` and `count_chars()`, not `len()`; lists have `len()`. Loop over
  indices with `for i in range(n)`; `0..n` is only a slice bound, as in `xs[1..3]`.
- A closed choice is an enum written with a leading dot where the parameter's type is
  known: `archive.create(dest, root, entries, .Tar, collision: .Replace)`.
  `archive.Format.Tar` and `Format.Tar` do not resolve.
- Strings use double quotes only. `f"{expr}"` interpolates; plain `"..."` never does.
  Lists and records cannot appear in `f"..."`: use `xs.join(",")` or `json.encode(v)?`.
  An optional `x` in `f"{x}"` or `fp"{x}"` displays its value; `null` stops the script.
  `print` takes a literal, an f-string, a name or field path of a bound value (`print n`,
  `print row.size`, also `$n`), or a parenthesized expression such as `print (n + 1)`;
  an unbound bare word prints as itself. `eprint` writes to standard error. An Optional
  prints its value and, like an f-string interpolation, stops with a display-conversion
  error on `null`.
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
`try { ... }`, `try run ...` and `try expr` turn failures into a `Result` value:
`let r = try read_page(n)` is the call's `Result`, `try "8" as Int` a `Result[Int]`. Handle one with
`match r { Ok(v) => ..., Err(e) => ... }` (the catch-all arm is `else =>` or `_ =>`),
test it with `r is Err(_)`, or bind it with
`guard let v = r else { continue }`. A `Result[Unit]` call in statement position fails
its function when it fails. `?` works in any function or block, `pure` ones included;
without a `Result` return the failure fails the function as such a statement does. A
field or method of a `Result` unwraps it as `?` would: `let out = cd (dir) { run.capture
--text ls }` then `out.stdout`. On a value that cannot fail, `v?` is `v`, `v?.f` is `v.f`,
`v ?? d` is `v`, and `match v { Ok(x) => ..., Err(e) => ... }` takes the `Ok` arm. Optionals: `x ?? d`, `if x != null { ... }` narrows `x`.

Declare failures as a family, `error FetchError = Busy | Gone(url: Str)`; construct
`FetchError.Busy("message")`, match `Err(FetchError.Busy {..})`, read `.message`. A
value-producing `match` covers every case; `Err(other) => Err(other)?` re-raises the rest. An
imported family is qualified, as in `Err(stock.StockError.Timeout {..})`. `return` works
only inside a function; a script ends with `exit N`, also `exit 4 unless ok`. `if` after
`exit N`, `fail MSG`, `return VALUE`, `break VALUE` or `continue` guards it like `when`
(`exit 1 if failed`); after a bare `return` or `break` it begins the value, so write
`return when done`.

## External data

Decoded JSON has type `Any`. Validate it before use:
`json.read(path)?.require(Config)?` or `json.decode(text)?.require(List[Row])?`.
`.require` checks the whole value, allows extra object fields, and names the first
mismatch. `json.encode(v)?` writes compact JSON with record keys sorted.

## Functions and entry points

`pure f(x: Int) -> Int { ... }` cannot touch the host; `proc` can. The last expression is
the value, and a `proc` with a value tail returns `Result[T]`. A script reads its
arguments as `args: List[Str]`, or declares them:
`cli main(dir: Path, keep: Int = 3, dry_run = false) { ... }` parses
`[--keep N] [--dry-run] DIR` and exits 2 with usage text on bad input. `use stock` imports
`stock.xsh` from the script's directory; its names are qualified, `stock.lookup(x)`.

## Processes

There is no shell. A value is exactly one argument; words are never split or globbed.
Splice a list with `@name`, binding it first (`let argv = job.argv`, then `@argv`).
Inside a command word `$name` interpolates even within quotes.

| Form | Result |
|---|---|
| `run cmd ...` | statement; fails on a nonzero exit |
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
`fold(init) { |acc, x| ... }`. `map .trim` on an item that is not a record calls its
zero-argument method, as `map .trim()`. A stage block reads its item as `.`; name it
(`{ |row| ... }`) when nesting. `par-map(jobs: 3) { |x| ... }` runs at most 3 blocks at
once and keeps input order. Stage options are always named: `par-map(jobs: 3)`, never
`par-map(3)`. Also: `[x.id for x in xs if x.ok]`, `x in xs`, `xs[1..]`,
`xs += [y]`, `m[k] = v`, `m.get(k) ?? 0`, and `for {key, value} in m` or `for (k, v) in m`
in key order.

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

## Example

```xsh
{{.guide.hosts.source}}
```

```text
{{.guide.hosts.output}}
```
