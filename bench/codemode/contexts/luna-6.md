# Writing XSH

XSH is a checked scripting language. `xsht check main.xsh` parses and type-checks the
whole program without running it; `xsh main.xsh -- ARGS...` checks it again and runs it.
A check error exits 2 and nothing runs; a runtime failure exits 3 with a traceback. Look
up exact signatures with `xsht api api:fs.walk`, `xsht api method:Path.write_atomic`,
`xsht api language:core`, or `xsht api search:WORDS`.

## Values

- `let` is immutable, `var` reassignable, `const` fixed at check time. Types are
  inferred; annotate parameters, empty collections and optionals:
  `var seen: List[Str] = []`, `var counts: Map[Int] = {}` (keys are `Str`),
  `var cursor: Str? = null`.
- Types: `Str Int Float Bool Duration Path Bytes List[T] Map[V] T?` and records
  `{name: Str, size: Int}`. Name a record type with `type Row = {...}` before putting it
  inside `List[...]`, `Map[...]` or `?`: `List[{a: Int}]` does not parse. Close a type argument
  with `]`: `List[Applied]`, never `List[Applied>`. Build records with
  `Row(name: "a", size: 1)` or `{name: n, size: 1}`; `{name, size}` puns locals.
  Both branches of an `if` must have the same type.
- A binding or parameter cannot take a standard module's name: `path`, `map`, `set`,
  `time`, `user`, `group`, `hash`, `bytes`, `json`, `fs`, `env` and `process` are taken
  (`xsht api summary` lists every module). Keywords are reserved as well: `stream`, `type`,
  `match`, `run`, `retry`, `loop` and `spawn` cannot name a binding either. `Command` and
  `Group` are built-in types, so `type Command = {...}` is an error. `type`, `error` and
  function declarations appear only at the top level, never inside a function.
- Nothing converts implicitly: `"8" + 1` is an error, `"8" as Int` converts or fails,
  `text.parse_int() ?? 0` falls back. `as` converts from `Str` only: format a
  number with `f"{n}"`, never `n as Str`.
- Booleans combine with `and`, `or` and prefix `!`: `if !done`,
  `!line.starts_with("#") and ok`. `not` appears only in `x not in xs`; `not done` does
  not parse. Mixing `and` with `or` needs parentheses: `a or (b and c)`.
- Parentheses that change nothing are a check error (`check.redundant-parens`): write
  `x += a + "\n"` and `if ok and id not in seen`, not `(a + "\n")` or `(id not in seen)`.
- `Str` has `byte_len()` and `count_chars()`, not `len()`; lists have `len()`.
  `"." in name` tests a substring (there is no `.contains`);
  `s.replace(" ", with: "_")` labels its second argument. A `Str` cannot be indexed:
  slice it by byte offset, `s[i..i + 1]`, or drop characters with `s.delete("0123456789")`. Loop over
  indices with `for i in range(n)`; `0..n` is only a slice bound, as in `xs[1..3]`.
- A closed choice is an enum written with a leading dot where the parameter's type is
  known: `archive.create(dest, root, entries, .Tar, collision: .Replace)`.
  `archive.Format.Tar` and `Format.Tar` do not resolve.
- Strings use double quotes only. `f"{expr}"` interpolates; plain `"..."` never does.
  Lists and records cannot appear in `f"..."`: use `xs.join(",")` or `json.encode(v)?`.
  `print` takes a literal, an f-string, `$name`, or a parenthesized expression such as
  `print (n + 1)`, never a bare name: `print id` and `eprint msg` are check errors even
  when the name is bound, so write `print $id` or `print f"{id}"`. `eprint` writes to
  standard error.
- Paths: `p"/etc/hosts"`, `fp"{dir}/{name}"`; methods include `read_text()`, `lines()`
  (a stream to loop over or pipe), `write(text)`, `write_atomic(text)`, `exists()`,
  `is_dir()`, `name()`, `parent()`, `remove()`, `readlink()`, `relative_to(base)`,
  `display()`. Durations: `100ms`, `2s`. Host queries return `Result`, predicates
  included: `if file.exists()? { ... }` or `file.is_dir() ?? false`, never
  `file.exists() == false`.

## Results and optionals

Anything that can fail returns `Result[T]`. `expr?` unwraps it or returns the error to
the caller; at top level a failure stops the script. `expr ?? fallback` recovers.
Apply `?`, `?.`, `??` and `Ok(x)`/`Err(e)` arms only to a call whose signature
(`xsht api method:NAME`) returns `Result[...]` or an optional; on a plain value they are
check errors. `Path.relative_to(base)` and `display()` are plain:
`entry.path.relative_to(root).display()`. A `pure` function and a `proc` declared `-> T`
return a plain `T` (a failure inside such a proc stops the script): call it bare. Leave
the return type off, `proc f(x: Int) { x + 1 }`, and callers get `Result[Int]`: `f(1)?`.
`try { ... }` and `try run ...` turn failures into a `Result` value. A call that can fail
already returns its `Result`: bind it without `try` (`let placed = svc.place(x)`, then
`match placed`); `try svc.place(x)` does not parse. Handle one with
`match r { Ok(v) => ..., Err(e) => ... }` (the catch-all arm is `else =>`, never `_ =>`),
test it with `r is Err(_)`, or bind it with
`guard let v = r else { continue }`. A `Result[Unit]` call in statement position fails
its function when it fails. Optionals: `x ?? d`, `if x != null { ... }` narrows `x`.

Declare failures as a family, `error FetchError = Busy | Gone(url: Str)`; construct
`FetchError.Busy("message")`, match `Err(FetchError.Busy {..})`, read `.message`.
`Error("...")` and `error.kind` were removed, and an error is not displayable:
`f"{error}"` is a check error, `f"{error.message}"` works. An
imported family is qualified, as in `Err(stock.StockError.Timeout {..})`. An `Err(e)` arm binds
`e` as `Error`, never as the family: a helper takes `e: Error` and matches inside
(`match e { FetchError.Busy {..} => ..., else => ... }`). `return` works
only inside a function; a script ends with `exit N`, also `exit 4 unless ok` or
`exit 4 when bad`; `exit 4 if bad` does not parse.

## External data

Decoded JSON has type `Any`. Validate it before use:
`json.read(path)?.require(Config)?` or `json.decode(text)?.require(List[Row])?`.
`.require` checks the whole value, allows extra object fields, and names the first
mismatch. `json.encode(v)?` writes compact JSON with record keys sorted.

## Functions and entry points

`pure f(x: Int) -> Int { ... }` cannot touch the host; `proc` can. The last expression is
the value, and a `proc` with a value tail and no declared
return type returns `Result[T]`. A script reads its arguments as the predeclared `args: List[Str]` (`let args = args` is a duplicate), or declares them:
`cli main(dir: Path, keep: Int = 3, dry_run = false) { ... }` parses
`[--keep N] [--dry-run] DIR` and exits 2 with usage text on bad input. `use stock` imports
`stock.xsh` from the script's directory (a script that calls `svc.NAME` starts with
`use svc`); its names are qualified, `stock.lookup(x)`.
Some library parameters take their label: `src.rename(to: dest)?`,
`csv.encode(rows, headers: true, columns: ["name", "id"])?`; passing one by position is
`check.named-arg`.

## Processes

There is no shell. A value is exactly one argument; words are never split or globbed.
Splice a list with `@name`, binding it first (`let argv = job.argv`, then `@argv`);
`@job.argv` is a check error.
Inside a command word `$name` interpolates even within quotes.

| Form | Result |
|---|---|
| `run cmd ...` | statement; fails on a nonzero exit |
| `run.text cmd ...` | stdout as `Str`; fails on a nonzero exit |
| `run.capture --text cmd ...` | `{status, stdout, stderr}`; fails only if it cannot start |
| `try run.capture --text cmd ...` | the same as a `Result`: unwrap it before `.stdout` |

To read output, use `run.capture --text` without `try`: it yields the record itself. Use
`out.status.ok` and `out.status.exit_code()?`. Options come first:
`run.text --timeout=2s --accept=[0, 1] grep -c x $file`. An option value is an
expression: `--timeout=limit`, not `--timeout=$limit`. Bind a run result with `let`
before using it in an expression. Scopes: `cd (dir) { ... }`, `env ({KEY: "v"}) { ... }`
(a `Map[Str]` works too), `tempdir dir { ... }` (removed afterwards). A `cd` or `env`
block used as a value yields a `Result` of its last expression:
`let out = cd (dir) { run.capture --text ls }?`. Prefer a standard-library operation to
an external program when one exists: tool options differ between implementations
such as GNU and BusyBox.

## Collections and pipelines

`|>` passes a list or stream through stages and yields a `List`: `where .size > 1`,
`map .name`, `sort()`, `sort-by(desc: true) .date`, `take(n)`, `drop(n)`,
`unique-by .id`, `count()`, `sum()`, `all { .ok }`, `any { . > 8 }`, `group-by .kind`,
`fold(init) { |acc, x| ... }`. A stage block reads its item as `.`; name it
(`{ |row| ... }`) when nesting. `par-map(jobs: 3) { |x| ... }` runs at most 3 blocks at
once and keeps input order. Stage options are always named: `par-map(jobs: 3)`, never
`par-map(3)`. Also: `[x.id for x in xs if x.ok]`, `x in xs`, `xs[1..]`,
`xs += [y]`, `m[k] = v`, `m.get(k) ?? 0` (`get`
returns a `Result`, never `null`; test presence with `k in m`), and `for {key, value} in m` in key order (the names are exactly `key` and `value`; rename
with `{key: sku, value: n}`).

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

## Example

```xsh
type Host = {name: Str, port: Int}

pure label(host: Host) -> Str {
  f"{host.name}:{host.port}"
}

let raw = json.decode("""[{"name": "web", "port": 80}, {"name": "db", "port": "5432"}]""")?
match raw.require(List[Host]) {
  Ok(hosts) => print f"{hosts.len()} hosts"
  Err(error) => print f"rejected: {error.message}"
}

tempdir dir {
  let file = fp"{dir}/hosts.txt"
  file.write_atomic("web 80\nmail 25\n\ndb 5432\n")
  var hosts: List[Host] = []
  for line in file.lines()? {
    let fields = line.fields()
    if fields.len() == 2 {
      hosts += [Host(name: fields[0], port: fields[1] as Int)]
    }
  }

  let labels = [label(h) for h in hosts |> sort-by .port]
  let listed = run.text printf "%s\n" @labels
  print (listed.trim())
  print (json.encode(hosts |> where .port < 1000 |> map .name)?)
}
```

```text
rejected: schema check failed at $[1].port: expected Int, found Str
mail:25
web:80
db:5432
["web","mail"]
```
