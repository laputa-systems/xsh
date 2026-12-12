# XSH Language Reference

This is the contract for XSH: what a script author can rely on and what an
implementation must preserve. It describes observable behavior, not how the
current implementation achieves it. When behavior changes, this file changes
first or in the same change.

Related documents:

- `docs/user-tour.md` explains why XSH exists and teaches it by example; read it first.
- `docs/DESIGN.md` records the design taste behind new syntax; it is not a contract.
- `docs/SPEC-INTERACTIVE.md` is the contract for the interactive shell `xshi`.
  Its interactive implementation requires the `laputa-asterinas` feature of
  the `xshi` crate. It does not change how `.xsh` files parse, check, or run.
- `docs/reference/stdlib.md` is the generated index of standard modules,
  methods, and records. `xsht api` answers the same questions with full
  signatures and details. `docs/reference/cli.md` and
  `docs/reference/lints.md` are the generated command help and lint catalog.

Diagnostic codes such as `check.bool-statement` are quoted where they help
locate a rule; `xsht lint` and `xsht check` report the complete set.

## 1. Design

XSH is a language for system glue: scripts that orchestrate processes, files,
paths, byte streams, structured data, and host state. It keeps the shell's
composition model and replaces its semantics.

- **Explicit boundaries.** Nothing crosses into a subprocess, the filesystem,
  or the environment without a visible form. `run` starts a process, `@xs`
  splices a list into argv, `${expr}` interpolates one value into a command
  word, `?` propagates an error. Command words are never split, globbed, or expanded.
- **Types without ceremony.** Every value has a type. Locals infer their types;
  annotations appear at module, function, and data boundaries.
- **Results, not exceptions.** Fallibility is part of a signature. A failure
  leaves a function only through a form that is visible at the site: the `?`
  operator; an `assert`, a `fail`, or a `run` form whose command fails, unless
  `try` or `run.status` captures it; a conversion `value as T` that fails; and
  a `Result` in a control position, where it cannot be a value, which is a
  statement-position `Result[Unit]` or a `Result[Bool]` condition. Nothing
  else propagates: a `Result` in a binding, an argument, an operand, or a
  return is data and needs `?`, whatever type the context expects.
- **Effects are tracked.** Pure functions cannot touch the host. Procs infer
  which host effects they use; a declared clause is a checked upper bound.
- **Predictable execution.** Evaluation order is source order. The concurrency
  units are host processes and bounded stream stages; there are no futures,
  asynchronous callbacks, event loops, or green threads.
- **Methods first.** Operations on a value are methods (`xs.len()`,
  `p.read_text()`). Module functions exist where there is no natural receiver,
  such as `map.empty()` or `regex.compile(...)`.
- **Greppable.** No sigil changes meaning by context, and there are no
  implicit coercions. A call to `f` is found by searching for `f(`.
- **Traceable.** Every run can produce a structured trace of processes, scopes,
  calls, and failures anchored to source spans.

## 2. Source And Lexical Structure

### 2.1 Source files and diagnostics

Source files are UTF-8; invalid UTF-8 is a source-loading error. `\n` and
`\r\n` both end a line. Spans are byte ranges; diagnostics render one-based
line and column numbers, with columns counted in Unicode scalar values.
Every diagnostic from loading, parsing, checking, linting, or evaluation
carries a source span when one exists, and human and machine output render the
same diagnostic value.

Human source excerpts and their marker columns occupy at most 160 Unicode
scalar values, including indentation and clipping ellipses. The window stays
near the label; an ellipsis marks omitted source or an extended marker.
Diagnostic messages, absolute line/column locations, machine spans, and fix
spans retain their full values. Plain and colored output use the same window.

A source file may nest constructs at most 128 levels deep, counting every
expression, statement, block, pattern, type, and destructuring target that
encloses a piece of source, each operand of a prefix or binary operator, and each `.name`, call,
or index applied to a value; interpolations count on from the string they are
written in, and the stages of one pipeline share a level. The construct that
would be level 129 is reported as `parse.nesting-depth` and nothing after it
is parsed. Checking, lowering, and evaluation are sized for this bound, so
deeply nested source is a diagnostic instead of a stack overflow; bind an
inner part with `let` or move it into a function.

### 2.2 Comments and documentation

`#` starts a comment that runs to the end of the line, outside strings. A
comment may stand on its own line or follow a complete statement.

`##!` starts a module documentation block and `##` starts a declaration
documentation block; consecutive lines with the same prefix form one block. A
module that exports anything must begin with one `##!` block, and every
`export` must be immediately preceded by a `##` block. Ordinary `#` comment
lines may sit between the block and its declaration; a blank line may not. A
`##` block that does not attach to an export, or a second `##!` block, is an
error.

### 2.3 Keywords

Reserved keywords:

```text
and assert atomically backoff break const continue defer else enum errdefer
every export false for guard if in let loop match not null or proc pure retry
return run spawn stream true try type unless until use var wait when while with
within yield
```

`not` appears only in the binary operator `not in`; unary negation is `!`.
`with` begins the resource scope (10.4); an `else` handler after its body is
`parse.with-handler`. `wait until ... within ... every` and `backoff` (8.6,
8.8), `atomically replace` (8.7), and `within` (10.4) are the forms of the
words `until`, `every`, `backoff`, `atomically`, and `within`, which no
binding, parameter, or function may be named. They stay usable as record
labels and after a `.`: `{within: 5s}` and `cfg.until`.

Contextual words keep their special meaning only in their syntactic position
and remain ordinary identifiers elsewhere. They are the one documented
exception to reserving a word everywhere or nowhere: each is a common name
that reserving would break across the corpus (`at`, `ctx`, `exact`, `fail`,
`optional`, `as`, `on`, `replace`, `collect`, `without`, `exit`, `tempdir`,
`nominal`), or a name that a form needs beside the language's own
vocabulary (`cli`, `error`, `test`), and the stage names after `|>` cannot be
reserved without new syntax:

- declaration heads: `cli NAME(...)`, `error NAME = ...`, `test NAME {`, and
  `on SIGNAL` (12.2) at the start of a statement, `nominal` directly before
  `type` (4.7), `exact` directly before `module` and `optional` before a
  contract entry (4.9);
- statement heads: `fail` (8.6) and `exit` (8.9) followed on the same line by
  their operand, `without EFFECT, ... {` (9.6), `tempdir NAME {` and the `at`
  of `tempdir NAME at PATH {` (10.4), `ctx MESSAGE {` (8.8), and the
  `replace` that follows `atomically` and the `as` that ends its destination
  (8.7);
- operators and clauses: `as` between a value and a type, where it is the
  conversion operator (6.11), `is` in a pattern test, and `on (PATTERN)` of a
  `retry` (8.8);
- `collect` directly before the `{` of a `collect` expression (6.9);
- the stage names after `|>`: a stage that begins with a stage name is a
  stream stage, and any other stage is an expression (13.3);
- the core commands `print` and `eprint`, and the scope heads `cd (PATH) {` and
  `env (OVERLAY) {` (10.4), where `env` is also the standard module;
- `repeat` and `times`, read only to report `parse.repeat-statement` for a
  removed `repeat N times { }`.

Builtin type and constructor names:

```text
Any Bool Bytes Command Digest Duration Err Error Float Int List Map Module Null
Ok Path ProcessError ProcessHandle Proc Pure Record Regex Result Status Str
Stream UInt Union Unit
```

### 2.4 Identifiers and reserved names

Expression identifiers match `[A-Za-z_][A-Za-z0-9_]*`. Proc names and module
path segments may also contain `-` after the first character. A hyphenated
final module segment requires an `as` alias (`check.hyphenated-module-alias`).

Standard module names are reserved in binding and alias positions, so a module
namespace cannot be shadowed. Two names are exceptions:

- `args` is the predeclared script-argument list. Nested scopes may declare
  their own `args`; the root binding stays the script arguments.
- `error` is the conventional name for an error payload (`Err(error)`), so it
  may be bound anywhere. A call written `error.fail(...)` or
  `error.failure(...)` names the module function even where `error` is bound.

A type or `error` declaration may not take the name of a builtin error
family such as `NetError` or `ProcessError` (`check.duplicate-name`): the builtin family
takes precedence wherever the name resolves, so the declaration could never
be named.

Record destructuring may bind fields named like modules, because standard
records commonly have fields such as `path`.

Field labels in record literals, schemas, member access, patterns, and named
arguments may be keywords (`{type: "file"}`, `entry.type`). Such labels need an
explicit value or a renamed binding; keywords never become variables through
shorthand or punning.

### 2.5 Statement terminators and line continuation

A newline or `;` ends a statement. An expression continues onto a following
line, after any blank or comment lines, only when that line begins with one of
the continuation tokens listed in the
[grammar reference](reference/grammar.md#line-continuation) (`.name`, `|>`,
and the binary operators other than `-` and `/`), none of which can begin a
statement.

So a line never silently extends the previous one: a line beginning with `-`
(negation) or `is` starts a new statement. Inside an item expression, which cannot begin such a line, `.name`
is always postfix. A line that ends with a binary operator or `is`, or inside
an open bracket, also continues; so to split around `-` or `/`, leave the
operator at the end of the first line. `else` is not a continuation token:
it must follow the `}` of its `if` on the same line, and an `else` that starts
a line is `parse.detached-else`.

```xsh
{{.spec.line_continuation.source}}
```

**Command continuation.** A command, and only a command, also continues when
a line ends with `\`. The backslash follows whitespace and is the last
character of its line; it and the line break then read as the whitespace
between two parts of the command, so the next line supplies more of it:
arguments, `run` options and environment assignments, redirections, the `|`
of a byte pipeline, or the trailing `?`. The first
word of the command (`print`, `run`, `run.capture --text`) stays on the first
line.

```xsh
{{.spec.command_continuation.source}}
```

A comment runs to the end of its line, so only the last line of a continued
command can carry one. Every other backslash outside a string is an error:

- A `\` followed by anything but the line break, including a space or a
  comment, or written directly after a word, is `lex.unexpected-character`.
  A continuation never joins two halves of one word.
- A `\` with nothing of the command after it (a blank line, a comment line,
  `}`, or the end of the file), inside an expression (including a
  parenthesized typed argument), or after anything that is not a command is
  `parse.line-continuation`. Expressions continue only by the rules above.

Inside a quoted word a backslash begins an escape (2.6), never a
continuation; `"a\` at the end of a line is `lex.invalid-escape`.

### 2.6 Literals

**Strings.** `"..."` supports the escapes `\\`, `\"`, `\$`, `\n`, `\r`,
`\t`, `\0`, `\xNN`, and `\u{HEX}`, and must decode to valid UTF-8. Any other
escape, including a backslash before a line end, is `lex.invalid-escape`; a
string still open at the end of input, even just after a backslash, is
`lex.unterminated-string`. Raw strings
`r"..."` decode no escapes. Expression strings never interpolate: `"$name"` is
literal text (`lint.dollar-in-expression-string` warns when it names a
binding).

**Display strings.** `f"..."`, `f"""..."""`, and `fp"..."` interpolate
`{expr}` using display conversion. The ordinary expression parser reads each
interpolation up to its matching `}`, so nested strings and f-strings (even
with the same quote), record and map literals, blocks, named arguments, and
slices all work inside: `f"{if ok { "yes" } else { "no" {{"}}"}}"`,
`f"{m["k"]}"`, `f"{f(width: 4)}"`. Command words keep `${expr}` and `$name`.

- **Braces.** `{{"{{"}}` and `{{"}}"}}` write literal braces; `\{` is not an escape. A
  lone `}` in text, an unclosed `{`, and an empty or whitespace-only `{}` are
  errors. Because `{{"{{"}}` is always an escape, an expression that begins with
  `{` is set off by a space: `f"{ {a: 1}.a }"`. Inside an expression `{{"}}"}}` is
  just two closing braces.
- **Width.** `{expr:>N}` right-aligns, `{expr:<N}` left-aligns, and
  `{expr:0N}` zero-pads to at least `N` characters (`N >= 1`). An expression
  never contains a bare top-level `:` (named arguments and entries are
  bracketed, slices use `..`), so the spec starts exactly where the
  expression ends; anything else after that `:` is an error. There are no
  other format specs, conversions, or debug forms.
- **Dollar signs.** `$` is ordinary text: `f"costs $5"`. `${` is an error
  (write `{expr}`, or `${{"{{"}}` for a literal `${`), and so is `$name` when `name`
  is a binding in scope (write `{name}`, or `\$` for a literal dollar sign).
- **Restrictions.** An interpolation contains no comments, and in a
  single-line `f"..."` no line breaks; a block `f"""..."""` may break lines
  inside braces.
- **Enums.** A Str-backed enum value displays as its wire string (4.8), so
  `f"{level}"` is the text JSON encoding writes for it, and `{level:>6}` pads
  that text. An enum without wire strings is not displayable
  (`check.display-conversion`). A generic operand that is displayed is checked
  only against the ordinary display types, so a Str-backed enum there is
  `check.type-mismatch`; convert the enum at the call site.

A plain `"..."` or `p"..."` whose `{name}` or `{name.field}` names a binding in
scope is probably missing its prefix; `lint.missing-f-prefix` warns and adds
`f` or `fp`.

**Triple-quoted strings.** `"""..."""`, `r"""..."""`, and `f"""..."""` may
span lines. When the opening delimiter is immediately followed by a line break
and the closing delimiter stands alone on its line, the literal uses block
layout: the opening and closing line breaks are removed, and the closing
delimiter's exact indentation is removed from every nonblank content line. A
content line without that indentation is an error. Whitespace-only lines lose
as much of the margin as they have. Internal line endings are kept exactly;
there is no implicit trailing newline. Layout is removed before escapes and
interpolation, and inserted values are never reindented. Any other triple
literal keeps its text exactly.

```xsh
{{.spec.multiline_fstring.source}}
```

**Bytes.** `b"..."` produces `Bytes` and supports the string escapes except
`\u{...}`.

**Regex.** `rx"..."` and `rx"""..."""` produce a compiled `Regex`. Contents are
passed to the regex engine unchanged (no escapes, no interpolation). Each
literal is validated when the program is prepared, including unreachable ones,
so an invalid pattern is a check-time error. Use `regex.compile(text)` for
patterns built at runtime.

**Paths.** `p"..."` produces a `Path` and supports string escapes but no
interpolation; an unescaped `${` in a `p` literal is an error. `fp"..."`
interpolates `{expr}` like `f"..."`: `Path` fragments contribute their native
bytes and other values their UTF-8 display text. `p"..."` is the only path
literal:

```xsh
{{.spec.path_literals.source}}
```

A token that begins with `/`, `./`, or `../` in expression position is
`parse.bare-path-literal`, reported with the `p"..."` line to write:

```xsh
{{.spec.bare_path_literal.source}}
```

A word of a command, such as `ls /var/log` or `run ./configure`, is a word and
not a literal.

**Globs.** `g"..."` expands against the current directory and produces
`List[Path]`. Globbing requires the `fs` effect and is not allowed in pure
functions. Inferred effects include `fs` when the body expands a glob. A glob
literal and the methods `Path.glob` and `Path.rglob` (15)
are the only things that glob; every other string, word, and path is taken
literally.

**Environment strings.** `e"NAME"` reads the environment variable `NAME` as
`Result[Str]` (10.5), and `e"NAME" = value` sets it. The contents are one
identifier, `[A-Za-z_][A-Za-z0-9_]*`, written on one line: there are no escapes,
no interpolation, and no triple-quoted form (`parse.env-string-name`). A brace
is reported as attempted interpolation; read a computed name with
`env.get(name)`. Identifiers are the names `env ({NAME: value}) { ... }` can set, so
one spelling both reads and sets a variable.

**Numbers.** Integer literals are decimal or octal (`0o755`); a leading `-` is
unary minus. Float literals need a digit after the decimal point or an
exponent: `1.0`, `0.25`, `1.5e6`, `10e-3`.

**Durations.** A decimal integer followed immediately by `ms`, `s`, `m`, or
`h`: `250ms`, `30s`, `2h`.

**Sizes.** A decimal integer followed immediately by `KiB`, `MiB`, `GiB`,
`KB`, `MB`, or `GB` is an integer literal that counts bytes: `4KiB` is `4096`
and `64MB` is `64000000`. Binary units are powers of 1024 and decimal units
powers of 1000. Like a duration, a size has no fractional form (write
`1536KiB`, not `1.5MiB`) and no space before its unit, and a unit that runs
on into more letters is not one (`1KBps`). The literal has type `UInt` (4.2).

## 3. Programs And Modules

### 3.1 Scripts

A script's top-level statements run in order. Top-level code may run commands,
mutate `var` bindings, and use control flow. `return` outside a callable is an
error (`check.return-outside-callable`). Declarations (`use`, `export`,
`type`, `enum`, `error`, `proc`, `pure`, `stream`) occur only at the top level
of a script or module; inside a callable body or any block they are
`check.nested-declaration`. A local `const` remains valid in bodies.

Declarations are visible throughout their script or module, including the
statements before them: a `proc`, `pure`, `stream`, `type`, `enum`, or `error`
can be called, constructed, or matched above the line that declares it. A
callable body resolves the top-level bindings declared before the callable. A
call that reads such a binding before the statement that initializes it has run
is a runtime failure (`runtime.error`, exit `3`).

A script's exit status is chosen as follows:

- A final top-level `Int` or `UInt` value in `0..=255` becomes the exit status.
- `exit status` exits immediately with `status` (see 8.9).
- A top-level `?` on `Err`, or any uncaught runtime failure, prints a traceback
  and exits `3`.
- Otherwise the script exits `0`.

Before a script runs, `xsh` prepares it: it loads the script and its modules,
then checks, lowers, and verifies the program. A prepared program is kept in a
per-user cache and reused only when the runtime build, the path and contents
of every source file, each `use` resolution, and the selected entry are all
unchanged. A reused program is verified again before it runs and behaves
exactly like a freshly prepared one, with the same output, diagnostics,
tracebacks, and exit status. A program with errors is never cached. An entry
that is damaged, unreadable, owned by another user, writable by group or
others, or linked under more than one name is ignored and the script is
prepared again.

A module loaded at run time with `module.load` is
still read and parsed on each load. The lowered program of a module that loads
is reused from the same cache under the same conditions, and a reused module may
skip checking. A module that fails to read, parse or check is never stored. A
stored module whose initialization fails reports the same error at the same
load site on every load.

The cache directory is `XSH_PREPARED_CACHE` when it holds an absolute path,
otherwise `xsh/prepared` under `XDG_CACHE_HOME` (when absolute) or under
`~/.cache`, and `~/Library/Caches/xsh/prepared` on macOS. Any other value of
`XSH_PREPARED_CACHE`, such as `off`, turns the cache off. `xsh` creates the
directory with mode `0700` and never reads or writes a cache directory that
is a symbolic link, is owned by another user, or grants group or others any
access. Its parent directories are not checked. Removing files from the cache
directory touches only names `xsh` generates there. A default location under
`HOME` requires an existing home directory. If it is missing, `xsh` skips
the cache and leaves the home path absent.

When `XSH_PREPARED_CACHE_RECEIPT` holds an absolute path, `xsh` appends one
JSON line to that file as the run finishes, saying what the cache actually did:
`{"receipt":"xsh-prepared-cache","version":1,"pid":…,"policy":…,"entry":{"lookup":…,"store":…},"modules":{…},"units":{…}}`.
`policy` is `default` (setting unset), `directory` (an absolute setting) or
`off`. The entry `lookup` is `disabled` (no cache was used), `hit` (a stored
program ran), `miss` (no stored program matched, including a stored source
list whose files have since changed), `rejected` (a stored entry was damaged
or failed validation and the program was prepared again) or
`unreached` (the run ended before preparation). The entry `store` is `none`
(nothing to store), `stored`, `store_failed` (the directory or file could not
be written) or `store_declined` (the program is not cacheable, for example
because it has errors). `modules` counts the `module.load` preparations of the
run under the same names, where `hit` reused the image with its checked
interface and `hit_checked` reused the image but checked the module again.
`units` counts how those preparations obtained the shared program of an
imported module that has no module state: `shared` (already verified by this
process), `hit` (verified from a stored unit image) or `built` (checked and
lowered by this process), with the store outcomes of the built ones.
Loads that fail are not counted. The file is created with mode `0600`; an
existing file must be a regular file of the same user that grants group and
others no access. A relative path, a path inside the cache directory, or a
file that cannot be written yields no receipt and no diagnostic: requesting a
receipt never changes the run, its output, its exit status, or what the cache
reads and writes. Child `xsh` processes that inherit the variable append their
own lines; a process that replaces itself with `exec` writes none.

### 3.2 Script arguments, `main`, and `cli main`

Ordinary script arguments are available as the immutable `args: List[Str]`.
Text entry points reject invalid UTF-8 arguments with status `2` before
executing script code. Source loading and checking can precede that rejection.
Launcher options and script operands remain UTF-8. `Path` values built inside
a script can carry arbitrary bytes to child processes.

A sole rest parameter in `proc main(...argv: List[Bytes])` opts the entry
script into raw argument bytes. In that entry context, immutable `args` also
has type `List[Bytes]`, including in imported modules. Local or imported type
aliases resolving to `List[Bytes]` retain the same entry semantics. Empty arguments and
option-like arguments retain their original bytes. Decode text explicitly
with `.utf8()` and construct byte paths with `Path.parse_bytes`; there is no
lossy decoding. Fixed or mixed byte parameters and `cli main` do not opt into
this entry form.

If the entry script defines a top-level `proc main` and the last top-level
statement does not call it, `main` is called with the script arguments after
all other top-level statements finish. Arguments bind positionally; a rest
parameter collects the remainder, so the usual form is
`proc main(...argv: List[Str])`. Apart from the sole byte rest entry form, a
`main` whose required parameter is neither `Str` nor `Path` can never bind an
argument and is reported at check time.

`process.script_path()` returns the script operand of the running `xsh`
exactly as it was passed, relative or absolute and never symlink-resolved, so
an applet installed as a symlink alias sees its own name.

`cli main(parameters) [effects] -> Return { ... }` declares a typed command-line
entry instead:

```xsh
{{.spec.cli_main.source}}
```

- Required parameters are positional operands, in order. Parameters with
  defaults are options named in kebab case (`dry_run` becomes `--dry-run`). A
  final rest parameter of type `List[Str]` or `List[Path]` receives the
  remaining operands. Required positional parameters come before defaulted ones.
- Parameter types may be `Str`, `Int`, `UInt`, `Bool`, `Path`, or `Duration`,
  or aliases of them. `Bool` options accept a bare switch or an explicit value.
  Defaulted `List` options append repeated occurrences.
- A default is a constant or any other expression. Reading a constant runs no
  code, and help shows its value. A *computed* default (`repo: Path =
  default_repo()`) is the entry's own parameter default (9.1): it is checked
  against the parameter's type, its effects are charged to the entry, and it
  is evaluated only when the command line does not give the option, after the
  command line is parsed and the top-level statements have run, immediately
  before the body. Its failure is an ordinary failure of the script. Help
  shows its source text and does not evaluate it.
- `-h` and `--help` print generated help (types, defaults, and doc comments)
  and exit `0`. Unknown or duplicate options and malformed values print usage
  and exit `2`. Both happen before any top-level statement or module
  initializer runs.
- `cli main` is not callable or exportable, appears only at the entry script's
  top level, and cannot coexist with `proc main`. A `cli` entry in an imported
  module is a check error (`check.cli-entry`). `cli NAME(...)` with any other
  name is `parse.cli-entry-name`; write `cli main(...)`, or `cli main NAME(...)`
  for a subcommand.

A script with several commands declares one entry per command, each named by a
subcommand path after `main`:

```xsh
{{.spec.cli_subcommands.source}}
```

- Each entry is a `cli main` in every respect above: its own positionals,
  options, defaults, effects, doc comment, and generated help.
- A path word is an identifier, typed on the command line in kebab case as
  options are (`sync_all` is `sync-all`). A keyword cannot be a path word.
- The leading arguments select the entry: words are read while they continue
  a declared path, and the rest of the command line is parsed by the entry
  reached (`tool repo check --repo /srv`).
- `-h` or `--help` in place of a path word prints a listing of the entries
  under the words read so far, each with the first line of its doc comment,
  and exits `0`; at the top it starts with the script's module doc comment. A
  missing or unknown word prints the same listing after the error and exits
  `2`. As for a single entry, this happens before any top-level statement
  runs.
- Two entries cannot have the same path. An entry may prefix another entry
  only when it takes no parameters or one rest `List[Str]`. `help` remains a
  reserved path word. Invalid declarations are `check.cli-entry`.
- An exact group invocation runs its entry body. Declared child paths take
  precedence over their parent. If no child matches, the nearest declared
  parent with a rest parameter receives the unmatched raw words, including
  option-like words, without leaf option parsing. The body can report a typed
  domain error. A parameterless parent rejects unknown words with generated
  usage. Groups without a declared entry retain the missing/unknown-word
  behavior above.
- A command tree consumes one leading `--` before selecting its path. A single
  flat entry keeps ordinary `--` end-of-options parsing.

An entry script can put `# xsh: selected-cli` in its leading comments to opt into
selected-command preparation in `xsh`. All command signatures are checked and
the same argument parser selects the entry. With an independently checkable
interface, `xsh` then checks the selected body, its imports and their complete
dependencies. Imports used solely by other command bodies are eligible for
omission, including their load-time `let` initializers. Retained `use`
statements keep their order. A shared dependency initializes when it is first
reached through a retained import, so omitting an earlier import can move its
initialization later. Put initialization required by several commands in a
module those commands actually reference.

Use `xsht check SCRIPT` to check the complete source, including the bodies
and imports of all commands. Selected preparation requires a script with only
`use`, `const`, `type`, `error`, and `cli main` declarations at the top level.
It uses complete preparation when an interface declaration, including a
parameter default, depends on an import, or when the arguments cannot select
a command. The declared-help path still applies.

An entry may attach literal metadata after its signature, effects and return
annotation:

```xsh
cli main repo build(input: Path, store: Path, jobs: Int = 4, roots: List[Str] = []) with {
  name: "pm repo build",
  help: "usage: pm repo build PLAN --store STORE [-j N|--jobs N]",
  parameters: {
    input: {form: "PLAN"},
    store: {form: "--store STORE"},
    jobs: {form: "-j --jobs N", min: 1},
    roots: {form: "--root PACKAGE"},
  },
} {
  print $input $store $jobs $roots
}
```

The complete optional fields are `name: Str`, `help: Str`, and `parameters`, a
record keyed by signature parameter names. Each parameter record accepts only
`form: Str` and `min: Int`. Metadata is compile-time literal data, including
references to constants; it executes no code. Unknown fields or parameters,
malformed forms, duplicate aliases, unsupported constraints and constant defaults
below a minimum fail checking.

A `form` explicitly names a positional metavar or option aliases followed by a
metavar. Explicit forms accept only their declared aliases. Each short alias has
one ASCII letter. Types and defaults still come
from the signature. An option without a default is required; `List` supplies
repeated collection. Required named options may follow defaulted parameters.
`min` constrains every resolved integer argument and every element of an integer
list, including computed defaults. Bound arguments are checked after defaults
resolve and before the body. A minimum violation prints usage and exits `2`;
computed defaults may already have performed their declared effects. Explicit forms display their declared
spelling without inferred type/default descriptions; unmodified parameters keep
generated descriptions. `name` replaces the complete displayed command name for
that entry only.

A custom `help` replaces a leaf's help only when its sole argument is `-h`,
`--help` or `help`. Mixed leaf arguments retain strict generated help. On a
group, any of those words in the next path position prints its custom help and
ignores later words. Help exits `0` before initializers and computed defaults.
Missing or malformed leaf arguments keep strict usage and status `2`; errors
raised by entry bodies keep their ordinary error family and exit status.

An exact command path followed by a single custom-help word requests the
declared interface. A declarative entry file containing only imports, local
constants, type and error declarations, and CLI entries can answer from its
local declarations. The runner parses the whole entry file and checks the
local signatures, defaults and metadata before printing the declared text.
Implementation diagnostics in CLI bodies and imported modules may then be
deferred. An interface that needs an imported binding uses ordinary preparation.
Running a command checks the entry and its static imports before any script
effect. `xsht check` checks those sources eagerly.

For dynamic schemas or other advanced policies, use `cli.parse`,
`cli.parse_full`, and `cli.commands`. A `cli.parse` error propagated with `?`
at the top level prints usage and exits `2` (or `0` for help) without a
traceback.

**GNU mode.** A schema for `cli.applet`, `cli.parse`, or `cli.parse_full` that
contains a `gnu` record selects GNU `getopt_long` behavior; without it nothing
changes. The `gnu` field is configuration, not an option, and does not appear
in the result.

```xsh
{{.spec.cli_gnu.source}}
```

- `gnu` fields: `prog: Str` (diagnostic prefix; defaults to the basename of the
  command name, which is the script path as invoked, so symlinked aliases name
  themselves), `status: Int` (exit status for usage errors, `0..=255`, default
  `1`; `ls`, `cmp`, `diff`, and `grep` use `2`, and `env`, `nice`, `nohup`,
  `timeout`, `stdbuf`, and `chroot` use `125`), `permute: Bool` (default
  `true`), and `unsupported: Record`. Unknown fields are rejected.
- Short options bundle (`-abc`) and take attached or separate values (`-n5`,
  `-n 5`). A required value is always the next argument, even when it starts
  with `-` (`nice -n -5`). An optional value attaches only: `--color[=WHEN]`,
  or `-x[ARG]` declared with `optional_value: true`; an option declared
  `flag: true` with a non-`Bool` kind accepts an attached value the same way. `--opt=value`, `--opt value`, and `--`
  follow `getopt_long`; a lone `-` is an operand.
- A long option may be abbreviated to any unambiguous prefix; an exact name
  always wins over a longer candidate, and aliases of one option never conflict.
  An ambiguous prefix is an error that lists the candidates in alphabetical
  order. A long name matches as written after `--`; `_` in a declared name is
  spelled `-`.
- Repeating an option is legal: the last value of a scalar wins, switches stay
  `true`, and an option declared `repeated: true` or with a `List[T]` kind
  collects every occurrence. `conflicts` resets the earlier option, so the last
  of two conflicting options wins.
- Options and operands may interleave. The first operand ends option parsing
  when the environment defines `POSIXLY_CORRECT` or the `gnu` record sets
  `permute: false`.
- `numeric: true` on a value option makes digit runs in a short cluster set
  it: `-5` and `-12v` give the option the value `5` and `12`. A declared short
  option with the same digit takes precedence.
- `stop: true` ends parsing successfully right after the option, before later
  arguments are read or required operands are checked. Declare `--help` and
  `--version` this way: GNU mode has no automatic `-h` or `--help`, and both
  are ordinary options the applet reads from the record.
- `unsupported` maps `"--name"` or `"-x"` to a reason. Meeting that option
  fails with `option '--name' is not supported: REASON`; it is never ignored
  and takes part in abbreviation.
- Errors stop at the first problem in command-line order. Each prints the
  `getopt_long` wording on stderr, prefixed `PROG: `, then
  `Try 'PHRASE --help' for more information.`, and exits with `status` without
  a traceback. `PHRASE` is `XSH_EXECUTION_PHRASE` when set, otherwise `PROG`.
  The wordings are `invalid option -- 'x'`, `unrecognized option '--foo'`,
  `option requires an argument -- 'n'`, `option '--foo' requires an argument`,
  `option '--foo' doesn't allow an argument`, and
  `option '--al' is ambiguous; possibilities: '--all' '--almost-all'`. After
  option parsing, a surplus operand is `extra operand 'X'`, a missing required
  operand is `missing operand`, and a value that does not convert or fails its
  descriptor checks is `invalid argument 'V' for '--opt'`. Applets that need
  utility-specific value wording declare `Str` options and validate them.

### 3.3 Modules

`use name` imports a module and binds exactly one namespace, `name`;
`use name as alias` binds `alias`. A dotted `use a.b` binds its last segment,
`b`, so `use a.b as b` repeats itself (`lint.redundant-use-alias`). Standard modules are always available
without `use` and cannot be aliased; they are namespaces, not values, so a
member must be called rather than used as a value (`check.module-member`).
User modules resolve relative to the
importing file (for a symlinked entry script, beside its resolved target),
then through each directory in `XSH_MODULE_PATH` (separated by
the platform's path-list separator), then through each project module root.
Dotted paths name subdirectories.

The project module roots are the `module_path` entries of the nearest
`xsht-config.ini`: the one in the entry script's directory, or else in the
closest directory above it, up to the filesystem root. The search starts from
the script's absolute location (a relative path joined onto the current
directory, without resolving symbolic links), so it does not depend on where
the command was started. Entries are relative to the config's directory, and
a config without `module_path` names its own directory. Every module of a
program resolves through the entry script's roots, including the imports of a
module loaded with `module.load`. A program whose entry script has no config
above it has no project roots; the current directory is never one. A config
that cannot be read or decoded, or whose `module_path` is not text, is an
error before anything runs. `xsh`, `xshi`, and every `xsht` command share this
resolution, each file `xsht` is given being its own entry, so a `use` that
checks is a `use` that loads.

A module's top level may contain only `use`, `const`, `let`, `proc`, `pure`,
`stream`, `type`, `enum`, and `error` declarations, optionally exported. It may
not run commands, mutate state, or use control flow. Exports are reached only
through the namespace (`helper.build(...)`, `helper.Config`,
`helper.ConfigError.Missing(...)`); importing never injects names. Types and
error families are compile-time names, not runtime fields of the module value.
An exported type keeps the meaning it has in its declaring module, including
references to that module's private types. An exported error family keeps its
declaring identity across import aliases, including references through private
imports in exported signatures.

### 3.4 Constants

`const NAME = expr` declares prepared, immutable data. The initializer may use
literals, other constants (including exported constants of imported modules),
record, list, map, and tag constructors over constants, `set.from` over a list
of constants, and primitive operators. It may not use runtime bindings, calls, methods, blocks,
comprehensions, or propagation. Cycles are errors, and invalid arithmetic is
reported at check time. Empty containers need a type annotation; `Any` and
resource values cannot be constants. Constants are bounded in size and nesting.
A constant set is `set.from` over a list literal of constants, so it has at
least one element: the empty set is the call `set.empty()`, and the set
operators build sets at run time.

`let` at module level runs its initializer at load time. Prefer `const` for
literal configuration data (`lint.prefer-const`).

## 4. Types And Values

### 4.1 Types

| Type | Values |
|---|---|
| `Null` | `null` |
| `Unit` | the value of statements; `Ok()` is `Ok(Unit)` |
| `Bool` | `true`, `false` |
| `Int` | signed 64-bit integers |
| `UInt` | non-negative integers, checked wherever stored |
| `Float` | IEEE 754 binary64 |
| `Duration` | non-negative millisecond spans |
| `Str` | valid UTF-8 text |
| `Bytes` | arbitrary bytes |
| `Path` | native path bytes without NUL |
| `RelPath` | a `Path` that is not absolute and never climbs above where it starts (4.13) |
| `Regex`, `Digest` | compiled regex; typed hash digest |
| `List[T]`, `Map[K, V]`, `Stream[T]` | collections |
| `NonEmpty[T]` | a `List[T]` that holds at least one element (4.13) |
| `Set[T]` | distinct elements of one key type, in key order (4.5) |
| `Int range A..=B`, `UInt range A..=B` | an integer between two constant bounds, declared by a `type` (4.2, 4.13) |
| records | named schemas `{name: Str, ...}` and builtin erased `Record` |
| enums | nominal tag unions |
| `T?` | `null` or a `T` |
| `Union[A, B, ...]` | a value of one of the listed member types (4.12) |
| `Result[T, E]` | `Ok(T)` or `Err(E)`; `Result[T]` is `Result[T, Error]` |
| `Error`, error families | structured errors |
| `Status`, `ProcessError`, `ProcessHandle`, `Command` | process values |
| `Pure`, `Proc` | dynamic callable handles |
| `pure(PARAMS) -> T`, `proc(PARAMS) [EFFECTS] -> T` | callables with a checked signature (9.4) |
| `Module[T]` | runtime module values |
| `Any` | dynamic value of unknown type |

There is no implicit conversion between any two types: not between strings and
numbers, not between `Int` and `Float`, and not from anything to `Bool`.

### 4.2 Numbers

`Int` arithmetic is checked. Overflow fails with `integer-overflow`, and
division or remainder by zero fails with `division-by-zero`. Both fail at the
operator. `/` truncates toward zero. `%` fails with `integer-overflow` whenever
`/` on the same operands would, so the minimum `Int` `% -1` fails rather than
giving `0`. `%` is integer-only. Non-negative bitset operations are methods:
`.bit_and(mask)`, `.bit_or(mask)`, `.clear_bits(mask)`. A negative receiver or
mask fails with `integer-bitset`.

`UInt` shares `Int`'s representation and operators but is never negative. The
constraint is enforced wherever a value is stored or crosses a typed boundary:
assignment (including compound assignment), record fields, list elements, map
keys and values, arguments, defaults, returns, and stream items as they are
produced. A negative value fails at that point with `type-error`, leaves the
target unchanged, and runs ordinary cleanup; `try` does not turn it into data.
Use `value.require(UInt)?` to validate untrusted integers recoverably.

A size literal (2.6) is a `UInt` number of bytes, not a separate type: it
displays, compares, and computes as the integer it stands for, so
`f"{64MiB}"` is `67108864` and `limit / 1MiB` is an `Int`. A size literal
whose byte count exceeds `9223372036854775807` is a check error
(`check.size-literal`).

```xsh
{{.spec.size_literals.source}}
```

A `type` declaration bounds an integer type between two constants:

```xsh
{{.spec.bounded_int.source}}
```

`type NAME = Int range LOW..=HIGH` names the `Int`s from `LOW` to `HIGH`,
both included; `UInt` is bounded the same way. `LOW..HIGH` stops before
`HIGH`, as a slice does (6.6), so `0..256` is `0..=255`. A bound is an integer
literal, with `-` before it for a negative one; a size literal is one
(`UInt range 1KiB..=1MiB`). The form is written only there: `range` is an
ordinary name everywhere else, an annotation names the declared type, and two
declarations with the same base and bounds are one type. A range that holds no
value, a bound outside 64 bits, a negative bound on a `UInt`, a base that is
not `Int` or `UInt` (another bounded type included), and a declaration with
type parameters are `check.schema`, as is `nominal type` with a range: a
nominal type is a record schema (4.13). There are no bounds on other types
and no predicates: the type is a range check and nothing more. A bounded type
is not a map key (`check.map-key-type`) or a set element
(`check.set-element-type`): both collections order what they store, and they
store the base, which a bounded value fits.

A bounded integer is a validated type (4.13) over its base. An integer literal
written where one is expected, with its sign, is checked against the bounds
there, and one outside them is `check.validated-literal`. Any other integer is
validated once, by `n.require(Port)?` or `n as Port` (6.11). Every operation
reads the value as its base and returns what the base returns: arithmetic on a
`Port` returns an `Int`, comparison and equality work against any integer,
and indexing, `range`, formatting, command arguments, and JSON see an `Int`.
The checker tracks no ranges through arithmetic, so `port + 1` is validated
again to be a `Port`, and `+=` on a variable of a bounded type is
`check.operator-type`.

```xsh
{{.spec.bounded_int_unvalidated.source}}
```

`system.locale_numeric_info(name)` returns decimal and thousands separators as `Bytes`;
`system.locale_time_info(name)` returns twelve abbreviated month names as `List[Bytes]`
in January-to-December order. Neither changes process or thread locale. Names
must be explicit and contain no NUL (`locale-name`); unavailable metadata
returns `locale-unavailable`. Returned bytes retain the locale's encoding.
These APIs provide numeric and month metadata, not collation or character classes.
The core `sort` numeric modes follow GNU behavior and ignore a grouping mark
whose locale encoding uses more than one byte, so host locale data can change
the resulting order.

On musl, metadata comes from an immutable byte projection of GNU libc 2.43
locale facts, rather than musl's C-only numeric and time data. Supported names
are `C`, `POSIX`, `C.utf8`; UTF-8 variants of `am_ET`, `de_DE`, `en_US`, `es_ES`,
`fa_IR`, `fr_FR`, `hu_HU`, `it_IT`, `ja_JP`, `pt_BR`, `sv_SE`, `th_TH`, `zh_CN`;
ISO-8859-1 variants of `en_US`, `fr_FR`, `sv_SE` (including those bare names);
and `zh_CN.gb18030`. Exact encoding suffix aliases are `.utf8`, `.UTF-8`,
`.utf-8`, `.UTF8`; `.iso88591`, `.ISO-8859-1`, `.iso-8859-1`, `.ISO8859-1`,
`.iso8859-1`, `.ISO88591`; and `.gb18030`, `.GB18030`. Other names fail rather
than falling back to C. On other targets, each query opens an isolated native
locale and copies its installed metadata before freeing the handle.

`system.parse_long_double` and `system.format_long_double` keep numeric text
at the native C `long double` boundary without a binary64 intermediate. Their
locale is always C. Precision and range follow the target C ABI;
`system.long_double_precision()` reports the significand bit count. Parsing
reports the consumed byte prefix and range errors, including underflow.
Embedded NUL ends the prefix. The opaque ordering key compares lexically as
failed conversions, NaNs, negative infinity, negative finite numbers, zero,
positive finite numbers, positive infinity; signed zeros and NaNs each compare
equal within their class. Formatting accepts one floating conversion and an
optional nonnegative precision, retaining negative zero and native rounding.
The core `printf` command uses this native `long double` precision and range
for floating conversions, so rounding and hexadecimal representations vary by target.

`Float` and `Int` never mix: convert with `.float()`, or back with
`.floor()`, `.ceil()`, or `.round()`, which return `Result[Int]` and reject
NaN, infinities, and out-of-range values. `.round()` rounds a value halfway
between two integers away from zero, so `2.5` gives `3` and `-2.5` gives `-3`. Float equality follows IEEE 754:
positive and negative zero are equal, and NaN is unequal to every Float,
including itself. Relational comparisons with NaN are false. Non-finite values
display as `NaN`, `Infinity`, and `-Infinity`. Float is not a stream sort key;
the supported sort types are listed in §13.5. JSON encoding rejects non-finite
values.

### 4.3 Durations

`Duration` holds unsigned milliseconds.

| Expression | Result |
|---|---|
| `Duration + Duration`, `Duration - Duration` | `Duration` |
| `Duration * Int`, `Int * Duration` | `Duration` |
| `Duration / Int` | `Duration`, truncating sub-millisecond remainders |
| `Duration / Duration` | `Int` interval count |
| `<`, `<=`, `>`, `>=`, `==`, `!=` | `Bool` |

These are pure and fail at the operator with `duration-overflow`,
`duration-underflow` (a negative result), `duration-negative-factor`,
`division-by-zero` (a zero or negative divisor), or `integer-overflow` (an
interval count outside `Int`). Float scaling and `%` are type errors. Compound
assignment follows the same rules. `time.millis(n)` and `time.seconds(n)`
convert computed integers by clamping negatives to zero and saturating; write
`n * 1s` when overflow should fail.

### 4.4 Text, bytes, and paths

`Str` is valid UTF-8. `Bytes` is arbitrary data; `.utf8()` decodes it with a
`Result`. Text methods count Unicode scalar values (`.count_chars()`) unless
their name says bytes (`.byte_len()`, `.byte_at()`, `.byte_slice()`, `.find()`
returns a byte offset). There is no `Str.len()`. `Bytes.find(needle, start:)`
and `Bytes.split(separator)` search bytewise with the results of `Str.find` and
`Str.split` and accept any bytes; an empty separator yields each byte.

`Path` stores native Unix path bytes and may hold names that are not valid
UTF-8. It never contains NUL. `fp"..."` and compound process words append
`Path` fragments byte for byte. Display conversion (`print`, `f"..."`,
`.display()`) produces UTF-8 text and cannot recover non-UTF-8 bytes, so an
interpolated Path never needs `.display()`: `f"${p}"` and `print $p` already
display it, and in `fp"..."` and command words the call would replace native
bytes with text. There is no implicit `Path`-to-`Str` coercion; `.display()` is
the explicit lossy conversion where a `Str` is required (a `Str` parameter or
binding, JSON). Path
construction never joins, normalizes, expands, globs, or checks the filesystem:
separators and `..` stay exactly as written. `Path(text)` converts trusted
text and `Path.parse_bytes(bytes)` converts bytes with a `Result`.

A string literal takes the `Path` type wherever the expected type is `Path`,
and is then the value `p"..."` with the same text is. That covers a typed
binding, constant, parameter, default, return value, or record field; a
`Path` parameter of a standard function or method; an operand of `==` or `!=`
whose other operand is a `Path`; the left operand of `in` over a list or map
of paths; a literal pattern matched against a `Path`; a key of a `Path`-keyed
map; and a redirection target. An optional `Path` expects a `Path`.

```xsh
{{.spec.path_string_literals.source}}
```

Only a literal converts, because only its bytes are the ones the author
wrote: a `Str` value, an f-string, and a name bound to text always need
`Path(text)` or `fp"..."`. A literal stays `Str` where no single type is
expected: `Any`, an unannotated binding, and a standard function whose
overloads disagree about the parameter (`hash.sha256` takes `Bytes` or a
`Path`, so a file is `hash.sha256(p"image.bin")`). `"text" in path` stays
display-text containment. The entries of `env.PATH` are paths, so a literal
is a `Path` in `env.PATH.append("/opt/bin")`, `prepend`, and
`"/opt/bin" in env.PATH`; text that is not a literal is still rejected there.
`process.which` takes text or a `Path`, so its literal stays `Str`. A literal
that contains NUL cannot be a `Path` and is rejected where one is expected.

Questions about a path's spelling are `Path` methods, so they need no
`.display()` and lose no bytes. `p.starts_with(prefix)` and
`p.ends_with(suffix)` compare whole components, not bytes: the argument's
components must be a leading or trailing run of the receiver's. `/usr/lib`
starts with `/usr` and not with `/us`; `a/b.txt` ends with `b.txt` and not
with `txt`; an absolute suffix matches only an equal path;
`p.starts_with(p"/")` holds exactly for absolute paths. Both are lexical and never touch the
filesystem. Components are read as `strip_prefix` reads them (repeated
separators, a trailing separator, and a `.` after the first component do not
count; `..` is compared as written), and `p.strip_prefix(q)` succeeds only
where `p.starts_with(q)` is true (4.13 says where it still fails).
`p.components()` is that same reading as
a `List[Path]`, one path per component with its native bytes: `/usr//lib/`
gives `/`, `usr`, `lib`, and the empty path gives an empty list. `name()`,
`ext()`, and `parent()` answer the remaining component questions.
`p.bytes()` is the path's native `Bytes`, lossless where
`bytes.from_text(p.display())` is not: `Path.parse_bytes(p.bytes())` is `p`. A text test on `.display()` is a different
question, one about bytes: `p.display().starts_with("/us")` is true for
`/usr/lib`, and `p.display().split("/")` yields text with an empty piece for
the root and for each repeated separator.

```xsh
{{.spec.path_queries.source}}
```

A path that must stay beneath some root, such as an entry of a package
manifest or an archive, has the type `RelPath` (4.13): a `Path` known not to
be absolute and not to climb out with `..`.

### 4.5 Lists, maps, and records

`List[T]` is an ordered, homogeneous sequence. `+` concatenates two lists;
`items += [x]` and `items += more` append to a mutable binding. Methods such as
`.push(x)` return a new list.

`Map[K, V]` is ordered by key. `Map[V]` means `Map[Str, V]`. Keys must be
`Str`, `Int`, `UInt`, `Bool`, `Bytes`, `Path`, or `Duration`; `Float`, `Any`,
records, collections, and handles are not keys. Iteration, `.keys()`, and
`.values()` follow key order: numeric and duration keys numerically, `false`
before `true`, strings in ordinary string order, and `Bytes`/`Path` by native
byte order. Keys are never converted between domains. `.set`, `.remove`, and
`.push` return a new map. JSON objects and environment names require `Str`
keys.

`Set[T]` holds distinct elements of one type. `T` is a type a map key can
have (`Str`, `Int`, `UInt`, `Bool`, `Bytes`, `Path`, or `Duration`); any other
element type is an error (`check.set-element-type`). A set has no insertion
order: iteration, `.to_list()`, a comprehension or `for` over it, and a
pipeline from it all visit the elements in the order a map visits its keys,
whatever order built the set. Two sets are equal when they hold the same
elements. `.add(x)` and `.remove(x)` return a new set, and adding an element
the set holds or removing one it does not returns an equal set. `.len()` and
`.is_empty()` count elements, and `list.to_set()` drops a list's repeated
elements. The operators are `in`, `not in`, `|`, `&`, and `-` (6.2); the
constructors are `set.empty()` and `set.from(list)`. A set is not indexed.
`set.from` over a list literal of constants is a constant (3.4).

```xsh
{{.spec.sets.source}}
```

Each of these is rejected where it is written:

```xsh
{{.spec.set_rejected.source}}
```

`xsht lint` rewrites a local `Map[K, Bool]` that only ever stores `true` and
is read only through `in`, `not in`, `len()`, `is_empty()`, and `keys()` to a
`Set[K]` (`lint.prefer-set`), and on request notes every other
`Map[K, Bool]`, where a stored `false` may mean something.

The `set` module has two constructors. `set.empty()` takes its element type
from an expected `Set[T]`, such as an annotated binding, parameter, field, or
return type. It can also infer the element type from writes and other concrete
constraints when it initializes a mutable local inside a function. Immutable
locals, top-level bindings, and mutable locals with no concrete contributions
still need an expected type (`check.local-inference`).
`set.from(items)` holds the elements of a list once each; its element type is
the expected set's, or the list's when none is expected. The
functions `set.add(set, item)` and `set.remove(set, item)`, which updated a
`Map[Str, Bool]` before there were sets, are gone: a call of either is
`check.removed-set-function`, and where the first argument is a set the
diagnostic carries the rewrite to the method, `set.add(item)`.

Records are field collections. A named schema (`type T = {...}`) fixes field
names and types. Records are width-compatible: a value with extra fields fits
a schema that names fewer. The builtin `Record` type erases field knowledge.
Branches that yield records join at the first branch's fields: a later branch
may carry fields the joined type does not name, but may not omit one it names;
the same holds when the fields have an inferred generic type. A record's static
type is a lower bound, so a field it does not name may still be present; a
record spread (6.4) rejects any field it could replace with such a field.

Lists, maps, sets, and records have value semantics: assigning, passing, or storing
one behaves as a copy, so mutating a `var` never changes another binding
(copies share storage until written).

`List.get(index)` and `Map.get(key)` return `Result[T]`. A present `null`
value is `Ok(null)`; `??` handles only the missing case. A list that is known
to hold an element has the type `NonEmpty[T]` (4.13), whose `first()` and
`last()` cannot fail. `Str.find`, `Bytes.find`,
`Str.byte_at`, and `Bytes.byte_at` return `Int?` and use `null` for absence.

### 4.6 Optional values

`T?` accepts `null` or a `T`. It is a type, not a runtime wrapper. Use `??` for
a fallback, `?.`/`?[...]` to guard an operation, or a null test to narrow (see
5.4).

Optionality is idempotent: an optional is not a wrapper, so making `Str?`
optional again adds no value and `Str??` holds exactly the values of `Str?`.
A `T?` slot whose `T` instantiates to `Str?` is therefore `Str?`. A local that
starts as `null` and later receives a value of unresolved type takes the
optional of that type: it is `Str?` whether the value instantiates to `Str` or
to `Str?`.

### 4.7 Record schemas and constructors

```xsh
{{.spec.record_defaults.source}}
```

A named schema has a constructor. It takes named arguments (with puns,
`root:` meaning `root: root`) and positional ones, which come first and fill
fields in declaration order:

```xsh
{{.spec.positional_constructors.source}}
```

Positional arguments are accepted only when no single value fits two of the
fields they fill, so exchanging two of them is always a type error. Fields
share a value when their types (after alias resolution) are equal or one
literal can fill both: `T` and `T?`, `Int` and `UInt`, `Str` and `Path`, any
two lists, any two records or maps, `Any`, and a type parameter with anything.
Such fields are passed by name (`check.record-constructor`):

```xsh
{{.spec.positional_constructor_overlap.source}}
```

Each field is supplied once. Unknown, duplicate, or missing required fields
are errors, and arguments evaluate once in source order. A constructor with a
field spread (`...base`) takes only named arguments. Field defaults are
constant data (literals, constant lists and records, and earlier constants)
and apply only to constructor calls. They never fill missing fields in record
literals, JSON, or `.require`. A schema name is not a callable value.

Schemas and aliases may take type parameters:

```xsh
{{.spec.generic_record.source}}
```

Arguments must be fully supplied in type position. A constructor call infers
them from its fields or its expected type; `null` and empty containers alone do
not decide them, and conflicting evidence is an error, never a guessed `Any`
(`check.constructor-inference`). Defaults must be valid for every
substitution. Functions, enums, error families, and module contracts are not
generic, and there is no expression-level type-argument syntax.

Within an inferred callable, a constructor parameter can remain tied to an
inferred input type:

```xsh
type Box[T] = {value: T}
pure boxed(value) { Box(value:) }
let number = boxed(7)
let word = boxed("kept")
```

The constructor's declaration identity and type relationship remain part of the
callable's checked contract. An unused schema parameter still needs evidence
from a field or an explicit schema context. Runtime validation requires a
closed, reifiable static target.

A schema is structural: any record with its fields fits it. `nominal type`
declares a schema whose name is also an identity, for a value whose fields
alone do not say what it is:

```xsh
{{.spec.nominal_type.source}}
```

```text
{{.spec.nominal_type.output}}
```

A value has a nominal type from two places only: the type's constructor, and
`.require(Name)` (5.3), which is the explicit conversion from any value,
dynamic or already typed, and checks the fields as it does for the structural
schema. A record literal never has the type, wherever it is written, and
neither does a value of another type with the same fields, including another
nominal type; the mismatch says to use the constructor. A nominal type is
the validated type (4.13) whose base is its record schema, so the rest
follows from that base:

- **Fields** are read as the record's: `pkg.id`. Identity is all the
  declaration adds; fields are as visible as those of any schema.
- **Assignability.** The value fits its structural base and any schema the
  base fits, at any depth (5.2). Nothing fits the nominal type but itself.
- **Spread.** `{...pkg, version: v}` copies fields and is a structural record.
- **JSON.** `.require(Package)` on decoded data checks the fields and
  constructs the value. Encoding writes the record; no name is written.
- **Equality** compares the records. A `Package` and a record with equal
  fields are equal.
- **Patterns.** Record patterns and destructuring match the fields.
- **Type tests.** The identity is not in the value, so a runtime test could
  only compare fields. `value is Package` and the type pattern
  `name is Package` are allowed where the static type already says which
  types the value can be: a `Union` that lists `Package`. On `Any`, on a
  structural record, or on any other type they are `check.pattern-type`, with
  a note to convert with `.require(Package)?`; the same holds for a tested
  type that contains one, such as `List[Package]`. A `Union` cannot list a
  nominal type beside a type whose values have its fields
  (`check.union-type`): the runtime could not tell the members apart.
- **Dynamic calls.** `Pure.call` and `Proc.call` check an argument against a
  nominal parameter where the call runs, as `.require` would: by its fields.

A nominal type is a record schema without type parameters (`check.schema`).
Two modules may declare nominal types of one name and shape; they are
different types, and an exported one is built with `module.Name(...)`.

```xsh
{{.spec.nominal_type_forged.source}}
```

### 4.8 Enums

```xsh
{{.spec.enum_match.source}}
```

```text
{{.spec.enum_match.output}}
```

An enum declares one or more variants; payload-free variants are bare names
and payload variants are called like functions. Constructors live in the
declaring module's namespace, not under the enum name; where the expected type
is the enum, `.Variant` names one without a namespace (5.5). A statement `match`
over an enum covers every variant or ends in a catch-all
(`check.non-exhaustive-match`, 6.8); a value `match` names the uncovered
variants in its `check.match-value-exhaustive` error instead.
A resolved named variant pattern constrains an inferred subject to its declaring
nominal enum. For an indexed subject, that enum constrains the indexed element
through the existing indexing relationship; it does not select the container
kind. A leading-dot pattern still requires an independently known enum domain.
An unresolved match subject also takes the nominal error family named by its
qualified variant patterns when all arms name that same family. Exhaustiveness
still requires every variant, and a catch-all does not infer a family.
`type Alias = Level` aliases the same nominal type.
Diagnostics display an imported enum's declaration name, including inside
container types. Declarations from different modules remain distinct nominal
types even when those displayed names are equal.

A Str-backed enum gives each payload-free variant a unique constant wire
string:

```xsh
{{.spec.enum_values.source}}
```

It is still nominal: assigning a `Str` never produces a `State`, and type
patterns never convert. `.require(Schema)` converts exact wire strings in
enum-typed slots, recursively through records, lists, optional slots, and map
values, and publishes the result only if the whole value validates. Unknown
strings report the field or index path. JSON encoding and display conversion
(`f"..."`, `print`, interpolation in a command word) write the declared strings.
Ordinary enums can be neither JSON-encoded nor displayed.

A standard module declares its closed option sets as built-in enums named under
the module, such as `archive.Format` and `archive.Compression`. A built-in enum
is nominal and payload-free, and it is a parameter, field, return or annotation
type like any other (`let wrap: archive.Compression = .Gzip`). Its variants are
selected in expressions by the target-typed spelling (5.5), and a value compares
with `==` and `!=` against a `.Variant`. In patterns, the qualified spelling
`archive.Compression.Gzip` names a variant. A `match` over a built-in enum has
the same exhaustiveness rules as an ordinary enum, including `else` as the
catch-all. Two built-in enums may share a variant name.

### 4.9 Module contracts

```xsh
{{.spec.module_contract.source}}
```

A module contract describes a runtime module's exports. Each entry's kind and
full signature, including which parameters have defaults, must match exactly;
`optional` entries may be absent, and extra exports are allowed. A value whose
type marks an entry `optional` does not satisfy a contract that requires the
entry, because the value may lack it. An entry's effect clause matches the export's declared or
inferred effects as a set; an entry without a clause is unrestricted and
accepts any effects. Parameter names and rest markers match too. A contract
parameter may be wider than the
export's only where the call checks each argument against the export's own
parameter: `Any`, a record with fewer fields than the export's, or the base
of a type the export narrows with a range or `NonEmpty`. Where the export's parameter is or contains a
nominal type, a callable, a module or a stream, the export must accept every
argument the contract's parameter admits. An export's return type may be
narrower than the contract's: a record with more fields, a validated type
where its base is written, or a narrower error. It never returns `Int` where
the contract returns `UInt`, at any depth.
Where an entry and an export both name a schema at a position, they agree
on it when the two schemas have the same content: the same checked type,
which carries each refinement such as a range or `NonEmpty`, and the same
field defaults. Their names do
not matter, so an alias or a second declaration with that content satisfies
the entry, and a schema with other content, such as one with a default
against one without, does not; a callable export and a value export of a
callable take this rule alike. Where only the contract names a schema and the
export's type there holds no type parameter, the position takes the rules
above alone: an export parameter of type `Int` admits a contract's `Port`,
and one of type `Any` admits a nominal `Token`. A nominal type,
a generic schema, and a schema with a default that is not a constant are
their declarations, and only the same declaration satisfies them. A generalized export that names no schema
for a parameter or its return satisfies a contract that names one there when
every value the schema checks has a type parameter's type in the export, as
`x` in `wrap(x) { x }` or each item of `xs` in `first(xs) { xs[0] }`: the
export's body cannot build a value of that type, so each such value is one
the caller passed and checked. An export parameter that is a union or an
optional holding the contract's parameter type holds the contract's schema
on that member, as a narrower return holds the schema of the member it is.
A statically imported module that takes a contract type is checked by these
rules when the program is checked, wherever it takes it: an annotated
binding, an argument, a return, a list item, a map value, a record field, a
binding it was copied into, a branch of an `if` or `match`, a nested
module entry, or the argument or result of a generalized function that
passes it through. It is accepted exactly where `.require(Contract)` of the
same module would succeed: a generalized export is instantiated at the
entry, and a callable held inside a value export is held to the schemas the
export's annotation names, or without an annotation those of the value it was
checked as. A value typed by one module contract meets another exactly where
every module the first admits would meet the second: each entry of the first
stands for an export declared with its written types, so a wider parameter
meets a narrower one, schemas compare by content, and an `Any` parameter
meets any parameter, whose schema the call then checks. A
`module.load` value is checked by the same rules when `.require(Contract)`
runs. A module-typed parameter or
return inside a contract entry is compared by them as well. A test
`value is Contract` confirms only the kind of each callable export, so a type
pattern `name is Contract` cannot bind a contract with a callable export or a
value export of a callable type (`check.callable-type`); bind the result of
`.require(Contract)` instead. Streams are not contract members. A value
entry that holds a stream, such as `export let s: Stream[T]`, is satisfied at
`.require` only by a stream whose producer's item type fits `T` by the rule
for stream types (5.2), or whose items have all been produced and fit `T`. A
host stream such as the one `fs.files` returns carries no item type, so it
satisfies no such entry. A stream cannot leave the evaluator that runs it, and
`module.load` runs the module in its own evaluator: `.require` on a loaded
module refuses every value entry that holds a stream in a field, an item, a
map value, a tag payload, either arm of a `Result`, or an error payload, and
says so for that entry. A stream a callable reaches through a capture or a
module binding does not appear in the callable's type, so `.require` does not
find it; a call that pulls the stream outside the module fails. Loading the same file again returns the same exports
while the module, the file each of its imports resolves to and their contents
are unchanged, and reloads it once any of them changes. Previously returned
exports keep the code and captured values of
the version that produced them.
At `.require`, the owning module checks callable values nested in exported
records, lists, maps and either arm of a `Result` against the full callable
signature. A generalized pure function or procedure can satisfy a concrete
contract when its owner verifies the instantiation, including optional-value
branches of helpers it calls. A procedure's declared or inferred effects must fit the contract.
Imported and forwarded callables keep the code and captures of the generation
that supplied them.

A scalar annotation such as `Str` can appear on the parameters or return
of a nested generalized callable. Its concrete callable signature carries
the complete scalar type. A generalized pure or procedure callback may also
use retained schemas in its parameters or return when its checked instance
matches the contract's schema declarations and type arguments. Ordinary
structural schemas remain assignable by their fields. A retained schema inside
a union is compared member by member when the export's type there is a union
too: the contract's union lists the same members in the same order, and each
member names the schema the export's member names. An export that returns one
member of the contract's union, or the value side of its optional, keeps the
schema of the member it matches.

A failed `.require(Contract)` on a module reports every violation in one
error, not only the first. Its message names each missing required export
with the signature the contract expects, and each mismatched export with the
expected signature, the found signature, and what differs (the kind, the value
type, the parameter count, one parameter, the effects, or the return type).
The error implements `MissingExport` when a required export is absent and
`MismatchedExport` when an export has another kind or signature; one failure
implements both when both occur.

```xsh
{{.spec.module_contract_failure.source}}
```

`exact module { ... }` declares a closed contract: the module's exports are
no larger than the contract. `.require(Contract)` on an exact contract also
rejects every export the contract does not list, naming each one with its
signature, and the error then implements `UnexpectedExport`. `optional`
entries may still be absent. Exactness is about the callable and value
surface a module value carries; exported types, error families, and streams
are not contract members and are not counted.

```xsh
{{.spec.exact_module_contract.source}}
```

A statically imported module satisfies an exact contract only when it
exports nothing else. A value typed by an open contract does not satisfy an
exact one, because its type does not say what else the module exports; check
it with `.require(Exact)`.

### 4.10 Errors

`Error` is the common structured error. Programs declare nominal error
families whose variants carry fixed payloads and may implement facets:

```xsh
{{.spec.error_declaration.source}}
```

A family is written with `=` and `|`, and a line may break after the `=` and
after each `|`. A variant's facets follow it after `:`. `xsht fmt` keeps the
declaration on one line while it fits the line width and otherwise puts one
variant on each line, each but the last ending in `|`. The braced spelling
`error NAME { A newline B }` is `parse.error-brace-declaration`, and the
diagnostic prints the `=` line to write.

Constructors are qualified by family (and by module namespace when imported),
or written `.Variant(...)` where the expected type names the family (5.5).
A constructor takes payload fields by name (with puns) or positionally, by
the rules of a record constructor (4.7): positional arguments come first and
fill fields in the order the variant declares them, and they are accepted
only when no single value fits two of the fields they fill, so exchanging two
of them is always a type error. Other fields are passed by name
(`check.positional-error-arguments`):

```xsh
{{.spec.error_constructor_arguments.source}}
```

Arguments evaluate once in source order, and the error is the same value
whether a field was passed by name or by position.
An imported `mod.E` names the same family as `E` inside its module, so an
error raised there matches `Err(mod.E.A { .. })` in the importer. A module's
families, exported or private, never enter the importer's own names: the
importer may declare its own `E`, and an error of either family never matches
the other's patterns, also for a module loaded with `module.load`.
Every error has `.message`. A failed host operation also carries `.errno: Int?`,
the raw OS error number (`null` for errors the kernel did not raise). Host
error message wording can differ by platform. Exact
variant patterns expose payload fields;
`is Facet` matches any variant that implements a facet. Programs branch on
variants and facets, never on string kinds; family and variant names appear in
diagnostics only. A `match` over a value of one declared family covers every
variant or ends in a catch-all (6.8).

A variant declared without a payload carries only its message, as the one
field `message: Str`. Its constructor takes the message as a single optional
positional argument and takes no named argument (`check.error-constructor`):

```xsh
{{.spec.error_implicit_message.source}}
```

```text
{{.spec.error_implicit_message.output}}
```

Constructed without the argument, the message is the family and variant name,
`FetchError.Usage`. The pattern `FetchError.Usage` matches every `Usage` error
whatever its message, and `FetchError.Usage {message}` binds it. A variant with
a declared payload is unchanged: its `.message` is its `message: Str` field
when it declares one and its family and variant name otherwise, and its
constructor takes exactly the declared fields.

```xsh
{{.spec.error_message_argument.source}}
```

`error.failure(message)` builds a plain `Error` that carries only its message,
and `error.fail(message)` is `Err(error.failure(message))` as a
`Result[Unit, Error]`. The `fail` statement (8.6) returns that error from a
function with any `Ok` type and is the usual way to report an expected
failure.

`Err(outer, cause: inner)` translates one error into another and keeps the
original as diagnostic cause. The outer error's family, payload, and Result
type are unchanged, and matching inspects only the outer error. Tracebacks
render the cause chain (bounded). Resources reachable from an error payload or
cause move with the error like any other value.

`ProcessError` is the family returned by process forms. Every variant carries
`message` and `status: Status?`. Built-in families and host operations
implement only the facets below (`xsht api language:facet`);
`ProcessError.Unknown` (an invalid or already consumed handle) implements none.

| Facet | Meaning | Contract |
|---|---|---|
{{- range .facets}}
| `{{.name}}` | {{.summary}} | {{.contract}} |
{{- end}}

```xsh
{{.spec.error_match.source}}
```

Host operations outside process forms (filesystem, path, and OS calls) fail
with an `Error` that implements the one facet its OS error kind maps to in the
table above, or otherwise `HostIo`. `Err(is NotFound)` and `error is NotFound`
match a missing file alike.

`NetError` is the family of failures the `net` module's transfer functions
return. Every variant carries `message` and `status: Int?`, the HTTP status of
`Status` and `null` otherwise. `Dns` is a name that does not resolve,
`Connect` a refused or unreachable peer, `ConnectTimeout` and `Timeout` the
phase that ran out of time (both implement the `Timeout` facet), `Certificate`
a rejected peer certificate, `Tls` any other handshake failure, `Hardware` a
missing CPU feature named in the message, `TrustStore`
an unusable CA bundle or trust policy, `EmptyReply` a connection closed before a
response, `Status` a response that `fail_status` turned into a failure,
`Redirect` a redirect that was not followed (more than `redirects` of them, or
none naming a `Location`), `Unsupported` a scheme or method the module does not
send, `Write` a failure on the destination file (it implements `HostIo`), `Io`
a failure on an established connection, and `Other` the rest, such as a
malformed request. Callers branch on the variant: `Err(NetError.Connect)`.

`ArchiveError` is the family of failures the `archive` module returns. Every
variant carries `message`, `format: archive.Format?`, `entry: Path?` (the raw
member name) and `offset: UInt?`. `Open` and `Io` are host failures and
implement the facet their OS error maps to; `Corrupt` is a malformed header,
checksum, trailer or trailing data, and `Truncated` an input that ended early,
including a missing archive or compression trailer (both implement
`InvalidData`); `Unsupported` is a feature, method or combination this build
does not provide; `NeedsSeek` is a format that needs random access given a pipe
or stream; `Unsafe` is a member the policy forbids (it implements
`InvalidData`); `Collision` is a name that is already taken; `Limit` is the
shared resource budget (it implements `CaptureLimit`); `Canceled` observed
cancellation; and `Options` an invalid level, filter or combination.

A failed `assert` produces `AssertionError.Failed(message: Str)`.

### 4.11 Runtime-owned values

- `Status` is a completed process state, obtained only from process forms.
  It has `ok` and `success: Bool`, `kind` (`"exit"` or `"signal"`), and the
  methods `exited()`, `signaled()`, `exited_with(code)`,
  `exit_code() -> Result[Int]`, `signal_number() -> Result[Int]`, and
  `shell_code() -> Result[Int]`, the code a shell reports: the exit code, or
  128 plus the signal. `!status` is `!status.ok`.
- `ProcessHandle` is a live child started by `spawn` (see 11.7).
- `Command` is a typed process plan from `process.command_argv(...)`. The `env:` option of `process.command_argv` accepts a record or a
  `Map[Str, Bytes]`; byte map values overlay inherited entries losslessly and
  share record environment-name and NUL validation. It is not a block literal and runs only when
  passed to `spawn`, `process.run`, or `process.spawn`. `FsRoot.command`
  builds a plan whose executable is an open file beneath a root.
- `NetJob` is a live network transfer from `net.start` (see 11.8).
- `FsRoot` is an open directory capability; see the standard modules.
- `FsLock` is an opaque filesystem lock capability returned by `fs.lock`
  (see 10.4 and 11.8). Existing directories are locked directly; missing lock
  paths are created as files. Final symlinks are refused.
- `SshSession` is an opaque SSH connection handle returned by `ssh.connect` and
  `ssh.connect_all` (see 11.8).
- `Regex` and `Digest` are immutable values with methods.

Handles are values that alias one live host resource; see 11.8 for ownership.

### 4.12 Union types

`Union[A, B, ...]` is the type of a value that is one of the listed member
types, for a boundary whose values are a small closed set of types rather
than `Any`. It is a type, not a runtime wrapper: a `Union[Str, Path]` that
holds a `Path` is that `Path` value.

```xsh
{{.spec.union_types.source}}
```

A union is kept exactly as written. The checker never flattens, reorders,
deduplicates, or widens one, so each shape that would need such a rewrite is
`check.union-type` instead:

- fewer than two members;
- a member that fits another member, which covers a repeated member, `Int`
  with `UInt`, an error family with `Error`, and a record with a schema it
  satisfies;
- `Any` (it already accepts every value), `Null` or `T?` (write
  `Union[A, B]?`), another union, including one reached through an alias (list
  its members), a `Stream` (a type test cannot inspect a stream's items), or a
  callable type (a type test cannot inspect a callable's signature).

```xsh
{{.spec.union_members.source}}
```

A value fits a union only when it fits a member (5.2). A union gives its value
no expected type: the value is typed on its own and then must fit a member, so
a string literal in a `Union[Str, Path]` slot is a `Str`. Inference never
produces a union.

Without narrowing, a union value may only:

- flow where that union, a union listing a fitting member for each of its
  members, `Any`, or the optional form of one of those is expected;
- be compared with `==` or `!=` against a value that fits the union, and
  tested with `in`/`not in` against a `List` of it;
- be a command word or an `@` splice element when every member is an argv
  type (11.4), which converts the member the value is;
- be validated by `.require(T)`, tested with `is`, or matched by type
  patterns.

Every operation that reads the value as one type is `check.union-narrow`: a
method call, a field, an index or slice, iteration, an ordering comparison,
interpolation, and a command word when some member is not an argv type. A
union where a single member is expected (an arithmetic operand, a typed
binding, parameter, or return) is `check.type-mismatch`. Narrow first (5.4):

```xsh
{{.spec.union_narrow.source}}
```

At run time a value belongs to the first member, in the order written, that
accepts it. `value is Union[A, B]` on an `Any`, `.require(Union[A, B])`, and a
union slot inside a schema given to `.require` all ask members in that order.
The order matters only where a member converts: a Str-backed enum listed
after `Str` never converts a string, because `Str` accepts it first. The
checker uses the same order to say which member a statically typed value
fits.

`xsht lint` reports a `List[Any]` binding whose every write is a list literal
of a few concrete scalar or collection types and names its union
(`lint.list-any-union`). It offers no fix: the union changes the binding's
type, so uses that expect `List[Any]` have to change with it.

### 4.13 Validated types

A validated type is a base type together with a property its values have been
checked to have. It is a type, not a runtime wrapper: the value is a value of
the base, and the property is something the checker knows about every value
that reaches the type. `NonEmpty[T]` is the validated type over `List[T]`
whose values hold at least one element. A command vector is the canonical
case: `run @argv` needs a program to run, so its argv is a `NonEmpty[Str]`,
not merely a `List[Str]`.

```xsh
{{.spec.non_empty.source}}
```

A `nominal type` (4.7) is the validated type over its record schema whose
values came from its constructor or from `.require`.

`RelPath` is the validated type over `Path` whose values stay beneath where
they start. The rule is lexical and exact, on the path's native bytes:

- the path is not empty and does not begin with `/`;
- reading its components left to right, a name goes one level down, `..`
  goes one level up, and no `..` is reached at the starting level.

A `.` component and an empty component (a repeated or trailing `/`) change
nothing, so `a/./b`, `a//b`, and `a/b/` are `RelPath`s, as is `.`, the path
of the starting directory itself. `a/../b` is one; `..`, `a/../..`, and
`/a` are not. The rule reads no filesystem and says nothing about symlinks:
a `RelPath` that passes through a symlink can still leave the root, and
refusing that stays the job of the rooted operation that resolves it
(`FsRoot`, archive extraction).

```xsh
{{.spec.rel_path.source}}
```

A value gets a validated type in exactly three ways:

- **A literal the checker can judge.** A list literal written where a
  `NonEmpty[T]` is expected has that type when it writes out at least one
  element, or splices (`@`) a `NonEmpty` list. A literal that may be empty,
  `[]` or one made only of splices of plain lists, is
  `check.validated-literal`. The same holds for constants and field defaults,
  whose values are known. Without that expectation a list literal is a
  `List[T]`, as before: inference never produces a validated type from a
  literal. A path literal (`"..."`, `p"..."`) written where a `RelPath` is
  expected has that type when its text passes the rule, and is
  `check.validated-literal` when it does not. An interpolating literal
  `fp"..."` written there is how `RelPath`s are joined: it has the type when
  every interpolation is a `RelPath` without a format specification, each
  one has `/` or an end of the literal on both sides, and the written text
  passes the rule with each interpolation read as `.`. So
  `fp"{dir}/{name}"` and `fp"{dir}/cache/{name}"` are `RelPath`s for
  `RelPath` values, and `fp"{dir}/.."`, `fp"/{dir}"`, `fp"{dir}{name}"`,
  and a literal that interpolates text or a plain `Path` are not.
- **One validation at an explicit boundary.** `value.require(NonEmpty[T])`
  (5.3) tests the value once and returns `Result[NonEmpty[T]]`; `.require()`
  takes the target from an expectation as usual. A slot of the type inside a
  schema given to `.require` is validated with the rest of the value. A type
  test `value is NonEmpty[T]`, or the type pattern `name is NonEmpty[T]`,
  applies to a `List[T]` as well as to dynamic values and narrows where it
  passes (5.4). `Path.strip_prefix` is the one standard operation that is
  such a boundary itself: it returns a `RelPath` or fails (below).
- **An operation that preserves the property.** For `NonEmpty[T]` these are
  `.push(item)` and `.extend(other)` on a `NonEmpty` receiver, `left + right`
  when either operand is `NonEmpty`, `+=` on a `NonEmpty` variable, and a
  list comprehension with a single `for` clause over a `NonEmpty` list and no
  `if` clause. Replacing an element (`names[0] = value`) keeps the type of the
  variable. For `RelPath` these are `.parent()`, which is `.` for a single
  component, and `.normalize()`, which is `.` when nothing is left.

Every other operation reads the value as its base type and returns what the
base returns: indexing, slicing, `.get`, `.len`, `.join`, `.collect`,
iteration, `in`, list patterns, a `@` splice, a pipeline source, and a
comprehension with a filter or more than one `for` clause all see a
`List[T]`, and those that produce a list produce a `List[T]`. Validate again
to get the type back. A `RelPath` is likewise read as a `Path` by every
other path method, by display and interpolation, by a command argument, and
by a comparison: `.with_ext`, `.relative_to`, and `.components` return plain
paths, and an `fp"..."` literal written where no `RelPath` is expected is a
`Path`.

`.with_ext(ext)` changes spelling only and never touches the filesystem: it
replaces the final extension, and the empty string removes it. An extension
containing `/` or NUL is rejected with `path-extension`.

`p.relative_to(base)` returns the remainder after a matching whole-component
prefix as a plain `Path`, or `.` when the remainder is empty. If the prefix
does not match, it returns `p` unchanged. This is a lexical operation.

`p.strip_prefix(root)` on any `Path` returns `Result[RelPath]`: what is left
of `p` beneath `root`, and `.` when `p` equals `root`. It is the operation
that turns a path found under a directory into one that can be replayed
under another, so it fails wherever
the remainder would not be confined: when `p` does not start with `root`,
when `root` is the empty path (which every path starts with, so an absolute
`p` would come back whole), and when a `..` after the prefix climbs above it
(`/a/b/../../etc` without `/a` would be `b/../../etc`). The remainder keeps
the bytes of `p`, so `a/../b` after a prefix stays as written. A `RelPath`
fits every `Path` parameter, so a caller that wants a plain path uses the
result as one.

A bounded integer type (4.2) is the validated type over `Int` or `UInt`
whose values lie between its bounds. Its literal is an integer literal, with
its sign, written where the type is expected; `.require(T)`, `as T`, a type
test, and a type pattern are its boundaries; and no operation preserves it.

The operations the property guarantees exist only on the validated type.
`NonEmpty[T]` has `first()` and `last()`, which return `T` and cannot fail; a
`List[T]` has neither (`check.unknown-method`), so an unvalidated list is read
with `.get(0)` or validated first.

A validated type fits its base and never the reverse (5.2). A value of the
base where the validated type is expected is `check.type-mismatch`, with a
note naming the conversion:

```xsh
{{.spec.non_empty_unvalidated.source}}
```

Because the checker establishes the property, typed code never tests it
again. Where an unchecked value reaches a checked slot at run time (an
argument of a dynamic `Proc.call` or `Pure.call`), the slot's type is tested
there, validation included, and a value that fails is the same `type-error` a
value of the wrong type is. An `Any` receiver must be validated before
calling `first()` or `last()`.

A rest parameter collects zero or more arguments, so it is a `List[T]` and
cannot be declared `NonEmpty[T]`. `cli main` parameters do not take a
validated type. A validated type is not a map key type
(`check.map-key-type`); key the map by the base, which a validated value
fits. JSON has no path, so a `RelPath` field in a schema given to `.require`
decodes as a `Path` field does.

```xsh
{{.spec.rel_path_unvalidated.source}}
```

## 5. Typing

### 5.1 Inference and annotations

Inference is local and predictable. A `let` or `var` without an annotation
takes its initializer's type. An unannotated `var` initialized from a
statically resolved pure or proc function, local or exported, keeps one
inferred callable instance, which later assignments must fit. Callable fields
inside a mutable record likewise retain one instance per field. Replacing the
record or a field must preserve that field's contract; independent fields may
infer different instances. Other fields retain their contracts, including
quantified fields. An annotation supplies
the expected type, and the initializer must fit it. Annotations never convert
or validate data: they only state what the checker must prove. A pure function
may infer required parameter
types from its own body. The checker fixes its signature at the declaration;
each direct call instantiates a quantified signature independently. One call
never changes the declaration or another call's instance.

Inferred callables can capture immutable runtime values, including collections
produced by comprehensions. The captured type is checked against the binding's
initializer.

An unannotated empty list (`[]`) or `map.empty()` has an unresolved element
type that later writes, arguments, and returns in the same function resolve,
including writes in branches and loops. Fresh empty lists nested in a local
record or list initializer follow the same rule, including a record whose leading
spread has a record type the checker is still inferring. Each surviving empty list has
one element type across all writers. A closed record written before a
projection fixes the element's full shape, retaining nested `Any` fields.
A discarded empty list or `map.empty()`,
or such a field replaced by a later record spread, contributes no unresolved
type. These expressions and their record wrappers still evaluate in source order. Explicit `Any` domains and heterogeneous
list literals keep their declared or inferred domains. Parameter defaults and
signal hook bodies use the same local inference rules. An unannotated mutable
local initialized to `set.empty()` follows the same rule for its element type. Resolve these
types before a concrete operation uses them; otherwise add an annotation. A
`var` initialized to `null` becomes `T?` once a non-null assignment determines
`T`; `let x = null` stays `Null`. If all non-null contributions to that `var`
have one validated type, it keeps that validation in `T?`. If another
non-null contribution supplies a concrete type that accepts the validated
type's base, inference uses that contributed type for `T?`. Two distinct
validated types do not select a common base by themselves. An unannotated `{}`
is an empty record, or an empty map where a `Map` is expected.
Incompatible contributions are errors; inference never widens to `Any` or
invents a union.

### 5.2 Assignability

- Identical types match. Every concrete value fits `Any`.
- `List`, `Map`, `Stream`, and `Set` are invariant in their parameters:
  `List[Str]` is not `List[Any]`, `Stream[Int]` is not `Stream[UInt]`, and
  `Set[Int]` is not `Set[UInt]`. A validated type in a parameter is the
  exception (below). A set is never a list or a map of the same elements;
  `.to_list()` and `list.to_set()` convert.
- `null` and `T` both fit `T?`.
- A value fits `Union[A, B, ...]` when it fits a member. A union fits another
  union when each of its members fits one of the other's, whatever the order.
  A union never fits one of its own members; narrow it first (5.4).
  Invariance is unchanged: `List[Str]` is not `List[Union[Str, Path]]`. A list
  literal or comprehension written where the union list is expected has that
  element type.
- A validated type (4.13) fits its base and whatever its base fits:
  `NonEmpty[T]` fits `List[T]`, and a bounded integer (4.2) fits `Int`, or
  `UInt` when that is its base. Two bounded types with different bounds are
  different types, and neither fits the other. The base never fits the validated type; only a
  judged literal, `.require`, a type test, or a preserving operation produces
  it. The element type stays invariant (`NonEmpty[Str]` is not
  `NonEmpty[Any]`). In a `Union`, a validated
  type and its base cannot both be members. `RelPath` fits `Path`, so every
  parameter that takes a path takes a `RelPath`; a `Path` fits `RelPath`
  only through a judged literal, `.require(RelPath)`, or a type test. A
  `nominal type` (4.7) fits its record schema; a record fits it only through
  the constructor or `.require`.
- That rule is general: it holds at any depth inside another type. A type
  fits an expected type that differs from it only by having the base where it
  has a validated type, so `List[RelPath]` fits `List[Path]`, `RelPath?` fits
  `Path?`, `Map[RelPath]` fits `Map[Path]`, `Stream[RelPath]` fits
  `Stream[Path]`, `Result[RelPath, E]` fits `Result[Path, E]`,
  `List[NonEmpty[Str]]` fits `List[List[Str]]`, and the same holds for a
  record field and for a union member inside a collection. This is the one
  exception to the invariance of `List`, `Map`, and `Stream`, and it needs no
  conversion: a validated value is stored as a value of its base, and a
  collection is a value, so nothing added through the wider type reaches the
  holder of the narrower one. It never runs the other way: `List[Path]` does
  not fit `List[RelPath]`; validate the elements. Because the two are one
  shape at run time, a `Union` cannot list `List[RelPath]` beside
  `List[Path]`.

  ```xsh
  {{.spec.validated_widening.source}}
  ```

- A record fits a schema when it has at least the schema's fields with fitting
  types. Erased `Record` accepts any record but cannot satisfy a named schema;
  `{}` is an exact empty record.
- Enums, error families, and other nominal types match only themselves (or,
  for errors, `Error` and the facets they implement).
- `Result[T, E]` fits `Result[T, F]` when `E` fits `F`.
- A callable type (9.4) accepts a function, or a value of another callable
  type, of the same kind (`pure` or `proc`) with the same parameter labels and
  types in order and the same return type. Only effects may differ: the
  function may need fewer effects than the type's clause allows. Of the
  return type, two things may differ, neither of which needs a conversion
  where the call returns: a validated type may stand where its base is
  written, at any depth, and the error of a `Result` may be narrower, so a
  function returning `Result[T, BuildError]` fits a type that returns
  `Result[T]`. The value position does not otherwise vary (`Int` is not
  `UInt`, and a wider record is not a narrower one), and parameter types do
  not vary at all. A value of a
  callable type fits `Proc` or `Pure` of its kind; a `Proc`, a `Pure`, or an
  `Any` never fits a callable type.
- Equality may compare `T` with `T?` in either order; it yields `Bool` and does
  not narrow or validate.

### 5.3 `Any` and dynamic boundaries

`Any` is the type of data whose shape is unknown: decoded JSON, untyped host
records, results of dynamic callables. A concrete value can always become
`Any`, but `Any` never becomes concrete implicitly. Without validation, an
`Any` value may only:

- flow where `Any` is expected: an `Any` binding, parameter, return, record
  field, or `List[Any]` or `Map[Any]` element, including APIs such as
  `json.encode` that accept `Any`;
- be compared with `==` or `!=`, tested with `in`/`not in` against a `List`,
  or used as a `group-by` or `unique-by` key, which compare by equality and are
  defined for every pair of values;
- be validated by `.require(T)`, a contextual `.require()`, or a type pattern;
- be read or rebuilt by path with `json.get`, `json.set`, or `json.remove`.
  `json.get(value, path)` returns `Result[Any]`; its fallback form returns
  `Any` and uses the fallback when the path is absent.

Field and index access, guarded navigation, slicing, iteration,
comprehensions, pipeline sources, method calls, spread operands, `?`,
`attempt`, and `wait` require validation first. A `List[Any]` or `Map[Any]`
is a concrete container whose elements remain opaque.

An expected type reaches only a constructor written in the position that has
it; a binding infers its own type from its initializer. In
`proc f() -> Result[List[Any]]`, the tail `Ok([7])` is accepted, but
`let r = Ok([7]); r`, `let v = { Ok([7]) }; v` and `Ok([7]).context("x")`
are `check.type-mismatch`: each infers `Result[List[Int]]` first, and a list
type is exact. Annotating the binding gives the constructor the expected type:
`let r: Result[List[Any]] = Ok([7])` is accepted, as is `Ok(items)` for
`items: List[Any]`.

Matching an `Any` value against `Err(error)` leaves its payload as `Any`.
Validate that payload before propagating it into a concrete error boundary;
matching the tag alone does not establish an `Error` contract.

Passive generic calls preserve an explicitly checked `Any` argument as opaque
data, including checked list-splice items. An explicit callable signature can
also select an `Any` instance of a generic function (9.4). Operations on that
instance still require validation. An unannotated empty list or `null` remains
subject to ordinary inference requirements; neither selects `Any` by default.

An explicit `Any` return preserves a raw `Ok` or `Err` as opaque data,
including through a generic function. Returning that data does not trigger
`errdefer`. Actual failure propagation still fails the call, and a deferred
action's failure becomes primary when no earlier failure exists.

Every other use needs a concrete type that the data may not have, and is
`check.dynamic-boundary`: a typed binding, parameter, return, or field; an
arithmetic, ordering, or logical operand, including a `sort-by` key and
`min`/`max` items; a condition; any other membership operand; an index into a
concrete container; f-string interpolation, a command word, a `print`
argument, or a `count` key. `??`
applies only to `Optional` and `Result`, so a possibly-null field is validated
as `T?` first.

```xsh
{{.spec.dynamic_boundary.source}}
```

When the context names the target type (an annotated binding, return, or
field; a concrete parameter; the concrete other operand of an arithmetic or
ordering operator or `in`; or `Bool` for a condition or logical operand), the
diagnostic carries a fix that appends `.require(T)?` to the `Any` expression,
grouping it if needed, wherever `?` may propagate an `Error`. The fix writes
`.require()?` where that infers the same target. `xsht lint --only
check.dynamic-boundary --fix` applies only those edits. Interpolation, unary
`-`, stream keys, and operators between two `Any` values name no single type
and are validated by hand.

Two forms establish a concrete type:

- `value.require(T)` checks a value against a type and returns `Result[T]`.
  Records are checked recursively, including inside lists, maps, and optional
  slots, and the result is published only if the whole value passes. Extra
  fields are kept. A `T?` field must still be present (it may be `null`).
  Defaults are never filled in, and Str-backed enum slots are converted from
  their wire strings. A `Map[Str, V]` slot accepts a map or a record and
  publishes a map of the record's fields, because JSON objects and TOML tables
  decode to records; maps with other key types accept only maps.
- A type pattern `name is T` in a `match`, or a test `value is T`, checks the
  runtime value and narrows the binding (see 6.10).

`.require()` with no argument takes its target from an independent expectation:
an annotated binding, an annotated return or tail, or a uniquely selected
parameter type. Each `?` peels one `Result` layer from that expectation. If no
target is known, the checker reports `check.require-target`.

`value.require_exact(T)` rejects fields not declared by a structural record
schema; `value.require_stripped(T)` returns only its declared fields. Both
return `Result[T, Error]` and allow an omitted target under the same independent
expectations as `.require()`. These operations choose a policy for one dynamic
boundary; record assignment, type tests, and patterns remain width-compatible.

The chosen policy applies recursively through declared record fields, lists,
map values, optional slots, ordered union alternatives, and validated bases.
Maps keep their keys. `Any` and erased `Record` slots declare no field set and
remain opaque, including records inside them. Policies cannot vary by nested
schema within one call. Unknown fields preserved by `.require` are not validated
or recursively transformed. Rejection reports the unexpected field's path as a
`schema` error. If every union alternative fails, the error reports that union's
path. Stripping occurs before the resulting value's refinement is
tested once. A failed alternative or whole validation publishes no partial
result and does not mutate its source.

No policy fills missing fields, including nullable fields and fields with
constructor defaults. All three operations retain the existing container
admission and schema-directed wire conversion rules. Choosing a field policy
does not change which containers a slot admits. JSON encoding writes the
resulting runtime fields: preserved unknown fields are encoded, stripped
fields are absent, and encoding never reapplies constructor defaults.

```xsh
type Config = {name: Str}
let raw = json.decode(r"""{"name":"worker","future":1}""")?
let forward = raw.require(Config)?
let clean: Config = raw.require_stripped()?
assert json.encode(forward)? == r"""{"future":1,"name":"worker"}"""
assert json.encode(clean)? == r"""{"name":"worker"}"""
assert raw.require_exact(Config) is Err(_)
```

Module contracts (4.9) are the dynamic boundary for runtime-loaded modules.

### 5.4 Narrowing

Narrowing is local and lexical. A fact holds inside the branch, guarded
continuation, loop body, or match arm where a condition proved it.

- `x != null` (or `x == null` on the false side) narrows `T?` to `T`.
- An optional binding (8.6), `guard let y = x else { ... }`, `if let y = x`,
  or `while let y = x` over `x: T?`, binds `y` as `T` and narrows `x` the same
  way.
- `x is Pattern` narrows a stable binding to the pattern's type.
- `x is T` on a `Union` narrows to `T` where the test passes and to the
  remaining members where it fails: the one member left, or the smaller union.
  `x is (T | U)` narrows to those members.
- `x is NonEmpty[T]` on a `List[T]` narrows to `NonEmpty[T]` where the test
  passes (4.13). Where it fails, `x` stays a `List[T]`. `x is RelPath` on a
  `Path` does the same.
- `"field" in record` proves the field exists.
- `!`, `and`, and `or` combine facts in the obvious way; an immutable `Bool`
  binding carries the facts of the condition it holds.
- What a condition of an `if` proves by failing holds in every later
  `else if` condition and branch and in the final `else`, in a statement
  `if` and a value `if` alike.
- `guard cond else { ... }`, `assert cond`, and an exiting guarded statement
  (`return x when cond`) make the success facts hold for the following
  statements.

Facts may refer to a binding or a statically known field path. Assigning to the
binding or to an overlapping path invalidates them; writes to disjoint sibling
fields do not. Calls that may mutate captured `var`s invalidate facts about
them. Deferred blocks and callables check mutable captures again, because they
run later. A loop body, and a `retry` body with delays, runs again after its
first pass, so a fact that held on entry holds at the loop head only if no pass
can end it: the loop ends every fact about a binding or path that its body
assigns, and every fact about a `var` when its body calls a proc or another
effectful callable, before the first pass is checked. The fact stays ended
after the loop. Narrowing never infers numeric ranges, filesystem state, or
arbitrary implications.

During `xsht check`, `reveal_type(expr)` reports the inferred type of `expr` as
a note at that expression. Checked callable relationships retain their quantified
type and row parameters and callback effects in this display. Binder names are
stable when independent declarations are reordered. Printed `forall` notation
is diagnostic notation, not an annotation the source rewriter can insert.
`reveal_type` is rejected everywhere else.

Guarded callable displays use `when-non-null(T)` to enclose the live view and its
local type, row, and effect requirements. The `Null` type supplies no local view.
An Optional source supplies its potential live payload type, even for a null value.
`guard-call` and `guard-value` show requirements inherited from a checked call or
callable materialization. Their `callee.` names belong to that callee, with
explicit bindings to the enclosing signature. Conditional effects show their
local and outward contracts, including the empty outward contract for `null`.
`unknown` preserves an unresolved published effect contract. Guard output relations
show the outward result, the non-null and null branch types, and their canonical
join for an Optional source; local branch binders remain inside the guard.

### 5.5 Target-typed variants

```xsh
{{.spec.inferred_variants.source}}
```

Where the expected type of an expression is known, a leading-dot name selects
a variant of that type: `.Symlink` is a payload-free variant and
`.Missing(file:)` constructs a payload variant with the arguments the
qualified constructor takes. The expected type comes from an annotated binding
or constant, a parameter, a declared return type (through `return`, a tail,
and `Ok` or `Err`), a field of a known record schema or constructor, an element
or value of a known list or map, a branch of a value `if` or `match`, and the
other operand of `==` or `!=`. An optional `T?` selects from `T`. The value and
its type are exactly those of the qualified spelling.

In a generic callable, a payload-free leading-dot variant in an equality may
retain its expected type as a requirement. Each call must supply a visible
nominal enum family declaring that variant, or an optional value of that family.
A callable may remain uninstantiated. Different calls may select different
families. The callable never selects a family from the variant spelling alone.

The expected type must be one enum or one error family; a variant type selects
from its family. The checker never chooses among candidates: `.Name` with no
expected type (an unannotated `let`, an inferred return type), with `Error` or
a facet (which name no single family, as in `Result[T]`), with a type that has
no such variant, or with an enum whose variants are not visible in the module
is `check.inferred-variant`.

`.` is the current item inside a stream stage block (13.1) and an implicit
one-item callback (6.9), so there `.name` reads the item's field and a variant
needs its qualified name. Elsewhere `.name` is a variant. A line beginning with `.name`
continues the previous line (2.5), so a target-typed variant can begin only
the first statement of a block.

```xsh
{{.spec.inferred_variant_context.source}}
```

A pattern selects a variant the same way, from the type of the value it
matches: `.Name`, `.Name(p, ...)` for an enum payload, and `.Name {field, ..}`
for an error variant's fields are exactly the qualified patterns.
An imported alias keeps the identity of the declared family; distinct modules'
families with the same name remain distinct for type and pattern matching.

```xsh
{{.spec.inferred_variant_patterns.source}}
```

```text
{{.spec.inferred_variant_patterns.output}}
```

A `.Name` pattern is written only where it cannot begin a line: inside a
constructor, list, or record pattern (`Err(.Usage {message})`), after `is` or
`if let`, and as a later alternative (`kinds.File | .Binary`). The head of a
`match` arm keeps its qualified spelling (such as `File`, `E.Usage`, or
`archive.Compression.Gzip`), because a line beginning with
`.name` continues the line before it (2.5); an arm that begins with `.Name` is
`parse.inferred-variant-arm`. The matched value's type must name one enum or
error family: a `Result[T]` error is the broad `Error`, so `Err(.Name)` there is
`check.inferred-variant` and the pattern stays qualified. A union (4.12) gives
no member priority either: test the member first (`value is Family`), and the
narrowed value selects the variant.

```xsh
{{.spec.inferred_variant_arm.source}}
```

## 6. Expressions

The complete grammar is in the [grammar reference](reference/grammar.md).

### 6.1 Precedence and grouping

The [precedence table](reference/grammar.md#operator-precedence) lists every
operator from tightest to loosest: postfix forms, then prefix `!` and `-`,
the conversion `as` (6.11), multiplicative, additive, ordering and membership, equality and `is`, `and`,
and loosest `or` and the right-associative `??`. A `|>` pipeline is looser
than every operator. The set operators share the arithmetic levels: `&` binds
like `*` and `|` like `+`, so `a | b & c` is `a | (b & c)` and
`x in a | b` tests membership in the union.

Some combinations must be grouped explicitly, because a reader cannot tell the
intended meaning at a glance:

- ordering or membership mixed with equality or `is`: write
  `(a < b) == expected`;
- `and` mixed with `or`, or `??` mixed with `and` or `or`
  (`check.mixed-logical`): write `(a and b) or c` or
  `(flag ?? false) and ready`. Chains of one operator, such as
  `a and b and c`, need no grouping;
- an `if` or `match` expression held by an operator, a prefix, `is`, a
  suffix, `?`, `|>`, or a `spawn`/`wait` target (`check.ambiguous-grouping`):
  write `(if a { 1 } else { 2 }) + 3` or `(match x { ... }).name`. A whole
  initializer, argument, element, field value, arm body, or condition stays
  bare;
- a pipeline that an operator, a prefix, `is`, or `as` applies to
  (`check.ambiguous-grouping`): write `(xs |> count) > 3`.

A suffix after a pipeline whose last stage is complete chains left to right
like a method chain and needs no grouping: `xs |> drop(1).join("")` applies
`.join("")` to the pipeline's result, and `xs |> last()?` tries it. After an
expression stage (`xs |> map x * 2`), a suffix or operator is part of the
stage's expression, and a later `|>` adds a stage.

The fixes for `check.mixed-logical` and `check.ambiguous-grouping` insert the parentheses
(`xsht lint --only <code> --fix`).

Parentheses are legal only where removing them would change the parse or break
one of these grouping rules (`check.redundant-parens`, whose fix removes
them). Required parentheses include `(a + b) * c`, `(a < b) < c`, `(x?)?`,
`(x?).name` (otherwise `?.`), `(-x).abs()`, `-(text as Int)` and
`(text as Int).float()` (a conversion is looser than a prefix and takes no
suffix), a command form followed by more of
its expression (`(run cat file).len()`, `(run list-names) | extra`, where `|`
would add a pipeline segment, or `(run cat file)?.lines()`, where the
final word would start a typed argument `file?.lines()`), a statement that would otherwise start
with a statement keyword, a bare name, or a block (`{ (x) }`), a `let` or
assignment value that starts with `run`, a pipeline before an operator or
suffix it would take into its last stage, typed command arguments `(expr)`,
splices `@(expr)`, and grouped pattern alternatives. `xsht fmt` writes exactly
these parentheses.

A `match` statement arm body that starts with `{` is the arm's block unless the
brace opens a record whose first field is written out (`name:`, `"key":`,
`[key]:`, or `...spread`): `=> {a: 1}` is a record, while `=> ({x})` and
`=> ({})` need their parentheses.

An ordering takes two operands. A chain such as `0 <= offset < limit` is
`parse.comparison-chain`, reported with the joined comparisons to write
(`0 <= offset and offset < limit`); a middle operand that is not a name or a
literal is bound with `let` first, so that it is evaluated once. `(a < b) < c`
compares a `Bool`.

```xsh
{{.spec.comparison_chain.source}}
```

### 6.2 Operators

| Operator | Operands | Result |
|---|---|---|
| `+` | `Int`, `UInt`, `Float`, `Duration`, `Str`, `List[T]` (same type on both sides) | same type |
| `-` | `Int`, `UInt`, `Float`, `Duration`; two `Set[T]` (difference) | same type |
| `\|` | two `Set[T]` (union) | `Set[T]` |
| `&` | two `Set[T]` (intersection) | `Set[T]` |
| `*` | `Int`, `UInt`, `Float`; `Duration` with `Int` | see 4.2–4.3 |
| `/` | `Int`, `UInt`, `Float`; `Duration` by `Int` or `Duration` | see 4.2–4.3 |
| `%` | `Int`, `UInt` | same type |
| `<` `<=` `>` `>=` | two `Int`, `UInt`, `Float`, `Str`, or `Duration` values | `Bool` |
| `==` `!=` | two values of the same type, or `T` with `T?` | `Bool` |
| `and` `or` | `Bool`; short-circuit | `Bool` |
| `!` | `Bool`, or `Status` (meaning `!status.ok`) | `Bool` |
| `in`, `not in` | see below | `Bool` |
| `??` | `Result[T, E]` or `T?` on the left, `T` on the right | `T` |

`|` and `&` are defined only on two sets of one element type
(`check.set-operator`); the Boolean operators are the words `or` and `and`,
and a doubled `||` or `&&` is `parse.unsupported-boolean-operator`. A line
never begins with `|` or `&`.

`in` tests element membership in a `List` or a `Set`, key presence in a `Map`, field
presence in a `Record` (with a `Str` key), substring containment in `Str`,
byte containment in `Bytes`, display-text containment in a `Path` (not
filesystem ancestry), and entry membership in `env.PATH`. A present key or
field whose value is `null` is still present. Operands evaluate once, left to
right.

`/` on paths is not path joining; build paths with `fp"{root}/child"`. `//`
and `div` do not exist.

### 6.3 Calls

Functions are called with expression syntax: `f(x, y)`, `module.f(x)`,
`value.method(x)`. Arguments may be positional, named (`jobs: 4`), punned
(`jobs:` means `jobs: jobs`), spread from a record (`...opts`), or spliced
from a list (`@xs`, positional only).
Calls through `.call` on an erased `Proc` or `Pure` whose signature is
unknown take ordinary positional arguments.

```xsh
{{.spec.call_arguments.source}}
```

A record spread supplies exactly the fields visible in its checked record
type; `Any`, open `Record`, `Map`, `Optional`, and `Result` operands must be
narrowed or unwrapped first. A `null` field is supplied (it does not select the
parameter's default). Unknown names and parameters supplied twice are errors.
A record spread may target a named function or alias, a record constructor, or a
local that holds a callable value, including one of an authored callable type
(9.4); it binds by parameter label, and a final rest parameter still takes
positional `@` splices beside it.
The receiver evaluates first, then each argument once in written order. Return
types never select an overload.

An omitted parameter's type can be constrained by relationships inside its
body. Requiring `Str` from `value.trim()` distinguishes the registered `Str`
and `Bytes` receiver domains. Within a receiver domain, return types never
choose an overload. When several registered members still fit, such as
`value.byte_at(i)` over `Str` and `Bytes` or `process.which(name)` over `Str`
and `Path`, the callable keeps a requirement over exactly those members, and
each concrete use selects the unique member its argument types fit. A use that
fits no unique member is an error that lists the candidates. Members that
differ in purity, effects, labels, or parameter layout are never kept as one
requirement; such a call reports `check.ambiguous-overload` or
`check.type-mismatch`, and the parameter needs an annotation. The body fixes
the requirement; a caller only selects one of its members and never widens or
narrows it.

### 6.4 List, record, and map literals, and sets

```xsh
{{.spec.collection_literals.source}}
```

- **Lists.** Elements must share one type (from context when present). `@xs`
  splices a `List[T]` in place; without `@` a list is one nested element.
  Results and streams must be unwrapped or collected before splicing.
  Elements evaluate once in order, and a failure stops construction.
- **Records.** Fields may be labeled, quoted, punned (`{name}`), or spread from
  a statically known record. A quoted label is for a key that is not an
  identifier, such as one containing a dot, which is one key; a key that is an
  identifier is written bare, and `{"type": v}` is `parse.quoted-field-label`
  with the `type: v` field to write.
  Later spreads replace earlier fields, and explicit fields after a spread
  replace earlier fields. Every entry evaluates once in source order. An
  explicit field repeated before any spread is an error. A spread operand's
  type is a lower bound (4.5), so the value may carry a field the type does not
  name and the spread would replace the earlier field with it. A field written
  before a spread, explicit or supplied by an earlier spread, therefore must be
  named by that spread's operand type or be written again after the spread;
  otherwise it is `check.spread-hides-field`. Write the field after the spread
  (`{...r, TERM: 1}`) or name it in the operand's type. The type of a field is
  that of the last entry that names it, so a spread that names the field takes
  its type, optional or not, from the operand. When the operand is the
  parameter of an erased procedure, the overriding value of a field must take
  its type from a parameter or an operation of the procedure; an override such
  as `[]` that nothing determines is `check.local-inference` at the procedure,
  and declaring the result type (`-> Parsed`) fixes it.
- **Maps.** A computed key `[expr]: value` makes a brace literal a map, as does
  a non-empty literal in a context expecting `Map`. Computed keys share one key
  domain; constant labels are `Str` keys. Later entries and spreads replace
  earlier ones, though every entry still evaluates, key before value.
- **Sets.** There is no brace form. `set.from([a, "b"])` builds a set from a
  list, and `set.from([f(x) for x in xs])` from a comprehension; `set.empty()`
  is the empty set, written where a `Set[T]` is expected. Elements share one
  type, from context when present, evaluate once in order, and a repeated
  element is held once. Braces hold fields only: `{a, b}` is always the record
  `{a: a, b: b}`, and `{"a", "b"}` and `{x for x in xs}` are
  `parse.set-literal`, reported with the `set.from` call to write:

  ```xsh
  {{.spec.set_literal.source}}
  ```

- **Functional update.** `{...config, build.jobs: 8, build.flags.debug: true}`
  copies `config` and replaces existing nested fields. It requires exactly one
  leading spread of a known record, and every path must name an existing field
  of the same type. Paths must be disjoint: none may repeat another or extend
  it, so `build` and `build.jobs` in one update are
  `check.record-update-overlap`. The base evaluates once; replacements evaluate
  in order and publish nothing on failure.

### 6.5 Comprehensions

```xsh
{{.spec.comprehensions.source}}
```

Clauses run like nested `for` loops with `if` filters: each inner iterable is
evaluated anew per outer binding, a false filter skips the rest, and the
projection runs once per surviving combination. Sources may be lists, sets,
streams (pulled lazily), maps (yielding `{key, value}` items), `Str` (scalars), or
`Bytes` (byte values); a `Result`-wrapped source propagates its failure. Filters
are `Bool` values, never assertions. A failed comprehension exposes no partial
result. A map comprehension is the only entry in its braces; an entry or
spread before it is an error (`parse.map-comprehension-entries`). When two
projections produce the same key, the later one replaces the earlier, as in a
map literal.

A set is built from a comprehension with `set.from([word.lower() for word in
words])`, which holds each projected value once. A set is also a source: its
elements arrive in key order. Braces around a projection without a `key:` are
`parse.set-literal`.

### 6.6 Indexing and slicing

`list[i]` requires `0 <= i < len` and otherwise fails with
`index-out-of-range`. An index written as a negative integer literal counts
from the end: `list[-1]` is the last item, and `list[-n]` requires
`n <= len`. Only the literal does. An index computed at run time that turns
out negative still fails with `index-out-of-range`, so an off-by-one never
reads the last item silently, and `-0` is `0`. The rule belongs to reading an
item of a `List`: `Str` and `Bytes` have no single-element indexing, an `Any`
must be validated before indexing, and an assignment target (`list[-1] = x`)
does not count from the end. A negative literal that reaches past the start
of a list literal is `check.index-out-of-range`:

```xsh
{{.spec.index_out_of_range.source}}
```

`lint.prefer-negative-index` rewrites `list[list.len() - 1]`. `map[key]` and `record["field"]` fail when the key or
field is missing; use `.get(...)` for a `Result`.

Indexing `Map[UInt, V]` with an `Int` expression validates the key as `UInt`;
a negative value fails with a Schema error. If that failure can propagate from
a function returning `Result`, the function's error type must admit `Error`.
A caller-side `try` does not widen the called function's `Result` error type.
Handle the index inside the function or pass a `UInt` key when it is already
validated. With a `UInt` key, a stored `Result` error remains ordinary result
data. The same validation applies to a `Map[UInt, V]` key in a map literal, a
map comprehension, an indexed assignment, a membership test, and a key
argument of a map method. An omitted parameter that a `Map[UInt, V]` method
receives directly as its key is a `UInt` parameter, and its input boundary
rejects a negative caller. A key read through a field projection keeps the
field's own type and is validated at the method call. In a `proc` with a declared return type that does
not declare `error`, a key failure outside `try` and `retry` is fatal, as a
`UInt` constraint violation is, and a caller's `try` does not capture it.
In a `proc` whose return type is inferred, the failure is instead the proc's
`Err` completion, and the proc gains no `error` effect from it.
In a `pure` function whose actual return type does not admit a `Result` error,
an uncaught key failure is fatal and a caller's `try` does not capture it. A
`pure` function returning `Result`, including an optional `Result`, can return
the failure as its `Err`; a `try` or `retry` inside the function can handle it
before the function returns.

`value[start..end]` slices a `List[T]`, `Str`, or `Bytes` and returns the same
type. Either bound may be omitted. Negative bounds count from the end, and
both bounds are clamped into `[0, len]`; an end before the start gives an
empty value. `Str` slices count Unicode scalar values, and `Bytes` slices count
bytes: `"aé🦀"[1..3]` is `"é🦀"` and `b"abcdef"[2..5]` is `b"cde"`. `Str` has
no single-element `[i]` indexing; slice one scalar or iterate. The method
`.slice(offset, length)` is distinct: it rejects negative or out-of-range
offsets instead of clamping.

An omitted receiver type retains the indexing or slicing relationship for each
call. `pure select(values, key) { values[key] }` can be used independently with
a `List` and a `Map`; an integer key alone does not choose between them.
The literal syntax remains significant in a generic body: `values[-1]` selects
the last list item or the map's negative key according to the receiver type.
`pure clip(values, start, end) { values[start..end] }` similarly retains the
receiver's `List`, `Str`, or `Bytes` domain and its existing slice units.

### 6.7 Optional chaining

`a?.field`, `a?.method(...)`, `a?[i]`, and `a?[x..y]` guard one nullable hop.
The receiver evaluates once. When it is `null` the whole operation is `null`
and its arguments are not evaluated; otherwise the ordinary operation runs and
its result is made optional. Guard each hop: `config?.server?.host?.trim()`.
The receiver's type decides what the `?` of `?.` and `?[` guards. On a
`Result` receiver it is propagation (8.3) followed by the ordinary operation:
`load()?.trim()` means `(load()?).trim()`, fails as that does, and its value is
not optional. The same holds for a field and an index: `stat()?.kind` is
`(stat()?).kind` and `list()?[0]` is `(list()?)[0]`. One hop is one layer, so
a `Result[T?]` receiver needs both: `(find()?)?.trim()`. With one hop the
optional it held is unguarded, and that is an error named after the access:
`find()?.trim()` is `check.optional-method`, `find()?.name` is
`check.null-safe-field`, and `find()?[0]` or `find()?[a..b]` is
`check.null-safe-index`. On any other
receiver `?.` is `check.null-safe-field`. An
optional method that returns a `Result` produces `Result[T, E]?`; handle the
layers separately, as in `(text?.parse_int() ?? Ok(0))?`.

After a grouped run form, `(run.text cmd)?.lines()` propagates the form's
failure in the same way. Where a run form is the subject of a `for` or of a
comprehension's `for`, a `?.` written after its last word also applies to the
whole form; where it is an initializer, the `?.` belongs to that last word.
Group the run form to say which is meant.

### 6.8 Conditional and match expressions

`if` and `match` produce values when used in value position. A value `if`
needs an `else`; a value `match` must be exhaustive without relying on guards
or on text patterns (6.10).
Branches may contain statements followed by a tail value, and all reachable
branch values must fit one selected type. A branch that returns, breaks, or
fails contributes no value. An `if` statement none of whose branches ends in a
value (each ends in a control transfer, a binding, or nothing) is a statement
even as the last statement of a block: it needs no `else` and gives the block
no value, so `if done { return x }` may end a block.

An exact `[]` branch in a value-producing `if` or `match` can inherit its item
type from another list-literal branch. This rule also applies when a branch
value is the tail of a nested block. A stored list keeps one inferred item
type across its uses.

Without an expected type, an `if` or `match` expression joins a plain `null`
branch with a non-dynamic `T` branch as `T?`, regardless of branch order. An
existing Optional payload stays Optional, and branches that all produce `null`
stay `Null`. This does not merge invariant container domains: `[null]` and `[7]`
remain incompatible branch values. An unvalidated `Any` branch does not
establish an inferred concrete payload. An explicit expected type still
constrains every value-producing branch.

```xsh
{{.spec.conditional_expressions.source}}
```

A `match` with no matching arm fails with `match-no-arm`.

A statement `match` over an enum, ordinary or Str-backed, over a value whose
type is one declared error family, or over a union (4.12) must be exhaustive
as well: its unguarded arms cover every variant or member, or it ends in
`else =>`. An arm covers a variant when it matches the variant whatever its
payload is, so `Fault("disk") =>` does not cover `Fault`; `is Facet` covers
each error variant that implements the facet; a type pattern covers the union
members it accepts (6.10). A missing variant or member is
`check.non-exhaustive-match`, so a variant added to a declaration is reported
at every `match` that has not said what to do with it:

```xsh
{{.spec.non_exhaustive_match.source}}
```

A value `match` over an error family is exhaustive by the same rule, and
names the missing variants in its `check.match-value-exhaustive` error.

The checker enumerates no other subject of a statement `match` (a number, a
string, a record, `Any`, the broad `Error`, a `Result`, even one whose error
is a single family): there an unmatched value is still the run-time
`match-no-arm`.

The last arm of a `match` statement or expression may be `else => ...`, the
catch-all: it runs for any subject no earlier arm selected, and binds nothing.

```xsh
{{.spec.match_else.source}}
```

`else` is an arm head, not a pattern. It takes no guard, because a guarded
catch-all does not catch everything: there is no `else if cond =>`, and the
guarded form stays `_ if cond =>`. It is the last arm, because an arm after it
could never run. Both mistakes are `parse.match-else-arm`:

```xsh
{{.spec.match_else_arm.source}}
```

Inside a pattern the wildcard is still `_` (6.10): `Fault(_) =>`, `[_, ..] =>`.
An arm whose whole unguarded pattern is `_` means exactly what `else` means, so
it is `parse.match-wildcard-arm`: write `else => ...`. A guarded `_ if cond =>`
arm, and a `_` inside a pattern, stay.

### 6.9 Blocks

A bare `{ ... }` is a block when its first entry is a statement and a record or
map literal when its first entry looks like a field (`{}`, `{name}`,
`{name: v}`, `{[k]: v}`, `{...r}`). Write `{ (value) }` for a block whose only
content is a single name. A block introduces a lexical and cleanup scope but
no function, error, or loop boundary. In statement position it runs as
statements; in value position its tail is its value.

`collect { ... }` is an expression whose value is the list of what its block
yields:

```xsh
{{.spec.collect.source}}
```

The block runs once, as statements. Each `yield value` in it appends one
item, and `yield @list` appends every item of a `List`, in the order the
yields run; the value is a new `List[T]` when the block reaches its end. A
`yield` belongs to the nearest `collect` whose block holds it, through any
`if`, `match`, loop, bare block, `try`, or scope in between, and through a
postfix `when` or `unless`. A function or stage callback ends the enclosing
collect or producer's yield authority. A callback cannot yield to the producer
or collect around it (`check.yield`); a nested `collect` creates its own yield
target. Inside a `stream` producer, the yields of a `collect` block append to
its list and emit nothing.

`T` is the item type of the expected type when the context states a
`List[T]`, and otherwise the common type of the yields, found as a list
literal finds the type of its elements. A block that never yields needs the
expected type (`check.collect-item`). A `yield` takes no stream, and
`yield @` takes no stream either: collect it first
(`yield @rows.collect()`).

An inferred callable keeps the yielded item type related to its arguments.
Each call must satisfy the same item rule: an explicit `Any` item remains
passive data, but a `Stream` cannot be yielded as one item. An inferred
`yield @values` requires `values` to be a `List` and keeps its item type; it
does not unwrap a `Result` or consume another iteration domain.

The block is no boundary. `?` and a statement's failure leave it as they
would leave a bare block, and the list is then discarded; `return`, `break`,
and `continue` keep their targets, so a `break` ends a loop around the
`collect` and no list is produced. A `yield` inside a `retry` attempt in the
block is rejected (`check.yield`), because a failed attempt would leave its
items behind; a `collect` inside the attempt builds a list per attempt. A
`yield` in a `within` body in the block is allowed: nothing is suspended
there. The expression has no effect of its own and may be used in a pure
function.

The word `collect` directly before a `{` on one line always begins this
expression, wherever an expression may start, and is an ordinary name
everywhere else (`rows.collect()`, `|> collect()`). A value named `collect`
that a block follows is written `(collect)`. `lint.prefer-collect` rewrites a
list that is declared empty and then only appended to, where a comprehension
(6.5) does not already say it.

A callback block receives one item: a stream stage block (13.1) other than
`fold` and `reduce`, or an error handler after `??` (8.4). Written without
`|name|`, such a block takes that item as its implicit parameter `.`, so
`{ .url }` means `{ |hit| hit.url }` and `{ .size > limit(.) }` means
`{ |hit| hit.size > limit(hit) }`. A stage argument written without braces
(`where .size > 0`, `sort-by .path`) is the same block. `.` always names the
item of the innermost callback block: a stage block or handler nested in a
callback has its own item, while the branch, loop, scope, `try`, `defer`, and
`guard` else blocks inside a callback see the callback's item.

```xsh
{{.spec.item_shorthand.source}}
```

`.` is rejected (`check.stream-item`) outside a callback block, in a callback
that writes its parameter as `|name|` or `|_|`, and in `fold` and `reduce`
blocks, whose two parameters are written `|acc, item|`.

A line that begins with `.name` continues the line before it (2.5), so only
a callback's first statement can begin with `.`; a later one reads the item
inside an expression or through a binding (`let message = .message`).

### 6.10 Patterns

Patterns appear in `match` arms, `if let`, `while let`, `is` tests, and
`retry ... on (...)`.

| Pattern | Matches |
|---|---|
| `_` | anything; as a whole `match` arm it is written `else` (6.8) |
| `name` | anything, binding it (or a payload-free variant of that name); a capitalized name that is no known variant is an error (`check.pattern-capitalized-binding`) rather than a binding |
| literal | an equal value |
| `f"text {name} {n:d}"` | a `Str` with that literal text, binding each hole (below) |
| `Ok(p)`, `Err(p)`, `Variant(p, ...)` | constructors |
| `Family.Variant { field, .. }` | an error variant, binding payload fields |
| `.Variant`, `.Variant(p, ...)`, `.Variant { field, .. }` | the variant of the matched value's enum or error family (5.5); not at the head of a `match` arm |
| `is Facet` | any error implementing a facet |
| `{field: p, other, ..}` | records with those fields |
| `[a, b]`, `[head, ..tail]`, `[..]` | lists of exact length, or a prefix with a rest |
| `name is T`, `_ is T` | a dynamic value of runtime type `T` |
| `p | q` | either alternative |
| `p as name` | `p`, also binding the whole matched value |

The subject evaluates once and arms are tried in order. Captures become
visible only after the whole pattern matches. Alternatives must bind the same
names with the same types; `as` binds tighter than `|`. A guard `if cond` runs
after the pattern matches, and a false guard moves to the next arm. Guarded
arms never count toward exhaustiveness. List patterns check the length before
touching elements and apply only to `List` values. Type patterns apply only to
`Any`, erased `Record`, and unions; for a known shape use `.require(T)?`. One
more subject is allowed: a value of a validated type's base may be tested for
that type (`names is NonEmpty[Str]` on a `List[Str]`, 4.13). On a
union the tested type must be one of its members (`check.pattern-type`), and
unguarded type patterns that cover every member make the `match` exhaustive.
A statement `match` that misses a member is `check.non-exhaustive-match`,
as for an enum (6.8); a value `match` names the missing members in its
`check.match-value-exhaustive` error.

```xsh
{{.spec.type_patterns.source}}
```

`value is Pattern` is a `Bool` test with the same matcher. It cannot bind
names: write `outcome is Ok(_)`. Alternatives need grouping
(`value is (P | Q)`), and negation is `!(value is P)`. Testing a `Result` never
propagates. A true test narrows a stable binding in the selected branch.

An f-string in pattern position is a text pattern. It matches a `Str` of
that shape and binds each hole to the text the hole took:

```xsh
{{.spec.text_patterns.source}}
```

The literal parts must occur in the text in order, and the whole text is
matched. A hole is `{name}`, which binds a `Str`; `{_}`, which binds
nothing; or `{name:LETTER}`, which converts what it took. The hole grammar
is Python's format field read in reverse, as its `parse` library reads it,
and a letter keeps the meaning Python gives it:

| Spec | Binds | The text must be |
|---|---|---|
| none, `s` | `Str` | anything |
| `d` | `Int` | decimal digits, with an optional sign |
| `x`, `o`, `b` | `Int` | hexadecimal, octal, or binary digits, with an optional sign and an optional `0x`, `0o`, or `0b` |
| `f`, `e`, `g` | `Float` | a finite decimal number, with an optional fraction and exponent |

Each hole takes the shortest text that lets the rest of the pattern match.
It ends at the first place the literal after it occurs; the literal that
ends the pattern is matched at the end of the text, so the last hole takes
the rest. `f"{key}={value}"` splits `a=b=c` into `a` and `b=c`, and
`f"{stem}.txt"` takes `a.txt` from `a.txt.txt`. A hole may take the empty
text, which is where this differs from `parse`: `f"{key}={value}"` matches
`EMPTY=`. A typed hole takes its text the same way and then converts it.
Text that is not a value of the type, or an integer outside `Int`, makes the
pattern not match; no other split is tried. A pattern that does not match
is an arm that is not selected, like any other.

A text pattern is compiled when the program is checked, and three mistakes
are `check.text-pattern`: a spec that is not one of the letters above,
which includes every width, fill, alignment, sign, and precision; two holes
with no text between them, because where the first ends would be a guess;
and a subject that is not a `Str`. A hole binds and never evaluates, so one
that is not a name is `parse.text-pattern-hole`; to compare with computed
text, write `value == f"..."`. A name is bound once
(`check.pattern-binding`), `{{` and `}}` are literal braces, and escapes are
those of an f-string. In an `is` test every hole is `{_}`. A text pattern
never counts toward exhaustiveness, so a `match` over text ends in `else`.

```xsh
{{.spec.text_pattern_rejected.source}}
```

Taking text apart by position says less: `parts[1]` after a `split` fails at
run time where a pattern would not match, and a `starts_with` test followed
by a slice states the prefix twice. The opt-in `lint.prefer-text-pattern`
notes both shapes and rewrites neither, because a pattern's last hole keeps
any further separator where `split` makes another piece.
See the [XSHT lint notes](XSHT.md#lint) for how notes differ from warnings.

### 6.11 Conversion

`value as T` converts a value to another type, or fails. It is never a new
operation: each pair of types it accepts names an operation the language
already has, one that returns a `Result`, and the expression is that
operation under `?`.

| Value | `as` | Is exactly | Fails when |
|---|---|---|---|
| `Str` | `Int` | `text.parse_int()?` | the trimmed text is not an integer in `Int` range; a sign, a radix prefix, and `_` separators are read |
| `Str` | `UInt` | `text.parse_uint()?` | the trimmed text is not a run of decimal digits in range |
| `Str` | `Float` | `text.parse_float()?` | the trimmed text is not a number; exponents, `nan`, and `inf` are read |
| `Str` | `Path` | `Path.parse_bytes(bytes.from_text(text))?` | the text contains NUL |
| `Bytes` | `Str` | `data.utf8()?` | the bytes are not UTF-8 |
| `Bytes` | `Path` | `Path.parse_bytes(data)?` | the bytes contain NUL |
| `Int` | `UInt` | `n.require(UInt)?` | the value is negative |

```xsh
{{.spec.as_conversion.source}}
```

An `Int` or a `UInt` also converts to a bounded integer type (4.2):
`n as Port` is exactly `n.require(Port)?` and fails when the value is outside
the bounds. A bounded value converts as the integer it is, and text converts
in two steps, `(text as Int) as Port`.

The pair is the value's static type and the written type, matched exactly;
inside a generic callable, `value as Path` over a value whose type is still
unresolved requires that type to be `Str` or `Bytes`, and each call chooses
the row of the table for the type it passes (a call with any other type is a
check error). Every other pair is a check error (`check.conversion`), so no conversion
loses information without saying so. A `Float` does not convert to `Int`,
because the rounding is the author's choice (`.floor()`, `.ceil()`,
`.round()`); an `Int` does not convert to `Float` (`.float()`), nor a `Path`
to `Str` (`.display()` replaces bytes that are not UTF-8); an `Any` is
validated with `.require(T)` (5.3); an optional or a `Result` is handled
first; and a value that already has the type is not converted to it. The
stricter parsers `parse_int_decimal` and `parse_uint_positive` have no `as`
spelling. A propagated operation of the table has one spelling, the
conversion: `lint.prefer-as-conversion` rewrites `text.parse_int()?` as
`text as Int`, and likewise for each row.

```xsh
{{.spec.conversion_pair.source}}
```

A failed conversion propagates as `?` on its operation would (8.3): it
leaves the nearest propagation boundary with the operation's error, a `try`
captures it, it needs the `error` effect in a restricted proc, and in a pure
function whose return type is not a `Result` it is `check.try-context`. To
keep the failure as a value, call the operation: `text.parse_int() ?? 0`.

```xsh
{{.spec.conversion_context.source}}
```

`as` binds tighter than every binary operator and looser than a prefix, and
chains to the left: `a * b as Int` converts `b`, `text as Int + 1` adds one
to the converted value, and `-n as UInt` converts `-n`, so negating a
converted value is written `-(text as Int)`. A conversion takes no suffix,
because its type reads a following `.`, `[`, or `?` as part of itself: write
`(text as Int).float()`. `text as Int?` names the optional type and is
rejected.

`as` is a contextual word. Three other forms use it; each is decided by
position before a conversion is considered:

- `use M as N` renames a module (3.3). A `use` statement holds no
  expression.
- In a pattern, `PATTERN as NAME` binds the matched value (6.10). After `is`,
  an `as` therefore belongs to the pattern, where a test rejects it
  (`check.pattern-test-binding`); it never converts the test's result. The
  subject of `is` and of `match` is an expression and may convert:
  `match field as Int { ... }`, `field as Int is 0`.
- In `atomically replace DEST as NAME { ... }` (8.7), the `as` that ends the
  destination is the first one outside brackets that stands directly before
  a name and `{`. Every earlier `as` is part of the destination, so
  `atomically replace target as Path as tmp { ... }` converts `target`.

A statement that begins with a name or a `.name` chain followed by a word is
a command (10.1), except where the word continues an expression: an operator,
`is`, or `as`. `count as UInt` alone on a line is therefore a conversion and
never runs a command named `count`, and the grouping `(count as UInt)` is
redundant there as it is anywhere else (`check.redundant-parens`). A command
that takes the text `as` as its first argument quotes it or uses `run`:
`run label "as" draft`.

## 7. Bindings And Assignment

`let` bindings are immutable and `var` bindings are mutable. Both may
destructure records:

```xsh
{{.spec.destructuring.source}}
```

A field may bind its own name, rename (`version: v`), or nest. `..` ignores
the remaining fields and `_` discards a value. The source evaluates once, and
all fields are selected before any name becomes visible. Destructuring an
`Any` requires a checked schema first. The same targets work in `for`,
comprehensions, and `guard let`. `export let` takes only a simple name, and
function parameters never destructure.

`_` is a discard, not a variable: `let _ = expr` evaluates `expr` and drops it,
and may repeat.

Assignment targets are a mutable local binding, optionally followed by field,
map-key, and list-index selectors: `config.build.jobs = 8`,
`counts[name] = 1`, `rows[i] = row`. List indices must be in range (no
appending or slice assignment), and `Str`/`Bytes` are immutable. Compound
operators `+=`, `-=`, `*=`, `/=`, `%=` follow the binary operator rules, and
the result must keep the target's type. Selectors evaluate once in path order,
then the right side, then the update commits; a failed update leaves the
target unchanged. A compound operator reads the target's current value when
it commits, after the right side: `x += e` evaluates `e` and then reads `x`,
so it differs from `x = x + e`, which reads `x` first, exactly when `e`
assigns `x`. Assignment produces `Unit`. Earlier aliases keep their old
contents.

Pure functions may assign to their own local `var`s, including their fields
and entries, but not to parameters, captured bindings, or module bindings.

## 8. Statements, Values, And Results

### 8.1 Statement and value position

Every expression is checked either in statement position, where its value is
not used, or in value position, where it is. Value positions are initializers,
arguments, operands, explicit `return`/`yield`/`break` payloads, conditions,
and the tail of a body whose enclosing function, block, callback, or capture
consumes a value, and the final top-level statement of a script, whose `Int`
or `UInt` value is the exit status (3.1). Everything else is statement
position: other top-level statements, statements in a statement block
(`if`, `match`, loop, and lexical block bodies used as statements), non-tail
statements in a body, and the tail of a body whose result type is `Unit` or
`Result[Unit]`.

In statement position:

- A `Unit` value is discarded.
- A `Result[Unit]` propagates its failure automatically; success continues.
- A plain `run` asserts success (see 11.2).
- A `Bool` is an error (`check.bool-statement`). It is neither an assertion
  nor silently dropped; write `assert cond` or `let _ = cond`.
- `run.status` discards its status (11.1).
- Any other value-producing expression, including `Result[T]` for non-`Unit`
  `T`, `Status`, optionals, and `Any`, is an error (`check.ignored-result`; a
  declared `Unit` tail reports it as a type mismatch). Bind it, return it, use
  it as the tail, or discard it with `let _ = ...`. A discarded collection
  update such as `items.push(x)` is reported as the mistake it usually is:
  the call returns the updated copy and leaves `items` unchanged.
- The propagated value of a call to a standard function registered as
  *discardable* is discarded: `test.expect(ctx, source, status: 0)?` is a
  statement. The mark is a fact of the function's signature in the API
  registry, and `test.expect` is the only function that has it. It covers the
  success value alone: without `?` the statement is still a dropped
  `Result[T]`, and the failure propagates as from any other call. Binding the
  value only to discard it, `let _ = test.expect(...)?`, is
  `lint.redundant-discard`.

Every callable tail in value position is data. A `Bool` tail returns its value,
including `false`; a `Result` tail is returned as a value, not unwrapped.

### 8.2 `assert`

```xsh
{{.spec.assert.source}}
```

`assert condition[, message]` is the only assertion form. It is a `Unit`
statement; the condition must be a concrete `Bool` (not `Any`, `Status`,
optional, or `Result`) and the message a `Str`. The condition runs once. When
it is false, the message (if any) runs, and the assertion propagates
`AssertionError.Failed(message)` like any other `Err`: it obeys `try` and
`retry`, runs cleanup, and requires the `error` effect in a restricted proc.
The failure report includes the condition text, the left and right operands of
a failed comparison and the operands
of `and`/`or` conditions (without evaluating skipped ones). Assertions are
always enabled and need no test context. A successful assertion narrows like a
guard (5.4).

### 8.3 Propagation with `?`

`expr?` requires `expr` to be a `Result`. On `Ok(v)` it yields `v`. On
`Err(e)` it leaves the nearest propagation boundary:

| Context | Effect of `?` on `Err` |
|---|---|
| inside `try { ... }` | the `try` produces `Err(e)` |
| inside a `retry` attempt | that attempt fails |
| a function returning `Result[T, F]` | the function returns `Err(e)`; `E` must fit `F` |
| a proc returning a non-`Result` type | the call itself fails; the failure keeps unwinding through callers until a `try`, `retry`, or the top level captures it |
| top level | the script prints a traceback and exits `3` |

A pure function whose return type is not a `Result` cannot use `?`, and a
statement-position `Result[Unit]` cannot propagate there either
(`check.try-context`): outside a `try` or `retry`, neither has anywhere to go
but the function's `Result`. Error handler blocks, `if`, `match`, loops, and bare
blocks are not boundaries. In a restricted proc, `?` that can leave the proc
requires the `error` effect.

`expr?.name`, `expr?.method(...)`, and `expr?[i]` on a `Result` are this
operator followed by the access (6.7).

A conversion `value as T` (6.11) is its operation followed by this operator,
so every row of the table and every rule of this section applies to a failed
conversion as it does to a `?`.

`expr ?` with a space is the same operator in expression context. In a command
argument, a separated `?` belongs to the whole command or run form: write
`expr?` or `(expr?)` to propagate inside one argument.

A statement-position `Result[Unit]` propagates without `?` (8.1), so
`tmp.mkdir()?` as a statement says it twice. The statement form has no `?`:
`lint.redundant-propagation` removes it from a call, and
`lint.redundant-scope-propagation` from a `cd`, `env`, `try`, or `retry` block.
Both leave a `?` whose operand would otherwise be the value of its body, such
as the tail of a `try` block that is bound.

Two more statements fail without `?` and are written without it: a plain
`run` statement, which fails with its command (11.1), and `defer call()` or
`errdefer call()` whose call is a `Result[Unit]`, which fails its action
(8.7). `run make ?` and `defer root.close()?` behave exactly as the bare
forms do, with the same error, traceback, and cleanup order, and
`lint.redundant-propagation` removes the `?` from each. A plain `run` that is
the value of its body is a `Status`, and there `?` is its propagation. A
capturing run form (`run.text`, `run.bytes`, `run.capture`, `run.stream`)
fails with its command in every position, so a `?` after one is removed the
same way (11.1).

A stream pull fails the same way. When a `for` loop, a comprehension, a
pipeline, or a delegating `yield @` pulls from a stream whose producer or host
source fails, the failure leaves the nearest propagation boundary of the table
above from the pulling site, as `?` there would. A function returning a
`Result` returns it as its `Err`; a function that returns another type fails
its call.

The checker holds every pull to the error type of a function that returns its
failure: in a function returning `Result[T, E]` outside a `try`, `Error` must
fit `E`, as for `?`. A pull is the source of a `for` loop or a comprehension, a
delegating `yield @`, the input of a structured pipeline and the stream given
to `zip`, a stream that a `flat-map` callback returns, the receiver of
`Stream.collect()`, and a stream passed to a standard function that does not
return the failure as its own `Err`, such as `archive.list` and
`archive.extract` (`hash.digest_stream` returns it). The source of a `for`
loop or a comprehension and a `yield @` are also held to the effect clause and
to a `Result`-returning context, as `?` is; the other pulls transport the
failure out of a function that returns another type, a producer, or a `try`.
A stream whose producer cannot fail is exempt. An inferred pipeline input is
not held to the rule (9.2). So
`proc total() -> Result[Int, Narrow] { Ok(numbers() |> count()) }` is rejected
with `check.try-error` when `numbers()` may fail; return `Result[Int, Error]`
or handle the failure inside a `try`.

A `Result` propagates without `?` only in a control position, where it
cannot be a value. There are two. A statement-position `Result[Unit]` is one
(8.1). A `Result[Bool]` condition is the other:

```xsh
{{.spec.condition_propagation.source}}
```

The control positions of a condition are the condition itself, in `if`,
`else if`, `while`, `guard cond else`, and a postfix `when` or `unless`,
whether the `if` is a statement or a value; the operand of `!` when the `!`
is in a control position; and each operand of `and` and `or` when that
expression is in a control position. Parentheses change nothing. No other
part of a condition is one: not an operand of a comparison or of any other
operator, not a call argument or a receiver, and not the subject of `is`. A
`Result` there is data and needs `?`, as it does in a binding, an argument, or
a return. The conditions of `assert` (8.2) and of a `match` arm's `if` are not
control positions either: both take a concrete `Bool`.

A `Result[Bool]` in a control position evaluates exactly as it would under
`?`. `Ok(b)` gives `b`, and `Err(e)` leaves the nearest propagation boundary
of the table above; `and` and `or` still skip the operand they do not need,
and an operand that is skipped does not fail. Like a statement, it requires
the `error` effect in a restricted proc, and in a pure function whose return
type is not a `Result` it is `check.try-context` outside a `try` or `retry`.
A `Result` of any other type is still not a condition (`check.if-condition`).
`lint.redundant-propagation` removes the `?` from a `Result[Bool]` in a
control position, as it does from a statement.

`?` passes on a failure that already exists. A function that detects a
failure itself states it with `fail` (8.6), or with `assert` (8.2) when a
false condition is the whole report.

### 8.4 Fallback with `??`

`left ?? fallback` yields the `Ok` payload of a `Result`, or a non-null
optional value; otherwise it evaluates and yields `fallback`, which must have
the success type. It is lazy and right-associative.

An error handler block receives the error:

```xsh
{{.spec.fallback_handler.source}}
```

The handler takes exactly one parameter, written `|name|` (or `|_|` to ignore
it) or left implicit as `.`: `load() ?? { .message }` (6.9). A handler with
neither is an error (`check.fallback-block-params`). The parameter is
immutable and has the Result's exact error type. The tail must have the success type; a `Bool` tail
is a value. The handler creates no boundary: `return`, `break`, `continue`,
and `?` inside it target the enclosing function, loop, or capture. Optional
values have no error and cannot use a handler parameter.

A fallback gives the missing case a value, so it suits a value that needs no
second look. `let title = titles.get(key) ?? ""` followed by a test of
`title` against `""` asks about the missing case after merging it with an
empty title; a conditional binding (8.6) keeps the two apart:

```xsh
{{.spec.empty_sentinel.source}}
```

`lint.empty-sentinel` notes a `Str?` or `Result[Str]` bound through
`?? ""` whose binding a later statement of the same block compares with `""`
or asks `.is_empty()`. It offers no rewrite, because the two programs differ
when the value is present and empty. See the [XSHT lint notes](XSHT.md#lint)
for how notes differ from warnings.

### 8.5 Results as values

`Ok(value)` and `Err(error)` construct results; `Ok()` is `Ok(Unit)`. A
function declared `-> Result[T]` may return or tail-produce either a
`Result[T]` or a plain `T`, which is wrapped in `Ok`. A `Result[Unit]` body may
simply finish. Ignoring a value-producing `Result` is an error; `let _ =`
discards one deliberately.

A tail that is a bare block (6.9), or a branch of a tail `if` or `match`, is
still the function's tail, so its own last statement follows the same rule.
A scope there (`try`, `cd`, `env`, `tempdir`, `within`; 8.8, 10.4) does not:
its value is a `Result` of its body's tail, so the body's tail must be the
plain `T`, and a `Result` there is propagated with `?`:

```xsh
{{.spec.block_tail.source}}
```

```xsh
{{.spec.scope_result_tail.source}}
```

A constructor takes its payload and error types from the expected type. Where
a `Result[T, E]?` is expected, `Ok(...)` and `Err(...)` are checked against
the `Result[T, E]` under the `?`, since neither is `null`: `Ok(7)` has the
error type `E`, and `Err(.Variant(...))` selects the variant from `E`
(6.8). An `Err` keeps the expected success type even though it carries only
an error payload. This also applies when the result is stored in a typed local
or passed to an inferred generic parameter.

When a generic call leaves only an `Ok` constructor's error type unknown,
inference waits for all actual arguments before defaulting it to `Error`.
Later arguments can therefore supply a nominal error type regardless of named
argument order. An error type related to a function input remains part of its
inferred scheme. Bare `Ok(value)` without an expected type still uses `Error`.

`result.context(kind, message)` returns `Ok` unchanged and adds a diagnostic
context frame to an `Err`.

### 8.6 Control flow

Conditions are `Bool` or `Status` (true when `status.ok`). There is no
truthiness. Each branch is its own scope.

`for` iterates a `List`, `Stream`, `Map` (items `{key, value}` in key order),
`Str` (one-scalar strings), or `Bytes` (byte values as `Int`), including a
`Result`-wrapped source whose `Err` propagates. The source evaluates once, and
the loop sees a snapshot: reassigning the source inside the loop does not
change the iteration. A pipeline as the source is consumed item by item (see
13.2). The loop binding is immutable.

`for index, item in source { ... }` also binds each item's position, counting
from zero. It is sugar, defined by its expansion:

```xsh
{{.spec.for_index.source}}
```

means exactly

```xsh
{{.spec.for_index.desugared}}
```

So the source is a `List` or a `Stream`, the input of a structured pipeline
(13.1), evaluated once and consumed item by item; the index is an `Int`; both
bindings are immutable and in scope for the block only; and `break` and
`continue` target the loop. Diagnostics about the source are those of the
pipeline input (`check.stream-input`), so a `Map`, `Str`, or `Bytes` has no
index form. The item takes any loop binding, including a record destructuring
(`for i, {name, size} in entries`); the index is a name
(`parse.for-index`):

```xsh
{{.spec.for_index_binding.source}}
```

A `var i = 0` counter that only walks a list (`while i < xs.len()`, with
`let x = xs[i]` first and `i += 1` last) is this loop, or a plain `for` over
the list or a slice of it when the body never reads the counter;
`lint.prefer-for-index` rewrites it where the two are the same program.

`loop { ... }` repeats until `break`; `break value` makes the loop an
expression with that value. `break` and `continue` target the nearest loop in
the same callable or stage callback. A stage callback cannot break or continue
an enclosing loop; loops created inside its own block remain valid targets.

`for _ in range(count) { ... }` runs its block `count` times. The count is an
`Int` evaluated once before the first iteration, a count of zero runs the block
no times, and a negative count runs it `-count` times because `range` then
counts down from zero. `repeat count times { ... }` is `parse.repeat-statement`,
reported with the `for _ in range(count)` line to write:

```xsh
{{.spec.repeat_statement.source}}
```

Eager `range` and stream `repeat` materialization failures raise catchable
`HostIo` errors carrying `errno: ENOMEM`, including capacity overflow.
`bytes.zero` returns the same host failure in its `Err` result.

`wait until condition within limit` tests a condition again and again until
it holds, and fails when the limit passes first. It is sugar, defined by its
expansion:

```xsh
{{.spec.wait_until.source}}
```

means exactly

```xsh
{{.spec.wait_until.desugared}}
```

So the statement is a `within` scope (10.4) around a loop, and everything
about deadlines said there holds here. The condition is tested first, before
any sleep, and a condition that holds ends the statement at once. When the
limit passes, the statement fails with the `Error` a `within` scope returns,
which implements `Timeout`; the failure propagates as a statement's does
(8.3), so a `try` around the statement captures it. The deadline interrupts
the sleep between two tests and is noticed between the statements of the
condition's callees, so the statement ends at the limit, not at the next
test, and the condition is not tested once more as the limit passes. The
condition is in a control position (8.3): a `Result[Bool]` propagates without
`?`, and its failure leaves the statement as it would leave an `if`. The
statement needs the `time` effect, and the `error` effect in a restricted
proc.

`every interval` names the time slept between two tests; without it the
interval is `100ms`. `backoff first..cap` sleeps `first` after the first test
that fails and twice as long after each later one, never longer than `cap`:

```xsh
wait until ! lease.exists() within patience backoff 100ms..5s
```

Its expansion keeps the interval in a variable, so `xsht desugar` shows the
doubling. Nothing is added to an interval at random. An interval of `0ms`
tests again without sleeping, and a first interval of `0ms` never grows. The
limit and each interval is a duration literal or a name with any `.field`s,
read once when the statement starts; bind any other expression to a name
first. The `..` of a backoff is two dots with nothing between them.

`until` directly after `wait` begins this statement, which has no value and
takes no postfix guard. `lint.prefer-wait-until` notes a `while`
loop that sleeps with `time.sleep` and counts its rounds. It is a note,
and `--fix` never applies it, because no such loop is this
statement: the loop fails with the error it wrote and counts sleeps, and the
statement fails with `Timeout` after elapsed time. It shows the statement
for a plain loop that fails when it gives up, and shows none for a loop that
falls through to the code after it, which would then no longer run on a
timeout.

`return`, `break`, `continue`, `yield`, `exit`, and `fail` accept a postfix
guard:

```xsh
{{.spec.guard_modifiers.source}}
```

Both are sugar, defined by their expansions. `statement when cond`:

```xsh
{{.spec.when.source}}
```

means exactly

```xsh
{{.spec.when.desugared}}
```

and `statement unless cond`:

```xsh
{{.spec.unless.source}}
```

means exactly

```xsh
{{.spec.unless.desugared}}
```

So the condition runs first and the payload runs only if selected, the
condition is a `Bool` or a `Status` and is never negated, and its diagnostics
are those of an `if` condition (`check.if-condition`). A guarded statement can
fall through, so it does not end a block, but when its payload leaves the
block the following statements may rely on the opposite of the condition, as
after the `if`. Group a run payload: `return (run.status make) when ready`;
without parentheses `when ready` would become argv words.

An expression statement, an assignment, and a `print` or `eprint` statement
accept the same guard, with the same expansion:

```xsh
{{.spec.guarded_statements.source}}
```

means exactly

```xsh
{{.spec.guarded_statements.desugared}}
```

No other statement takes one. A binding is not guarded because its name would
be bound inside the branch, and a command other than `print` and `eprint`
reads `when` and `unless` as argument words, as a run form does. In a `print`
or `eprint` statement a bare word `when` or `unless` always begins the guard;
quote the word to print it. An assignment whose value is a run form is
guarded after the form's `?` or with the form in parentheses. A statement
that begins with a bare or dotted name followed by a space is a command, so
`cleanup when done` passes two words to `cleanup`; write the call
`cleanup() when done`.

`guard cond else { ... }` continues when `cond` holds and otherwise runs the
block. It is sugar too:

```xsh
{{.spec.guard_else.source}}
```

means exactly

```xsh
{{.spec.guard_else.desugared}}
```

with one rule the `if` does not have: the block must leave the enclosing
continuation on every path (by `return`, `break`, `continue`, or `exit`), or
the checker reports `check.guard-fallthrough`. A
fallible call is not termination. The block takes no parameter and creates no
boundary.

A block that holds one `fail` is the usual guard:

```xsh
{{.spec.guard_fail.source}}
```

means exactly

```xsh
{{.spec.guard_fail.desugared}}
```

which is also what `fail ... unless cond` means. `guard COND else fail MSG`
without braces is `parse.guard-else-fail`.

`fail message` returns from the enclosing function with an error that carries
`message`. It is sugar:

```xsh
{{.spec.fail.source}}
```

means exactly

```xsh
{{.spec.fail.desugared}}
```

So it is a `return`: it leaves the function and not an enclosing `try` or
`retry`, deferred cleanup runs, it ends a block the way `return` does, and it
accepts a postfix guard (`fail "no input" unless ready`). The message is a
`Str` evaluated once. The error is a plain `Error` (4.10), so the function
must return a `Result` whose error type is `Error`, as `Result[T]` is; in any
other function, and at the top level of a script
(`check.return-outside-callable`), the diagnostics are those of the `return`.
Use `fail` for a failure that callers report and do not branch on, and a
declared family for one they match. `lint.prefer-fail` reports private
message-only families as candidates for an intentional source migration;
it does not replace their constructors with plain errors or delete a family
that remains in use. Such a replacement changes the nominal error, uncaught
diagnostic, and runtime matching behavior. Its safe leading-dot return fixes
preserve the declared family and variant.

A function that declares an error family fails with one of its variants,
written in the leading-dot form (5.5): `fail .Offline()` means exactly
`return Err(.Offline())`. The variant comes from the declared return type and
from nowhere else, so in a function whose error type is `Error`, or is
inferred, `fail .Name(...)` is `check.inferred-variant`. An operand that is
not a leading-dot name, alone or called, is a message; a qualified
constructor is not a message, so `fail FetchError.Offline()` is a type error.

`fail` carries no cause. To keep the error being replaced as the cause of the
new one (4.10), return the `Err` with `cause:`:

```xsh
{{.spec.fail_because.source}}
```

`fail "loading index" because problem` is `parse.fail-because`; write
`return Err(error.failure("loading index"), cause: problem)`. The message or
variant is evaluated before the cause, which must be an error value; its
diagnostics are those of the `cause:` argument. `lint.prefer-fail` also
rewrites a `return Err(.Name(...))` to this statement, and leaves an `Err` that
carries `cause:`.

`fail` is not a reserved word. A statement is a `fail` statement when it
begins with the word `fail` followed, after a space on the same line, by its
message or variant, in the position where a command named `fail` would
otherwise be read (10.1); `fail = 1`, `fail(1)`, and `test.fail("...")` are an
assignment and two calls, and `fail as Int` and `fail is Int` are a conversion
and a test of a binding named `fail`. A proc named `fail` is called with
parentheses.

`guard let target = expr else { ... }` binds `target` (with an optional type
annotation) when `expr` succeeds and otherwise runs the block. `expr`
evaluates once, and its type selects the form:

- `Result[T, E]`: `Ok` binds its payload as `T`. `Err` runs the block, which
  may name the error: `else { |failure| ... }`.
- `T?`: any value but `null` is bound as `T`. `null` runs the block. A null
  value carries no error, so the block takes no parameter
  (`check.block-params`).

Either way nothing is bound when the block runs, so like the block of
`guard cond` it must leave the enclosing continuation
(`check.guard-fallthrough`).

When an unresolved method call has only `Result`-returning candidates, a
`guard let` on that call uses the Result form while its receiver is inferred.

```xsh
{{.spec.optional_binding.source}}
```

Any other type is `check.guard-binding`. The outermost type decides: a
`Result[T?]` is a Result binding whose target is still `T?`, so `Ok(null)`
binds `null` and only `Err` runs the block; a `Result[T]?` is an optional
binding, where only `null` runs the block and the target is the `Result[T]`.
Inside a loop the block may `break` or `continue`. `guard let` is a core
form, not sugar: its binding belongs to the enclosing block, and no other
statement binds a name there from inside a branch.

```xsh
{{.spec.optional_binding_handler.source}}
```

`if let pattern = subject` and `while let pattern = subject` test a pattern.
They do not unwrap a `Result` implicitly: write `if let Ok(value) = result`.
Captures are immutable and visible only in the selected branch or iteration.
A pattern that cannot fail is rejected
(`check.irrefutable-pattern-condition`), except over an optional subject,
where it is an optional binding: `if let name = subject` with `subject: T?`
takes the `else` branch (and `while let` ends the loop) on `null`, and
otherwise matches the pattern against the value as a `T`. A pattern that can
fail on its own is matched against an optional subject as it is, with no
unwrapping. Over a value of an enum or of one error family only a catch-all
cannot fail: variant and facet patterns that together cover every variant
(6.8) are still a condition, so `if let One(value) = only` is accepted for an
enum with the single variant `One`.

An optional binding also narrows its subject (5.4): after
`guard let name = subject else { ... }`, and inside the branch or body selected
by `if let name = subject` or `while let name = subject`, a `subject` that is
a binding or a known field path has type `T`, as after `subject != null`.

Several fallible initializers share one handler by capturing them with `try`
(8.8) and matching the result; only the initializers sit inside the capture, so
a failure of the code that follows is not caught:

```xsh
{{.spec.try_match_setup.source}}
```

A `with` takes no `else` handler, and one is rejected with
`parse.with-handler`:

```xsh
{{.spec.with_handler.source}}
```

Parameterized blocks always put the parameters inside the brace:
`{ |name| ... }`, except a `tempdir` scope (10.4), whose name after the word
`tempdir` is its parameter. Plain conditional branches, `guard` failure blocks,
and deferred blocks take no parameters.

### 8.7 `defer`

`defer action` or `defer { ... }` registers cleanup for the enclosing block.
Registration runs nothing. Actions run in last-in, first-out order when
control leaves the block for any reason: normal completion, propagation,
runtime failure, `return`, `break`, `continue`, or cancellation.

A deferred block resolves names at registration but reads their values when it
runs; snapshot an earlier value with `let`. Its statements are in statement
position, so a failing `Result[Unit]` stops that action, and a deferred
expression that is a `Result[Unit]` fails its action the same way, with or
without `?`. Other actions still
run. The original failure stays primary; if there was none, the first cleanup
failure becomes primary, and later cleanup failures are reported with their
locations. A primary cleanup failure in a function that returns a `Result` is
the `Err` that function returns, from any of its blocks, so its caller matches
or propagates it like any other; in any other function it is a failure of the
call, which `try` captures. A deferred block cannot `return`, `yield`, `break`, or `continue`
out of its body. Owned open streams, process handles, and network jobs are
stopped before the block's defers run; roots and locks still owned by the block
are released after its defers (11.8).

`errdefer action` or `errdefer { ... }` registers cleanup that runs only when
control leaves the enclosing block with an error:

```xsh
{{.spec.errdefer.source}}
```

It is registered, ordered, and checked exactly like `defer`: `defer` and
`errdefer` actions of one block share one last-in, first-out order, and an
`errdefer` action that is not due is skipped in its place. A block leaves with
an error when

- a failure propagates out of it: `?` on an `Err`, a failed
  statement-position `Result[Unit]`, a failed plain `run`, a failed `assert`,
  or a runtime failure, whether the failure then leaves the function or stops
  at an enclosing `try` or `retry`;
- the function returns an `Err` through it, by `return` or as the function's
  tail value;
- `exit` with a nonzero status, or cancellation (12.1), unwinds through it; or
- one of its own deferred actions, registered later, fails.

It leaves without an error on normal completion, on `break` and `continue`,
when the function returns any other value, and when `exit 0` unwinds through
it: a deliberate exit in success is not an error, so only `defer` actions
run. The status is the evaluated one, whatever expression wrote it. An `Err` that is the tail of a
value block is that block's value, not a failure. A block inside `try` that the captured failure passes through leaves with an
error; the block that contains the `try` does not. Each `retry` attempt is a
block, so a failed attempt runs its `errdefer` actions before the next
attempt. A stream producer that its consumer stops early leaves without an
error. A failing `errdefer` action is a cleanup failure like any other: the
failure that triggered it stays primary, the other actions still run, and the
cleanup failure is reported with its location. At the top level, the scope is
the script, and it leaves with an error when the script fails, is canceled,
or exits with a nonzero status, including when a signal hook ends the run with
a nonzero status after the script's outcome was decided as success (12.2):
the `errdefer` actions its cleanup has not yet passed then run.

A `tempdir` scope (10.4) removes its directory with a deferred action of this
kind, registered before the body runs. A `with` resource scope (10.4)
releases each bound resource after the body's defers and returns a release
failure as its `Err`. Ordinary blocks also release owned `FsRoot`, `FsLock` and
`SshSession` capabilities after their defers (11.8); use `with` when code must observe a
release failure. The `with` form groups a resource binding and its body.

`atomically replace dest as name { ... }` publishes a file that something
other than XSH writes (an archiver, a compiler, an image builder): the block
writes to a temporary path beside the destination, and the path is renamed
over the destination once the block has finished. It is sugar, defined by its
expansion:

```xsh
{{.spec.atomically.source}}
```

means exactly

```xsh
{{.spec.atomically.desugared}}
```

So the destination is a `Path` evaluated once, and `name` is an immutable
`Path` in scope for the body only. `fs.temp_sibling` (15) names it:
`.NAME.RANDOM.tmp` in the destination's directory, where `NAME` is the
destination's final component and `RANDOM` is drawn anew each time the
statement runs, the way `write_atomic` names its own temporary file. `NAME`
is shortened when the full name would not fit: the name is at most 255 bytes,
so a `NAME` longer than 243 bytes is cut from its end, by bytes. Nothing
is at the path when the body starts, and nothing is created there for it, so
the body may produce a file or a directory. The local that holds the
destination has no spelling in source, and `xsht desugar` prints it under a
fresh name. "Atomically" means visibility by rename within one directory:
another process sees the old destination or the complete new one, never a
partial file. It promises nothing about a crash; call `fs.fsync` in the body,
as above, when the contents must be durable before they are visible.

Two writers to one destination, or to two destinations in one directory, never
share a temporary file: each runs with a name of its own, and of two that
replace the same destination the one that renames last wins. The name is
unused when it is drawn and is not reserved, by a lock or by creating a file
there: the body has to be free to make the path itself, as a directory, or
through a producer that refuses a path that exists. So the names differ by
chance. `RANDOM` is six letters and digits, and a name that exists is never
drawn, which leaves one window: two runs that draw the same name before
either has produced anything at it, about one chance in 56 billion for two
statements that start together on one destination. Those two would write one
path, and the destination could receive a mix of both or a file that is
still being written; nothing detects it. A program that cannot accept that
holds an `fs.lock` on a lock file of its own around the statement. A run
that is killed
leaves its temporary file behind; a later run neither publishes nor removes
it, because it never uses that name.

The rename is the last step and runs only when the body ran to its end: it
replaces an existing destination (`overwrite: true`) and fails, as `Path.rename`
does, when the body produced nothing at the path or the destination's
directory does not exist. The deferred removal runs however control leaves the
statement, after the body's own defers, and follows the `defer` rules above;
after a rename there is nothing there to remove. Leaving the body early
publishes nothing: a body that fails, or that leaves by `return`, `break`,
`continue`, or `exit`, leaves the destination untouched and the temporary file
removed, whether or not the early exit is an error. A body that leaves on
every path can never replace its destination, and
`lint.atomically-never-replaces` reports it. The body's last statement is in
statement position: a failed `Result[Unit]` there propagates before the
rename, and any other value is rejected as ignored. The statement produces no
value: a failed rename propagates like any other failure of the statement, so
`try` around it captures one `Result[Unit]`. It needs the `fs` effect, and the
`error` effect where a failure can leave a restricted proc. The temporary name
ends in `.tmp`, so a producer that chooses a format by file extension must be
told the format. A statement is an `atomically replace` statement when it
begins with the words `atomically` and `replace` on one line; `atomically`
is reserved, `replace` is a word only there, and the destination is a head
expression like the source of
a `for`. It ends at the `as` that stands directly before the name and the `{`
of the body, outside every bracket the destination opens: a pattern test
there keeps an alias of its own only inside brackets or before that word
(`atomically replace (kind is Image as image) as partial {`). The words
`atomically replace`, like the three that begin a `tempdir NAME at PATH`
scope, never begin a command. `Path.write_atomic` (15) is the same publication for bytes the
program already holds.

### 8.8 `try`, `retry`, and `ctx`

`try { ... }` evaluates a block once and captures its failures as data:

```xsh
{{.spec.try_block.source}}
```

Normal completion yields `Ok(tail)`; an empty body yields `Ok(Unit)`. A
`Result` tail stays nested (`try { op() }` is `Result[Result[T]]`; write
`try { op()? }`). Explicit `?`, failed conversions (`value as T`),
statement-position `Result[Unit]` failures,
failed assertions, failed plain `run` statements, and the `Map[UInt, V]` key
`Schema` failure (6.6) inside the block become `Err`. `return`, `break`, and `continue` keep their ordinary targets, so
`return Err(e)` leaves the function while `Err(e)?` stops at the `try`. Runtime
type failures, other runtime failures such as `index-out-of-range`,
`division-by-zero` and `integer-overflow`, `exit`, and cancellation are not
captured. The tail value is
computed before the block's defers run; a cleanup failure becomes the `Err`
when the body succeeded. The error type is the narrowest common family, or
`Error`. A block that can only fail needs a `Result` annotation for its success
type.

`try` directly before a run form captures that one form: `try run.text cmd`
is the form's `Result` as a value (11.1). A run form inside a `try` block
fails into the block like any other failure, so `try { run.text cmd }` is a
`Result[Str]` and not a nested one.

`retry [delays] { ... }` re-runs a block on failure:

```xsh
{{.spec.retry.source}}
```

The delay list (each a `Duration`) evaluates once before the first attempt.
The block runs, then again after each delay while attempts fail, so an empty
list means exactly one attempt. Inside an attempt, `?` fails the attempt
rather than the enclosing function and needs no `error` effect; `return`,
`break`, and `continue` keep their ordinary targets; a stream producer cannot
`yield` from an attempt (`check.yield`). Each attempt is a scope
whose defers run before the next attempt or the final result. The optional
`on (pattern)` selects which errors to retry, using the non-binding pattern
rules; any other failure returns at once without consuming a delay. The result
is `Ok(value)` from the first successful attempt or `Err` from the last failed
one. A non-empty delay list requires the `time` effect. Each attempt emits a
`retry.attempt` trace event.

`retry backoff first..cap within limit { ... }` computes the delays in place
of a written list:

```xsh
{{.spec.retry_backoff.source}}
```

The three durations are written as in a `wait until` statement (8.6) and
evaluate once, in that order, before the first attempt. The delay after the
first failed attempt is `first`, and each later delay is twice the one before
it, never longer than `cap`. A delay is taken only if it would end within
`limit`, measured from the start of the first attempt; otherwise the attempt
that just failed was the last, and its `Err` is the result. So `limit` bounds
when an attempt may start. It does not interrupt an attempt that is running,
and the form never fails with `Timeout` of its own: put the `retry` in a
`within` scope (10.4) for a deadline that stops the work. Every other rule is
that of a written list, the optional `on (pattern)` included; the form always
requires the `time` effect. The `max_attempts` of its `retry.attempt` events
is the count the durations allow if no attempt took any time.

`ctx description { ... }` labels failures that leave its body:

```xsh
{{.spec.ctx.source}}
```

The `Str` description evaluates once on entry. When a failure propagates out
of the body, after the body's own cleanup, it gains one context frame (shown
in tracebacks) with the description and the region's span. The error's
identity, payload, and earlier contexts are unchanged. Values returned as data
are not annotated. The body has the ordinary statement or value-block meaning,
and `ctx` remains an ordinary identifier outside this form. Use `ctx` to add
context to the same failure, and `Err(new, cause: old)` to translate into a
different one.

### 8.9 `exit`

`exit status` ends the script with `status` as a deliberate exit. It is not an
error: no traceback is printed and `try` does not capture it. Deferred cleanup
runs while unwinding, and the status is an `Int` expression from 0 to 255
(12.3), evaluated once. Every `defer` action of the scopes it unwinds runs;
their `errdefer` actions (8.7) run when the status is not zero and are skipped
by `exit 0`.

`exit` requires the `process` effect. An omitted proc effect clause infers
that requirement; pure functions and `without process` regions reject it.

```xsh
{{.spec.exit.source}}
```

`exit` never completes, so a block that ends with it leaves its continuation:
`guard ready else { exit 1 }` satisfies the guard, and the other branch of
`if ok { value } else { exit 1 }` decides the value. It accepts a postfix
guard (8.6): `exit 1 unless ready`.

`exit` is not a reserved word. A statement is an `exit` statement when it
begins with the word `exit` followed, on the same line, by its status, in the
position where a command named `exit` would otherwise be read (10.1);
`exit = 1`, `exit + 1`, and `exit(1)` are an assignment, an expression, and a
call of a binding named `exit`, and `exit as Int` is a conversion of one.

The function `abort(status)` that `exit` replaced is gone, and a call of it is
`check.removed-abort`. Where the call is a statement the diagnostic carries
the rewrite to `exit status`, which `xsht lint --fix` applies; a call used as
an operand has to be moved into a statement by hand, and the `force` argument,
which skipped deferred cleanup, has no replacement.

## 9. Functions

### 9.1 Definitions

```xsh
{{.spec.definitions.source}}
```

- `pure` functions are deterministic and effect-free. They may call other pure
  functions and pure standard APIs and mutate their own locals, but cannot run
  processes, call procs or core commands, read or write ambient state, or glob.
- `proc` functions may perform effects and are called with expression syntax:
  `compile(src, out)?`. Command-style calls (`compile src out`) are not
  accepted, and an unresolved command name is an error; it never falls back to
  `PATH`.
- `stream` producers are lazy (9.5).

Calls to value-returning procs remain effectful in expressions. First-class
`Proc` values have `.call(...) -> Result[Any]` and `Pure` values
`.call(...) -> Any`; their arguments are checked at runtime. A dynamic `Proc`
does not say what its proc returns, so `Proc.call` is the proc's own `Result`
when it returns one and `Ok(value)` for any other value, `Ok(())` for none.
The receiver rules in [Optional chaining](#67-optional-chaining) also apply to
`.call(...)`.

### 9.2 Parameters

Parameters are `name: Type`, `name: Type = default`, `name = default`, or a
final rest parameter `...name` or `...name: List[T]`. A defaulted parameter may omit its type
when the default alone determines one concrete type; `null` and empty
containers need annotations.

Defaults are evaluated in the callee's declaration scope, cannot see other
parameters, and run once per call for each omitted argument, in parameter
order, after the supplied arguments. A stream producer evaluates its defaults on
its first pull. Overloads (standard APIs only) are chosen by argument names and
types.

A required parameter in a `pure`, `proc`, or `stream` declaration may omit its type
annotation. The checker infers that type from the declaration body. An explicit
`Any` remains a dynamic type and is never treated as a type variable; it may
appear beside quantified parameters. A quantified proc requires a finite
checked effect contract. Required parameters in callable types and module
contracts still need annotations.

Captured runtime bindings retain their declaration's monomorphic type. A writable
capture must refer to mutable storage with exactly that type. Every assignment
preserves this storage contract; separate calls cannot specialize shared mutable
storage. Stream producers observe current captured mutable storage before each
pull and before cleanup of a started body. Cancelling an unstarted producer runs
no defaults, body, or defers.

A checked quantified body can use lexical `let` and `var` bindings, including
record destructuring, nested blocks, local assignment, `if`, `match`, `for`,
`while`, and `loop`, with `break`,
`continue`, explicit value returns, and ordinary `?` propagation through the
callable's checked error boundary. Each mutable local has one type within
an activation: every assignment must fit the same type, even when different
calls instantiate that type differently. Field, list-index, and map-key
assignments retain the selected storage type, including a shared type parameter.
Compound assignments use the ordinary operator domains and keep that storage
type. Selectors evaluate once before the right side; a compound assignment reads
the current target value after the right side. Ordinary unsigned checks remain
active, including within records that also contain quantified fields. Earlier
aliases keep their contents, and a failed update returns no partial value. An
assignment path that selects a missing map key fails with `map-missing`.
A nested binding cannot escape its scope. Pattern bindings belong to their own match arm; guards retain the
ordinary strict `Bool` contract. Value-loop results share constraints from
reachable breaks belonging to that loop, including `Unit` for a bare break.
Breaks in an inner loop do not determine an outer loop's result.
Destructuring evaluates its source once before publishing its bindings. Each
renamed or nested binding retains the selected field's type. A `for` binding is
immutable and belongs only to its body. The source evaluates once and retains
the ordinary item order and snapshot behavior. Result sources propagate their
actual error family. Stream sources remain lazy, and leaving a loop releases
its source through ordinary cleanup. The enclosing result contract must admit
both source errors and errors from pulling a stream.
An inferred iteration parameter retains the relationship between its source and
item types. Independent calls may supply a `List`, `Set`, `Map`, `Str`, `Bytes`,
`Stream`, or one `Result` around those sources. A map yields records with `key`
and `value` fields; text yields `Str` items, and bytes yield `Int` items.
Source and stream errors must fit the enclosing error boundary and effect
contract. An explicit empty effect clause still excludes fallible iteration.
Nested `Result` sources are not supported.
An inferred structured-pipeline input retains its item relationship across
independent `List`, `Set`, and `Stream` calls, including one outer `Result`.
It excludes the other iteration domains. Sources keep their ordinary order,
lazy pulls, error transport, and cleanup; a pipeline does not impose a `for`
loop's enclosing Result error bound on those inputs.
List and map comprehensions retain the item or value relationship to quantified
parameters. Qualifiers
keep their ordinary sequential scope, lazy source evaluation, filter behavior,
and cleanup. A single unfiltered mapping of a `NonEmpty` list preserves that
validation; filters and additional sources do not.

Values may be scalar literals, parameter or local reads, ground immutable
runtime captures, required `.field` projections, list literals without splices,
records with named fields, declared error variant constructors, `Ok` and `Err`
constructors, value blocks,
value-producing `if` and `match` branches, loops, or statically selected pure
calls. An inferred field read retains the receiver and selected field relationship
across records and values with fixed fields. Reading an error field before a call
that requires `Error` preserves the error domain; it does not infer a record.
Closed record arguments retain empty record fields; empty lists or maps inside
them still need a determined domain.
Unguarded indexing retains the `List` or `Map` receiver, key, and item
relationships; slicing retains the `List`, `Str`, or `Bytes` receiver domain.
Literal record and module keys preserve the selected field relationship through
compiler-created immutable temporaries. Negative literals select list items
from the end or negative map keys; computed negative list indices still fail. Inferred binary arithmetic retains a relationship between both
operand types and its result. Each call selects an existing operator signature
from its input types; a result annotation alone does not choose the inputs.
This covers integer and floating-point arithmetic, text and list concatenation,
Set difference, and duration arithmetic. Duration scaling requires `Int`, and
dividing two durations returns `Int`. Unsupported operand pairs remain type
errors. Unary operations retain their ordinary contracts.
Declared error variants retain their nominal family and variant, payload field
types, source argument evaluation order, and ordinary default message. Inferred
arguments do not erase payload validation or authorize a different family.
Inferred method calls retain finite registered families. `len()` accepts List,
Map, Set, and Bytes receivers; `is_empty()` also accepts Str. There is no
`Str.len()`. A generic `Path.write` call selects its text or bytes overload,
with or without an explicit mode, from its checked input types. Independent
calls select independently. `parent()` and `normalize()` accept Path and
RelPath receivers, returning Path and RelPath respectively. A Path result is
not inferred to be RelPath. Result annotations do not select a receiver or
argument domain. Named arguments retain their labels and evaluate once in
written order, including when that order differs from parameter order.

Passing an inferred parameter to a known nullable formal retains an
assignability requirement; it does not make the parameter nullable. A body
that also reads a field therefore requires a present record. A body that only
forwards the parameter accepts compatible present values and nullable values,
including `null`. Argument labels, defaults, schemas, effects, and validation
of `Any` keep their ordinary contracts.
Under a non-null guard the requirement belongs to that guard, so a call that
cannot select the guard does not check it.
A call from a generic caller whose callee type arguments stay generic forwards
its guards to the caller's own callers even when a guard's source is already
known, such as an annotated optional or `null`; those callers check or skip the
guard from the sources they supply.
A copied record may be updated from a field narrowed by a non-null guard;
the update retains the field’s present type without widening stored containers.
A `null` argument copied into a local that the body later replaces takes the
optional of the replacement type, including when the replacement sits under a
non-null guard that the call can select. A guard that the call cannot select
contributes no replacement.
A record argument whose field a non-null guard narrows, copied into a local
that the body later replaces with a record of the unnarrowed type, takes the
replacement's type: the callee sees no field proof the replacement would break.

Within a generic call, an absent `Ok` error or `Err` success component can take
context from a compatible replacement assigned to the same local. Written
result domains remain fixed.

Returning an inferred value from a declared optional return type retains the
same requirement. `pure lookup(row) -> Str? { if let Ok(text) = row.values.get("name") { text } else { null } }`
accepts a `row.values` of `Map[Str, Str]` and of `Map[Str, Str?]`; map values
stay invariant, so the value type is not made nullable.

Generic guarded field access, value fallback, error handlers, and enclosing
`try` blocks retain their Optional or Result relationships. Each call selects
the mode from its checked inputs. An Optional containing an `Err` keeps that
value as data; Result mode propagates or handles the outer error. Fallbacks
and handler bodies remain lazy, and each capture joins the errors contributed
by its actual operations. A generic relay preserves these relationships.
When that join has type `Error`, `try` and `retry` convert propagated payloads
to ordinary `Error` values. Existing errors retain their identity; a nested
Result returned as success data is preserved. A capture with no propagated
errors imposes no constraint on its declared error type.
The `?` operator constrains an otherwise unresolved input to `Result[T, E]`.
For example, `proc unwrap(value) { value? }` preserves both input parameters
in its inferred Result return. Independent calls may use different success
and error types. The ordinary error effect and return-context checks still
apply; a result annotation cannot turn a non-Result argument into a Result.

Concatenation preserves `NonEmpty` when either operand has it.
List element storage remains invariant: concatenating `List[UInt]` with
`List[Int]` is a type error, even though scalar Int-to-UInt checks are supported.
Equality retains its operand compatibility requirement until each call selects
its input types. A field compared with `Str` can therefore be `Str` or `Str?`,
while container element types remain invariant. A closed comparison operand may
establish the absent success or error type of a fresh `Err` or `Ok` constructor
passed through a generic call. This context does not choose a function input's
type. Membership can retain
independent value and container parameters, selecting the ordinary domain at each
call. Unsigned map membership validates the computed needle before evaluating
the container; validation errors follow the enclosing capture or Proc error boundary. Ordering of two
quantified operands retains one shared type parameter bounded to the ordering
domains `Int`, `UInt`, `Float`, `Duration`, and `Str`; each call checks that
domain, so `pure less(a, b) { a < b }` accepts `1, 2` and `"a", "b"` and
rejects `Bool` or `List` operands with `check.operator-type`.
Unary `-` of a quantified operand likewise retains one type parameter bounded to
`Int` and `Float`, and its result has that type: `pure negate(value) { -value }`
accepts `4` and `2.5`, and rejects `UInt`, `Duration`, and `Str` operands with
`check.operator-type`.
Boolean `and` and `or` evaluate the left operand first and evaluate the right
operand only when needed. Map membership preserves its declared key
domain and ordinary unsigned key validation. Set union, intersection, and
difference preserve the checked element domain; sharing an integer runtime
representation does not erase an unsigned element guarantee.

Optional parameters and returns retain their nullable contract. Guarded field,
index, slice, and selected method access use the ordinary postfix rules: a null
receiver returns null without evaluating its index, slice bounds, or method
arguments. A present receiver runs the selected operation, including literal
from-end indexing; an operation that already returns Optional keeps one
Optional envelope. An Optional containing Result keeps both success and error
values as data. A guarded Result receiver propagates its actual error to the
function's Result boundary and runs the operation only on success. The error
family must fit that boundary.

List splices preserve the checked item domain, including a shared type
parameter. Shorthand fields use the same lexical binding as an ordinary name
read, including shadowed locals and checked immutable captures. Their ordinary
record, map, or contextual set interpretation is unchanged.
Named record fields and record spreads use the ordinary ordered
field rules: later permitted fields replace earlier fields, while every
expression still evaluates in source order. A leading spread of an inferred
record can retain unknown fields while later named or shorthand fields replace
known or unknown fields. Each call preserves the source's remaining fields and
their types. Replacements may have different types from the source fields.
The source must satisfy every field read in the body. An opaque `Any` does not
establish the record domain. Computed map keys keep a checked scalar key domain;
map values may retain the callable's type parameters.
Map spreads preserve both domains. `set.from` over scalar keys uses the ordinary
set conversion and removes duplicates. Text and path interpolation use the
ordinary display and formatting rules. An inferred operand retains the display
requirement imposed by interpolation or `print`. Each concrete call must satisfy
that requirement. Generic forwarding preserves it with the same type parameter.

Command arguments retain the conversion required by their syntax. A typed
argument requires an argv scalar; a standalone interpolation accepts an argv
scalar or a list of them; an explicit splice requires a list of argv scalars.
An interpolation within a larger word uses display conversion. These requirements
preserve the ordinary domains: Float can be displayed but cannot be an argv
scalar, and a list cannot be displayed. An incompatible instance is rejected
before execution.
Static record updates retain a known base shape and disjoint existing paths.
The base evaluates once before the replacements; replacements preserve their
field contracts, including ordinary unsigned validation, and a failure exposes
no partial update. Complete typed storage checks remain active in a quantified
body; an annotation does not replace proof of its actual input.

A quantified proc supports both `tempdir` heads with their ordinary result
and cleanup rules (10.4).

A quantified proc may also call a selected finite proc whose effects fit its
own checked ceiling. Branches evaluate only the selected value, in ordinary
source order.
User function calls bind fixed required parameters by position, name, or a
finite record's named spread. Source entries evaluate once in written order;
spreads project the checked record fields before the next entry. Trailing items
and positional list splices fill only the final rest parameter. Omitted defaults
run in the callee's declaration scope after supplied entries, in parameter
order; an explicit argument skips its default. The same rules apply when the
selected callee has an ordinary concrete signature. Registered calls must have a selected pure signature with no host
effects; their receiver domain and argument layout are fixed while checking
the declaration. A caller never supplies type evidence for choosing that
declaration's operations. Unsigned argument and map-key contracts keep the
ordinary checked conversions and failure propagation.

Unsupported quantified body shapes still produce a checking or preparation
diagnostic, including calls without a checked callable relationship and
resource-bearing captures. Compile-time constant bindings and registered calls with specialized
argument rules, script implementations, or resource receiver domains are not
yet supported in these bodies. A registered method may omit only trailing
defaulted parameters. Their named spreads retain the selected argument layout
and ordinary checks. A fully concrete inferred signature has no such body
restriction.

Ordinary ground pure helpers called from a quantified body keep their usual
syntax, including branches, loops, mutation, patterns, defaults, rest arguments,
and collection callbacks. The compiler verifies their actual producers against
the selected operation contracts. These helpers do not acquire quantified body
restrictions.

```xsh
{{.spec.generic_values.source}}
```

A checked value return keeps an explicit `Bool` value, including `false`.
Closed ground `Result` returns preserve an existing result envelope or wrap a
plain success value under the ordinary return rules. A `Result` whose success
kind is itself a bare quantified parameter retains the constructor's checked
`Ok` or `Err` envelope without a runtime payload type guess. Quantified bodies
support `assert` with a Boolean condition and an optional `Str` message,
evaluated only on failure. Assertions require the ordinary Error permission,
including inside deferred actions. A terminal proc `defer` or `assert`
completes with `Unit`. `error.fail(message)` retains its `Result[Unit, Error]`
contract and requires a checked `Str` argument. Explicit
`let _ = value` discards preserve `Result` values as data without propagating
their errors. Annotated `Unit` returns are supported when their terminal
checked value is already `Unit`. A generic proc's early value return uses the
same success-envelope rule as its terminal value. Instantiating that value
with a `Result` preserves the nested result as data.

A pipeline that necessarily returns from a required callback has no completed
result value. Its owner can generalize without inventing a result or item type
for that expression. The input, stages, callback returns, and effects remain
checked. Sort materializes its upstream stages even when a later `take(0)`
discards the sorted output. A callback that may be skipped, including on a
possibly empty input, does not establish this completion property. An ordinary
unresolved value still needs enough type information.

At a generic call, a plain value or `null` may fill an inferred fallback
source through the ordinary Optional injection for the same checked payload
type. An existing `Result` or Optional keeps its envelope. The callable's
other body requirements still apply.

A checked generic call can retain the exact closed `Null` type of an argument,
including within a list or record, when the callable's body requirements admit
that type. It does not select `Any`, invent an optional payload, or establish an
unrelated operation domain. A ground checked result context specializes the
same fresh callable instance through input variables bound to fresh list
literals before those arguments are checked. Only compatible result projections
contribute that early context. It cannot choose a computed arithmetic result signature;
that signature still follows the actual operands. The complete result check remains with expression completion after argument
checking and wrapper elaboration. Fresh literals can therefore receive input context;
pre-existing containers retain their own invariant domains.

Equality or inequality against `null` does not itself choose an inferred
parameter's type, whichever operand contains `null`.
A value selected by such a comparison, as in
`if value != null { value } else { null }`, may initialize a local, with or
without an annotation, or be returned. Its type joins both branches, and an
annotation still checks that join.

`if let` with an inferred subject checks its payload in the present branch, under
the same guard as a non-null comparison. A `null` argument supplies no payload
requirements. A computed subject is evaluated once, and its binding captures
that value. A dependent result follows the selected branch.

At a direct call to an inferred quantified pure declaration, fixed required arguments
may be positional or named. A final rest parameter has type `List[T]`; omitting
its annotation introduces an inferred item type `T`. Each supplied rest item
must match `T`. Literal positional list splices without
nested splices expand into fixed and rest slots in source order. Empty literal
splices consume no parameter. Each expanded item receives its parameter's type
and schema context, while the source list still requires one homogeneous item
type. Supplied expressions are evaluated once in source order.

A positional splice with an unknown length may fill the final rest parameter;
its inferred element type is constrained by that parameter. It cannot supply
a fixed or defaulted slot before that parameter, and the checker rejects it
with `check.splice-target`. The one exception is a call to the script's
top-level entry-point `proc main`, such as `main(@args)`: it binds like the
implicit invocation of `main`, so the argument count is checked at run time.
Defaulted parameters and
immutable callable aliases follow the same binding rules. Omitted defaults
retain their declaration scope and evaluation order described above.

A quantified declaration may have defaulted parameters under the same concrete
default-type rules above. A default can call a selected function and propagate
its actual error when the enclosing callable permits that error. Defaults retain
the ordinary failure and cleanup behavior, including lazy stream ownership.

### 9.3 Return types

A function body's tail is its result: the final expression, or a final
command statement's value. A final `Result[Unit]` call in a `Unit` or
`Result[Unit]` body propagates as a statement.

Pure functions can omit their return annotation when the checker infers one
closed type or rank-1 scheme from explicit returns and reachable tails. This
rule also allows exported pure functions to omit return annotations. Recursive
pure declarations share provisional parameter and return types within their
component. The checker solves every member before generalizing the component;
recursive calls use those shared monotypes, and independent outside calls
instantiate the published schemes freshly. A `null` argument in a recursive
call makes an unresolved shared parameter optional. Any member may test an
unresolved shared parameter for null, including with `if let`; a recursive call
keeps the caller's classification of every tested value.
`Null` is a closed return type, including inside records and containers.
A null-only value supplies no optional payload type or domain schema.
Checked tooling contracts retain quantified parameter relationships and open
record rows. Their diagnostic display can use `forall` notation; that notation
is not source syntax. Tooling compares checked contracts by bound parameter
renaming while preserving nominal types, labels, schemas, and effects.
Callable displays append `invoke(C, [A, ...]) -> R` clauses for checked
applications, including their allowed calling kind, effects, and inferred
`proc-return(R, propagated=[E, ...])` envelopes. Argument labels and positional
splices remain visible. A `known-arguments(params=[...], args=[...])` clause
records argument compatibility with an existing parameter layout; it supplies
no invented callee, return type, or effects. Effect predicates print as
`effects-equal`, `effects-included`, `effects-covered`, or `effects-excluded`.
Direct inclusion and permission coverage retain their distinct meanings.
A `convert(T, [Display, Argv, ...])` clause retains every required conversion;
all listed conversions must hold. A
`method-family(Family, receiver=T, args=[slot: A, ...]) -> R` clause retains
the finite registered method family, receiver, argument layout and result.
Path parent and normalization preserve the canonical selected signature's
result: Path for a Path receiver and RelPath for a RelPath receiver. A written
Path return accepts either result without choosing the receiver's domain.
These clauses describe checked relationships and are not source syntax.

Concrete instance comparison specializes schema arguments through the same
resolved parameter and return instance before comparing canonical schema
identities. Missing or unresolved schema arguments do not establish a match.
Structural projection still requires independently ground checked interfaces;
solving a parameter does not supply a missing input validation.

Interface comparison treats a nonparameterized ordinary record schema without
defaults or validation obligations as its fully known structural type when
both checked interfaces have that same ground type. The stored schema and
execution checks remain unchanged. A contained enum requires its validated
Str wire mapping and the same exact ground enum family in both interfaces.
Unbacked or unknown enum families retain their schema obligations.
This projection applies to implicit
parameter and return boundaries. Explicit validation and constructor selections
remain part of body comparison. Unknown, generic, nominal, validated, unsigned,
and defaulted schema obligations remain constrained. Removing a return
annotation that selects `UInt` conversion or `Result` wrapping changes source
meaning and does not qualify as an equivalent erasure.

A candidate `Result` return can have a narrower error under the existing
callable return rule after the same parameter instance resolves its exact
success type. This does not admit a different success domain, an unresolved
error, a bare `Error` return, or a removed `Result` wrapper. Body comparison
retains each error constructor's canonical family and variant identity.

Local initializer comparison can project a redundant implicit structural check
when both views independently establish the same stored type and initializer
type, and all checked operations and effects remain unchanged. A canonical
empty list literal can establish vacuous list membership. Missing or unknown
producer evidence, unchecked `Any`, and empty maps or records do not establish
that proof. Explicit validation, assignment checks, materializations and schema
obligations remain constrained. This comparison never changes execution checks.

The checker infers mutually recursive parameters and returns before checking
callers. Variables that are independent of the captured environment can become
rank-1 scheme parameters after the component is solved. Infinite types and
recursive calls that require a fresh polymorphic instance are rejected. A failed
component publishes no member scheme.

- A `proc` with value tails infers `Result[T]`. A `Result` tail keeps
  its shape, and a plain `T` is wrapped in `Ok`. If every completion is
  Unit-like (no tail value, an `if` without `else`, a bare `return`, or a
  failure-only `Err(...)`), the proc returns `Result[Unit]`. Value tails that
  disagree are `check.type-mismatch`; there is no fallback to `Result[Unit]`.
  Failure-only completions (`Err(...)` tails and early `return Err(...)`) and
  `?` propagations join into the error type: matching types retain that type,
  variants of one family join to the family, and incompatible types join to
  `Error`. A plain value return uses its actual propagated error types when
  present; a body without propagated errors retains the default `Error`.
  Only an inferred proc completion converts a non-`Error` payload to `Error`.
  A `pure` function, and any branch join outside a proc completion, joins error
  types only when every payload is an `Error`-typed value (an error variant, a
  family, or `Error`); `Ok(1)` against `Err("declined")` there is
  `check.type-mismatch`.
- When a guarded field or inferred index creates a Proc completion group,
  original `Result` returns and returned callable applications contribute their
  checked error types to the same join. A UInt map key check contributes `Error`
  when the selected receiver and key require validation; List and signed-map
  calls retain their other contributed error types. A formal value `T` remains
  data when an invocation instantiates `T` with a `Result`.
- Recursive `proc` value returns are solved within the same monomorphic
  component before generalization. `proc main` still needs an explicit value
  return type (`check.required-return`). Empty collections, error-only bodies, and
  dynamic shapes cannot be inferred (`check.infer-return`).

A checked module contract can determine an inferred return type, including
explicitly opaque `Record` exports. An unchecked dynamic module, or a module
contract containing `Any`, still requires a return annotation.

An explicitly checked `Record` type can determine an inferred return, including
inside containers and records. Its fields remain opaque and need validation
before typed access. This does not make an `Any` return inferable.

An inferred proc can quantify body-owned type and row variables when its checked
effect contract is finite. `proc wrap(value) { value }` has the relation
`forall T. T -> Result[T]`, independent of its callers. Its plain symbolic tail
always constructs `Ok`; passing `Ok(7)` therefore returns `Ok(Ok(7))`.
Exported and statically imported procs keep the same relation. Independent
formal variables may generalize alongside mutable captures whose storage has
one grounded type. Every assignment retains that storage contract across calls.
Resource-bearing captures and unknown effect contracts cannot enter this
quantified body contract. Checked callback applications retain their effect
relationships through generic forwarders. Each invocation substitutes the
selected callback's finite checked effects. An inferred proc's checked
application-result envelope establishes its outer Result shape without
requiring a concrete callback payload type. Stream forwarders retain lazy
callback execution.

```xsh
{{.spec.generic_procs.source}}
```

A quantified proc that returns its formal value `T` treats that value as data:
instantiating `T` with a `Result` preserves the inner value inside the proc's
outer `Ok`. Returning an actual callable application instead follows that
application's checked result envelope, including through immutable aliases and
agreeing conditional branches. Each invocation retains this distinction; merely
unifying a formal value's type with an application's result does not make the
formal value an application result.

A proc with no return type and a statement body has Unit success type. Its
error type follows the propagation and failure-only rules above; without known
errors it defaults to `Error`. A caller that ignores an inferred `Result[T]`
must handle it like any other value-producing result.

A statement in a quantified callable that calls an unannotated callback
discards the callback's result under the ordinary statement rule. In a `proc`
body the callback must return `Result[Unit, E]`: its failure propagates through
the proc's error type and `error` effect, and every call instantiates `E`. In a
`pure` body the callback must return `Unit`. A callback with another result is
rejected at the call with `check.callable-mismatch`. A `pure` callback that
returns `Unit` is therefore not accepted by a `proc` body's statement call;
discard any callback value explicitly with `let _ = callback(value)`.

An empty `pure` body returns `Unit` whether or not the callable is quantified:
`pure noop(value) { }` accepts any argument and is a valid `Unit` callback.

When an inferred proc completion has outer type `Result[T, Error]`, a
propagated non-Error payload becomes a structured `Error` with kind
`propagated`. Text and scalar payloads supply its message; other payloads
produce `non-Error TYPE error payload`, where `TYPE` names the payload type.
Existing `Error` and process errors retain their identity and causes.
This conversion affects only the outer error: a `Result` carried as success
data keeps its payload. An authored `Result[T, E]` contract retains its
declared error type.

At most 100000 function calls are open at once. The call that would be one
more fails with the runtime error `stack-overflow`, whose message names the
innermost open calls, so recursion that never ends is an error instead of a
script that runs until memory does. Open calls are kept on the heap, a few
kibibytes each, so the limit is a bound on memory (a few hundred mebibytes)
and not on the native stack, and a call costs the same however many are
open. Recursion over data stays far below the limit; write a loop where a
list is long enough to reach it.

Native adapters that enter another execution machine are bounded separately:
at most 32 machines may be open on one evaluator. Entering another fails with
`stack-overflow`. Unwinding restores the bound, so the evaluator remains usable
after the failure. This bound applies to callbacks, producers, and deferred
calls that enter a machine; the heap-call limit remains 100000.

A function declared `Result[T, E]?` returns `null`, an `Ok`, or an `Err` as
the value it is: an `Err` it returns is data for the caller, bound by a plain
`let` like any other value, and not a failure of the call.

An annotation on a private function is never required where inference
succeeds. The opt-in `lint.prefer-inferred-proc-return` removes a private
proc's annotation only when the file checks clean without it and no checked
type in the file changes; `lint.redundant-result-unit` removes a broad
`Result[Unit]` that a statement body already means, and leaves
`Result[Unit, Family]` alone.

A public signature spells the error type of every `Result` it writes
(`check.public-result-error`): `Result[Config, ConfigError]` where callers can
rely on a family, or `Result[Config, Error]` where broad failure is the
contract. The public signatures are the parameters and return type of an
exported `proc`, `pure`, or `stream`, an exported `type` or annotated binding,
and every entry of a module contract (4.9). `Result[T]` stays the short
spelling of `Result[T, Error]` in private signatures and inside bodies.

```xsh
{{.spec.public_result_error.source}}
```

### 9.4 Callable aliases

An unannotated `let` that names a checked function or a module export keeps
that function's full signature (labels, defaults, return type, and effects):

```xsh
{{.spec.callable_alias.source}}
```

An alias to a quantified pure function can be a direct call target. This includes
an unannotated immutable alias to a known module export, such as
`let identity = utilities.identity`. Required exports from a statically known
module also retain their schemes through a constant string index or a constant
string `.get(key)?`. Dynamic keys and optional generic exports do not establish
a callable scheme. Each call instantiates the function's scheme independently.
The immutable alias remains quantified and cannot itself
be stored as a polymorphic first-class callable value. When a function or
immutable alias is assigned to a concrete callable type, the checker selects
one instance that fits the target. For example, two targets can select
independent instances of `identity`:

```xsh
let integer_identity: pure(value: Int) -> Int = identity
let text_identity: pure(value: Str) -> Str = identity
```

An unannotated mutable binding selects one pure or proc instance as described
below.

An unannotated `var` initialized from a statically resolved pure or proc
function, local or exported, keeps one inferred callable instance, and later
assignments must fit its signature. A conditional selection or an explicit
`Pure`/`Proc` annotation gives a dynamic callable instead. Stream producers
retain their separate lazy alias behavior (9.5). An exported alias must still
state its own return and effect contract.

A callable type gives a value that is chosen at run time the same checked
call. `proc(PARAMS) [EFFECTS] -> T` and `pure(PARAMS) -> T` are type
expressions; each parameter is a label and a type, and the return type is
always written:

```xsh
{{.spec.callable_types.source}}
```

A value gets an authored callable type in one of two ways: a function is named
where the type is expected (a declaration, a module export, or an alias that
kept its signature), or a value of a fitting callable type is passed along (5.2).
Where the type is expected, a block may end in a bare function name, so both
branches of an `if` or the arms of a `match` can select one. A function with
defaulted parameters fits when its labels and types match, because a call
through the type passes every argument; one with a rest parameter does not
fit.

An inferred declaration-derived callable retains its complete selected signature,
including parameter labels, available defaults, and the final rest parameter.
An application requirement constrains that actual callable without replacing its
signature. Supplied entries evaluate in source order before their checked binding
places them in formal slots; omitted defaults execute in the selected declaration's
scope, and list splices contribute to its rest parameter. Aliases and returned
callable values retain the same signature.

A value-producing branch ending in a named function or its immutable alias
retains that checked signature without a callable type annotation. The other
branches must fit the inferred callable contract, including parameter labels,
defaults, rest parameters and effect bounds.

An inferred `proc` may return a named function with an explicit `return` and
infer its callable signature. An explicit return annotation supplies the
expected type when an explicit `return` names a function.

Calls through an opaque callable handle validate its retained argument contract
before executing the target. This includes nested callable signatures and their
effect bounds, typed module exports, and stream item contracts. Checking a lazy
stream uses its retained producer contract without pulling an item. `utils.cache` keeps distinct executable targets and distinct
checked specializations separate, even when their argument values are equal;
clones and equivalent specializations share an entry. Callable value equality
continues to compare declaration identity.

A call through the type is written `value(args)`, `record.field(args)` for a
record field of a callable type, which takes precedence over a record method
of the same name, or `module.name(args)` for a module's exported value of
one. The callee is evaluated first and named arguments in the order written. Arguments are checked against the type's parameters, by
position or by label, the result has the type's return type, and the type's
effect clause is charged to the caller exactly as a named proc's clause is
(9.6). A `proc(...)` type written without a clause is unrestricted: it accepts
any proc, and a caller with a declared or `without` bound cannot call it. A
call through an authored fixed-arity type passes each argument explicitly;
`@` splices are rejected. A `...` record spread binds by label, because a
function fits the type only when its labels match, and reports unknown or
repeated labels as `check.named-arg`. A stream stage's callable is still a function name; a value of a
callable type is called from the stage's block, as in `map { scale(.) }`.

At run time a value of a callable type is the `Proc` or `Pure` handle it was
made from, and a call through the type enters the function as a dynamic call
does: the function tests the number of arguments and each argument against
its own parameter types before its body starts. That test is the fallback,
never the first check; nothing a checked program does reaches it. The handle
does not carry its signature, so the type is never a
runtime test: it cannot be the target of `.require`, of `is`, or of a type
pattern, alone or inside a schema (`check.callable-type`), and it is not a
union member (4.12). A callable type whose parameter has a default, a rest
marker, a repeated label, or no type is also `check.callable-type`. A function
that does not fit, a dynamic `Proc` or `Pure` where a callable type is
expected, and a spliced call are `check.callable-mismatch`. `Proc` and `Pure`
stay the types of callables whose signature is not known until run time.
`lint.prefer-typed-callable` notes a `Proc` or `Pure` parameter
of a private function when every call in the module passes a function with
one signature, and names the callable type. It offers no fix: the body's
`.call(...)` and what it does with the dynamic result change with the type.
See the [XSHT lint notes](XSHT.md#lint) for how notes differ from warnings.

```xsh
{{.spec.callable_mismatch.source}}
```

### 9.5 Stream producers

Calling a `stream` producer returns a `Stream[T]` without running its body.
Parameter and return annotations may be omitted when the producer's defaults,
yields, delegation, and parameter relationships determine them. Recursive
producers share one monomorphic constraint component while their bodies are
checked; their declaration schemes are generalized together afterward. Each
independent call can choose a different item type, while aliases of one created
producer retain that producer's item type.
The body runs as the stream is consumed by a `for` loop, a pipeline, or
`.collect()`. Each `yield value` emits one item, and `yield @source` emits every
item of a `List[T]` or `Stream[T]`, pulling a delegated stream on demand. The
source evaluates once when reached; handle results explicitly
(`yield @load_rows()?`). `return` without a value ends the stream; `return
value` is rejected. Defers run when the producer finishes, fails, or its
consumer stops early (a delegated child is closed before its parent). Streams
are one-pass, and aliases share one cursor. Producers use proc-style effect
clauses. The checker checks and charges a producer's declared or inferred
effects at the lexical call that creates its stream, even though its body is
lazy. When the stream is pulled later, its producer-body effect obligation
stays attributed to that creation call; pulling inside a `without` region does
not move it to the consumer. A net-effect stream can therefore be created
outside `without net` and consumed inside, while creating it inside is
rejected. Pulling a stream whose producer is unknown, including a `Stream[T]`
parameter, can propagate `Error` and requires the `error` effect for iteration,
comprehensions and delegation. A producer delegating such a parameter must
declare or infer `error`, even when a particular caller supplies an infallible
stream. Lists and streams whose retained producer is known to be infallible
do not acquire this obligation. This is static checking, not a run-time sandbox.
A `yield` inside a `collect` block (6.9) in a producer appends to that block's
list and emits nothing.

### 9.6 Effects

A proc may declare an effect clause between its parameters and its return type:

```xsh
{{.spec.effects.source}}
```

| Effect | Covers |
|---|---|
| `fs` | filesystem APIs (`fs`, `archive`, `diff`, `patch`, `user`, `group`, `module`, path I/O methods) |
| `net` | `net`, `dns`, and the socket operations listed below |
| `process` | `run`, `spawn`, `wait`, handle cancellation, effectful `process` APIs, `unix`, `linux`, `applet` |
| `env` | `env`, `cd`, host-dependent `system` operations |
| `time` | `time` APIs and delayed `retry` |
| `io` | stdin/stdout APIs; also implies `fs`, `net`, `process`, and `env` |
| `error` | propagating an `Err` out of the proc |

A clause, including `[]`, is a checked upper bound: the body and every callee
must stay within it, or the checker reports `check.effect-violation` with the
call chain. When a callee declares an effect, its promise is sufficient to
explain the requirement. For inferred local calls the chain can continue to
the declaration that requires it. `print` and `eprint` need no effect. Pure
functions satisfy any bound.

The file-backed operations `bytes.resize`, `bytes.read_at`, `bytes.write_at`,
`bytes.zero_at`, `bytes.copy`, and `bytes.copy_file` require `fs`. Operations
on in-memory bytes require no host effect.

These calls require both `process` and `net`: `linux.socket`, `connect`,
`bind`, `listen`, `accept`, `sendto`, `recvfrom`, `link_up`, `link_down`,
`set_ipv4_address`, `flush_ipv4_addresses`, `add_default_ipv4_route`,
`del_default_ipv4_route`,
and `unix.connect_stream`, `read_fd`, `write_fd`, `notify_ready`, `poll_fds`.
The private configuration
helpers create `AF_INET` sockets. A runtime family or raw descriptor cannot
prove that communication stays local, so generic socket and descriptor calls
need both effects even when a particular caller uses a local descriptor. Dedicated
netlink operations remain `process` only. Closing a descriptor and querying
its metadata retain their existing effects. These are static checker claims;
no runtime sandbox is added.

A proc or stream without a clause, exported or not, has its effects inferred
from its body and callees (recursion included), and callers, including
importers, see the inferred set. The set depends only on the declaration and
what it calls, never on its callers, so the checker solves it once over the
whole module bundle, independent of declaration and import order; `proc main`
and `cli main` infer the same way. Native tests and module-contract entries
without a clause are unrestricted, so a restricted caller cannot call them.
Opaque callables and unresolved dependencies have unknown effects, which a
restricted caller cannot use either. Local `try` and `retry` capture removes
only the outward `error` requirement.

Write a clause where it states a promise: on an exported API whose effects
callers should be able to rely on as the implementation changes, or on a
surface deliberately kept narrower than its body could be, such as a proc
that must never reach the network. `lint.prefer-inferred-private-effects`
reports a clause on a private proc or stream that names exactly its inferred
effects.

`without EFFECT, ... { BODY }` narrows the bound for one lexical region. It is
a lexical block (same scope, same cleanup, same value rules), and the checker
holds everything in it, including nested blocks and callbacks written there,
to the enclosing bound minus the listed effects:

```xsh
{{.spec.without.source}}
```

The listed effects are `fs`, `net`, `process`, `env`, `time`, and `io`;
`error` is not a host effect and is bounded with `try` instead
(`check.without-effect`). Inside the region, an operation or callee that
requires a listed effect is a `check.effect-violation`, reported like a
clause violation and pointing at the `without` head as well. A callee that
requires `io` is excluded by `without fs`, `net`, `process`, or `env`, because
`io` implies each of them; `without io` excludes only `io` itself. A callee
with an unknown or unrestricted contract cannot be called in the region, even
from code that is otherwise unrestricted. Nested regions add up. The bound
does not change the effects inferred for, or declared by, the enclosing proc.

```xsh
{{.spec.without_violation.source}}
```

This is a claim the checker proves about XSH code. It does not sandbox a
spawned process or say what an external program does: `without net` still
allows `run curl ...` where `process` is permitted. The kernel-enforced
boundary for an external child is `linux.run_confined` (§15). `without` is a word only
at the start of such a statement, written on one line up to `{`; elsewhere it
is an ordinary name.

## 10. Commands And Scopes

### 10.1 Command statements

A command statement is a core command or a `run` form:

```xsh
{{.spec.command_statements.source}}
```

Standard-module APIs are called with expression syntax, such as
`json.write(p"out.json", metadata, pretty: true)?`. Writing one as a command
(`json.write out.json $metadata --pretty`) is `check.module-command-syntax`;
the diagnostic prints the call to write. User procs are never called in
command style. Core command names (`print`, `eprint`) cannot be
redefined.

A statement that begins with an identifier or `.name` chain followed by `|>`
or a binary operator (including `and`, `or`, `in`, `not in`, and `is`) is an
expression, not a command.

### 10.2 Command arguments

Each command argument is one of:

- a **word** made of adjacent bare text, quoted strings, `${expr}`, and
  `$name`/`$name.field` parts. Adjacent parts with no whitespace form one
  argument. Words are never split, globbed, tilde-expanded, or brace-expanded.
- a **splice** `@name`, `@(expr)`, or `@g"glob"`, inserting each list element
  as its own argument.
- a **typed argument**: an `f"..."`, `p"..."`, or `fp"..."` literal, an
  unspaced expression chain containing a call or index, such as
  `input.display()` or `rows[0]`, or a compound expression in parentheses,
  such as `(count + 1)` or `(name ?? "anonymous")`.

A name or field path passes its value as `$name` or `$record.field`; plain
`record.field` is a word. `(name)` and `(record.field)` mean the same as the
`$` forms, and `xsht lint` reports them as redundant (`lint.command-value`).

A long argument list continues on the next line after a trailing `\` (2.5):
the line break separates two arguments exactly as a space does, and the
arguments are the same list either way.

A standalone interpolation that evaluates to a `List` splices its elements,
as `@` does. Interpolation inside a larger word uses display conversion and
always contributes to that one argument (`-j${jobs}`, `"--out=$dir"`).

### 10.3 Output

`print` writes its arguments separated by single spaces plus a newline to
stdout, and `eprint` does the same on stderr. They accept displayable scalars
(`Str`, `Int`, `UInt`, `Float`, `Duration`, `Bool`, `Path`) and Str-backed enum
values, which print as their wire strings, and need no effect.
`Path` displays its text without normalizing or resolving. `--flush` as the
first argument writes straight to the inherited stream instead of the buffered
script output. `xsh` writes buffered output out before it starts or waits on
a child that shares the script's stdout or stderr, so script and child output
keep program order even when stdout is a pipe or file.

Script stdout and stderr are byte streams. Text APIs write UTF-8.
`io.write_stdout(text)` writes without a newline, and
`io.write_stdout_bytes(data)` writes bytes exactly, with no UTF-8 requirement.
`io.write_stderr(text)` buffers UTF-8 stderr without a newline, and
`io.write_stderr_bytes(data)` buffers arbitrary bytes exactly without a newline.
Both preserve output order in the same stderr sink. Use `io.flush_stderr()`
before reading a response to make an interactive prompt visible. The flush
reports host write errors with errno and leaves captured stderr in its output
sink.

`io.stdin_read(max_bytes)` reads at most a positive `max_bytes` into `Bytes`.
It can return fewer bytes than requested and returns empty bytes at EOF.
Invalid counts and allocation failures return errors without consuming input.
Stdin operations share the descriptor cursor and never read ahead: mixing
`stdin_read`, `stdin_line`, `stdin_bytes`, and `stdin_text` preserves remaining
input for later reads and inherited child stdin. `stdin_line` consumes LF or
CRLF and returns UTF-8 text without that ending; invalid UTF-8 fails, and EOF
returns an empty string. `stdin_text` requires UTF-8; byte reads preserve
arbitrary bytes.

### 10.4 `cd`, `env`, `tempdir`, `within`, and `with` scopes

```xsh
{{.spec.scopes.source}}
```

`cd (path) { ... }` runs its body with a different evaluator working directory.
`env (overlay) { ... }` runs it with environment overrides; the overlay is a
`Record` or `Map[Str, V]` whose values use argv conversion (11.4), and `null`
is rejected rather than meaning "unset". Names and values must be valid
environment entries without NUL.

The command spellings `cd PATH { ... }` and `env NAME=value ... { ... }` are
`parse.scope-command`, reported with the call to write: a path word becomes
`p"..."` or the expression it names, and the assignments become the fields of
a record. An identifier-like word after `cd` that names no binding is a
directory name, so it is written `p"name"`.

```xsh
{{.spec.scope_command.source}}
```

An unannotated value used as an overlay entry in a generic procedure retains
an environment-value conversion requirement. Each call must supply a scalar argv
value or a `List[Path]`; `Any`, `Null`, and lists of other element types do not
satisfy this requirement. The inferred requirement does not choose `Str` as a
default for the value.

An environment value may also be a `List[Path]`, a search path:

```xsh
{{.spec.env_path_list.source}}
```

Its entries are joined with the platform separator (`:`), each as its native
bytes, so `env.PathList.NAME` reads back the list that was written and an
empty list is the empty value. An entry that contains the separator fails
with `env-value` instead of becoming two entries. This holds wherever a value
becomes an environment entry: an overlay field, `NAME=(expr)` and `NAME=$dirs`
words, `e"NAME" = dirs`, and the `env` record of a command plan or native test
run. A list of anything else is rejected at check time (`check.env-value`;
`check.argv-conversion` in a `NAME=value` word), or with `env-value` at run time
where the type is not known. A `NAME=$list` word keeps its older rule for
every other list, which accepts exactly one item; that includes an empty
list, which does not say what it is a list of.

`lint.prefer-env-path-list` notes a `NAME: f"{dir}:{e"NAME" ?? ""}"` field.
Its rewrite, `NAME: [fp"{dir}", @env.PathList.NAME ?? []]`, is offered but
not applied by `--fix`, because it is not the same value in three cases: an
unset variable no longer leaves a trailing empty entry (which a search treats
as the current directory), a value that is not UTF-8 is kept instead of
dropped, and a directory that contains `:` fails instead of becoming two
entries. See the [XSHT lint notes](XSHT.md#lint) for how notes differ from
warnings.

In statement position a scope returns `Result[Unit]`. In value position it
returns `Result[T]` of the body's tail. A `Result` tail stays nested.
A generic callable may leave a `cd`, `env`, or `within` scope from every path of
its body, as with `return` or `exit` in each branch of a trailing `match`. Such a
scope has no tail value to infer and stays `Result[Unit]`.

The previous directory and environment are restored when the body ends for any
reason (completion, propagation, `return`, loop control, cancellation, or
failure), after the body's defers run. The scope's `Result` reports only
entering and restoring. Failures inside the body propagate to their ordinary
destination, so use `try` to capture the whole operation. Scopes never change
the host process's own cwd or environment. A value containing a live
`Stream[T]`, `ProcessHandle`, or `NetJob` cannot escape a `cd`, `env`, or
`within` context scope as its value, through an outer assignment, a `return`,
or a `yield`; consume it inside. A suspended producer keeps its `cd` directory
and its `env` scope's environment private between pulls. A `cd` scope
affects only the directory. Environment writes outside a producer's own `env`
scopes are shared with its consumer as soon as they occur, including writes
before entering a scope or during cleanup. Writes within an `env` scope stay in
that scope until it ends. On exit the producer resumes with the consumer's
current outer environment, including any writes the consumer made between pulls.

`tempdir` is the scope for scratch space. It has two heads:

```xsh
{{.spec.tempdir_scope.source}}
```

`tempdir NAME { ... }` runs its body with `NAME: Path` bound to a fresh, empty
temporary directory at a path the runtime chooses. Use it for path-scoped
scratch space. When code needs rooted operations or must pass the capability
on, keep the `FsRoot` returned by `fs.tempdir()` and obtain its path with
`root.host_path()` when needed. The scope that owns the root closes it after
its defers; call `root.close()` only for early release, or use `with` when the
release failure must be reported.

`tempdir NAME at PATH { ... }` runs its body with `NAME` bound to a directory
at a path the program names:

```xsh
{{.spec.tempdir.source}}
```

`PATH` is a `Path`, evaluated once, before `NAME` is in scope. Whatever is at
the path is removed first, as `Path.remove` removes it:
a file, a symlink (itself, never its target), or a directory with everything
below it, and nothing being there is not an error. Then the directory is
created, with any missing parents.

With either head, `NAME` is immutable and in scope for the body only, and the
directory is removed with its contents when the body ends for any reason,
after the body's defers run and its owned handles are cleaned up (8.7, 11.8).
The removal is a deferred action (8.7) registered before the body runs: when
it fails after a body that failed, the body's failure stays primary, and
after a body that succeeded its failure leaves the enclosing function as any
deferred action's does. It is not the scope's `Err`.

Both heads follow the rule of `cd` and `env`. In statement position the scope
returns `Result[Unit]`, and a failure propagates as a failed statement does
(8.1), with or without `?`. In value position it returns `Result[T]` of the
body's tail and needs no parentheses (`let count = tempdir dir { ... }?`,
`let text = tempdir dir at path { ... }?`); the tail is computed before the
directory is removed. A `Result` tail stays nested, and so does the scope as
the tail of a `try` block: `try { tempdir dir at path { 1 } }` is a
`Result[Result[Int]]`. As the tail of a function that returns `Result[T]`,
the scope with a `T` tail is the function's result. The scope's `Err` reports
only a failure to enter: to create the fresh directory, or to clear the path
and create the directory there; the body does not run. Failures inside the
body propagate to their ordinary destination. The scope needs the `fs` effect.
Failures to create, clear, or remove the directory can propagate, so a
restricted Proc must also permit the `error` effect unless an enclosing `try`
or `retry` captures that propagation. Pure functions reject the scope. The path
is an ordinary value that may leave the scope, but it names a removed directory
once the scope ends.

Neither `tempdir` nor `at` is reserved. `tempdir` starts a scope only when a
name and then `{` or the word `at` follow on the same line; the path after
`at` is a head expression like the source of a `for`, and the body takes no
`|...|` parameters.

Two lints lead to the scope. `lint.prefer-tempdir-scope` reports the legacy
form `let root = fs.tempdir()?` followed by `defer root.close()?` when the
handle is used only for its path; scope ownership already closes the root
after its defers. `lint.prefer-tempdir` reports
`NAME.remove()`, `NAME.mkdir()`, and `defer NAME.remove()` in a row. Each
offers the rewrite of the rest of the block into the scope's body only where that is the same
program; in particular a last statement that is the block's value moves only
out of the body of a function that returns `Result[T]`, as a `T`.

`within DURATION { ... }` runs its body under a deadline, `DURATION` from
the moment the scope is entered:

```xsh
{{.spec.within.source}}
```

Like the other scopes it returns `Result[Unit]` in statement position and
`Result[T]` of the body's tail in value position, with no parentheses. Its
`Err` reports only the deadline: an `Error` that implements `Timeout`, so
`Err(is Timeout)` selects it, with the message
`the block did not finish within DURATION`. Any other failure of the body
goes where it would go without the scope. The duration is a `Duration`
evaluated once. The scope needs the `time` effect and is rejected in pure
functions, and a `yield` inside it is rejected: a producer suspended there
would keep the deadline open while its consumer runs. `within` starts a
scope, and a duration literal or a name with any `.field`s follows it; bind
any other expression to a name first.

The deadline is noticed at checkpoints, not at an arbitrary instant:

- A foreground child process (any `run` form) that is still running at the
  deadline is stopped the way a cancelled one is: its process group gets
  `SIGTERM`, and `SIGKILL` 150 ms later if it is still running.
- `time.sleep`, `retry` delays, `wait` on a process handle, network
  operations, and the wait for `par-map` workers poll, and stop at the
  deadline. Workers obey the deadline of the scope that started them.
- Computation is checked before each statement, at each iteration of a loop
  or stream stage, and when a failure starts to propagate. One long call
  into the runtime (hashing a large file, a blocking read of a file or
  pipe) is not interrupted, and the deadline is noticed when it returns.

At a checkpoint past the deadline the body stops with a failure that only
the scope can stop: `try` and `retry` inside the body do not capture it. An
operation the deadline interrupts while it waits may report that as its own
`Err`; a body that handles that error instead of propagating it is stopped
at its next checkpoint all the same. The failure
unwinds like any failure, so every block it leaves runs its `defer` and
`errdefer` actions (8.7), a block's owned process handles and network jobs are
cancelled first (11.8), and a callee's blocks are left before its caller's.
Deferred actions are never cut short by a deadline: scopes that are open
when an action starts do not apply while it runs, and a deadline that passes
meanwhile is delivered at the first checkpoint after it. A body that reaches
its end has finished, however late: the scope then returns `Ok`, and its
deadline no longer exists.

Scopes nest, and the nearest deadline wins: each open scope keeps its own
deadline, the earliest one to pass is delivered, and it ends every scope
inside the one it belongs to without those scopes reporting it. An inner
scope that times out returns its `Err` to the code around it, which goes on
under the outer deadline.

`wait until condition within limit` (8.6) is this scope around a polling
loop, and `retry backoff first..cap within limit` (8.8) uses the word for a
limit on its delays that interrupts nothing.
`with NAME = VALUE { ... }` is the scope for a resource
that has to be released: it binds the value, runs the body, and releases the
value however the body ends.

```xsh
{{.spec.with_resource.source}}
```

`VALUE` is an expression of a built-in resource type, and there are three:

| Type | From | Released as |
|---|---|---|
| `FsRoot` | `fs.open_root`, `fs.tempdir`, `FsRoot.open_root` | `root.close()` |
| `FsLock` | `fs.lock` | `fs.unlock(lock)` |
| `SshSession` | `ssh.connect`, `ssh.connect_all` | `ssh.close(session)` |

`FsLock` is an opaque handle. Its `path` and `shared` fields are readable and
immutable; it has no public identifier, cannot be constructed from a record,
and is not JSON-compatible. `SshSession` is opaque in the same way and has no
fields: it cannot be built from a record, shown in a format string, serialised
or traced, and `ssh.info` is the way to read facts about a live session. An
evaluator that receives a session, as a `par-map` worker does, can use it. Resource handles belong to the evaluator that
created them. Using a foreign evaluator's handle fails before looking up or
consuming any local resource, even if their internal identifiers coincide.

Any other type is a check error (`check.with-resource`) that names these, and
that includes `Any`, an unresolved type, and a `Result` that was not
propagated:

```xsh
{{.spec.with_resource_type.source}}
```

There is no protocol a program can implement; the checker knows the resource
types and how each is released. A `ProcessHandle`, a `NetJob`, and an open
stream are released by the block that owns them (11.8). An ordinary block also
releases its owned `FsRoot`, `FsLock` and `SshSession` after the block's defers. Use `with`
when a capability release must be reported as the scope's `Err`. The HTTP
pools of `net.pool` are closed by name, not through a value; the staged socket
functions of the `linux` and `unix` modules are sequences, not one value with
one release.

`NAME` is immutable and in scope for the body only (`_` binds nothing). The
value is an ordinary expression: a failure in it, such as the `?` of
`fs.open_root(path)?`, goes where it would go anywhere else, and the body
does not run. Several bindings are separated by commas, and line breaks may
surround each. They are entered left to right, each value evaluated with the
names before it in scope, and released right to left. When a later value
fails to open, the resources already bound are released before the failure
goes on.

A resource is released on every way out of the scope: the body reaching its
end, `return`, `break`, `continue`, a failure that propagates (`?`, `fail`, a
failed statement, a runtime failure), `exit`, cancellation, and the deadline
of an enclosing `within`. The release runs after the body's own defers and
after the body's owned handles are cleaned up (8.7, 11.8), as a deferred
action registered when the resource was bound runs.

The scope follows the rule of `cd` and `env`. In statement position it
returns `Result[Unit]`, and a failure propagates as a failed statement does
(8.1), with or without `?`. In value position it returns `Result[T]` of the
body's tail and needs no parentheses; the tail is computed before anything is
released. A `Result` tail stays nested, and so does the scope as the tail of
a `try` block. As the tail of a function that returns `Result[T]`, the scope
with a `T` tail is the function's result. In value position the scope ends
at its body: `else` after it is a parse error, because the grouping form is
a statement.

A generic callable may return from every path of the resource body. Such a
scope has no tail value to infer; its returns still release the resources.

A `with` body that returns or exits on every path leaves no continuation after
the block: a statement after it is unreachable (`lint.dead-code`), and as the
last statement of a function the block needs nothing after it to satisfy the
function's result.

The scope's `Err` reports only a release that failed after the body reached
its end. Every resource is still released; the first failure, in release
order, is the `Err`, and a later one is reported as a cleanup failure with
its location (8.7). Failures inside the body propagate to their ordinary
destination, and a release never replaces or hides one: when a release fails
after the body failed or left early, the body's failure or exit stays
primary and the release failure is reported as a cleanup failure, exactly
as a failing `defer` is while another failure propagates.

A body may release its resource early, by `root.close()` or
`fs.unlock(lock)`. An explicit repeated release fails with "handle is not
active". The scope's release skips a capability already released, and still
fails for a value that never named a live resource.

The value may leave the scope, as the tail or through an assignment, but it
names a released resource afterwards. The scope needs the `fs` effect and is
rejected in pure functions.

`lint.redundant-close` reports a deferred close of a locally created `FsRoot`
when checked binding identities prove that removing it preserves cleanup
order. Its fix removes the defer. Earlier deferred actions, aliases, escapes,
unknown helper calls, and another explicit release prevent that fix. There is
no corresponding fix for `defer fs.unlock(lock)`: its release failure is
observable, while ordinary scope cleanup drops capability-release errors.

### 10.5 Environment access

```xsh
{{.spec.env_strings.source}}
```

- `e"NAME"` has type `Result[Str]` and reads exactly what `env.Str.NAME` and
  `env.get("NAME")` read, so `?`, `??`, and `match` handle it like any other
  `Result`. `lint.prefer-env-string` rewrites `env.get("NAME")` and
  `env.Str.NAME` with a literal identifier name to `e"NAME"`. It leaves
  `env.get_or("NAME", fallback)` alone: that call fails on a value that is not
  UTF-8, where `e"NAME" ?? fallback` falls back.
- `env.Path.NAME -> Result[Path]` and `env.PathList.NAME -> Result[List[Path]]`
  read static names as native bytes. `env.get(name)`,
  `env.get_or(name, fallback)`, `env.int`, `env.bool`, `env.path`, and
  `env.path_list` read computed names; the typed readers use their fallback
  only for an unset variable and fail on a present value they cannot convert.
  Both `env.list()` and `env.entries()` return variables in bytewise name
  order, including any overrides in the current scope. `env.list()` returns
  `{name: Str, value: Str}` records and fails at the first invalid UTF-8 name
  or value, checking the name first. `env.entries()` preserves the original
  bytes in `{name: Bytes, value: Bytes}` records.
  On macOS, XSH startup may add `__CF_USER_TEXT_ENCODING` even when it was
  absent from the environment passed to the process.
- A `Str` lookup fails when the variable is missing (`env-missing`) or not
  valid UTF-8 (`invalid-utf8`); bytes are never decoded lossily. Child
  processes still inherit non-UTF-8 values unchanged.
- `e"NAME" = value` is a statement that sets the variable in the evaluator
  environment. It takes only `=` (`check.assign-target` otherwise). The value
  is an expression or run form whose type converts to one argv item (11.4), as
  overlay fields do; `null`, optionals, `Bytes`, and lists other than `List[Path]` (10.4) are
  `check.env-value`, and a value containing NUL fails at runtime. A bare word
  on the right is a binding, as everywhere in expressions: `e"CC" = clang`
  names a binding `clang`, and the literal is `e"CC" = "clang"`. There is no
  unset; scope a temporary change with `env (...) { ... }` instead.
- The assignment lasts until the innermost enclosing `env` scope ends, which
  restores the environment the scope entered with (10.4); outside any `env`
  scope it lasts for the rest of the script. `cd` scopes restore only the
  directory. The environment is evaluator state, not a binding, so an
  assignment made in a called `proc` is visible to its caller. Every later
  child process inherits the variable, and a `NAME=value` word on a `run`
  still overrides it for that child alone.
- Reads and assignments need the `env` effect and are rejected in `pure`
  functions.
- `env.PATH` is a scoped mutable view with `prepend(path)`, `append(path)`,
  `pop()`, and `in`/`not in`. Its operands must be `Path` values; a string
  literal there is one (4.4). Its methods
  assign the environment, so they need the `env` effect like any assignment.
  Each read captures the current entries. A stored read keeps those entries
  when the environment changes; its methods still change the active environment.
  Across an `Any` boundary, the captured entries retain the observable behavior
  of `List[Path]`: list validation and type tests succeed, equality compares
  entries, and JSON requires explicit conversion of each `Path`. A runtime
  `EnvPathList` test or validation does not establish the checked view capability.

## 11. Processes

### 11.1 Run forms

External programs run only through `run`. A bare `make -j4` is not a process
call and never searches `PATH`.

| Form | Value position | Statement position |
|---|---|---|
| `run cmd ...` | `Status` | asserts success; propagates `ProcessError` |
| `run.status cmd ...` | `Status`, never fails on exit status | status discarded |
| `run.text cmd ...` | `Str` (stdout); propagates `ProcessError` | output discarded |
| `run.bytes cmd ...` | `Bytes` (stdout); propagates `ProcessError` | output discarded |
| `run.capture --text cmd ...` | `{status, stdout: Str, stderr: Str}`; propagates `ProcessError` | output discarded |
| `run.capture --bytes cmd ...` | `{status, stdout: Bytes, stderr: Bytes}`; propagates `ProcessError` | output discarded |
| `run.stream --text cmd ...` | `Stream[Str]` (stdout lines); propagates `ProcessError` | |
| `run.stream --bytes cmd ...` | `Stream[Bytes]`; propagates `ProcessError` | |

A capturing form, which is every form but plain `run` and `run.status`,
fails the enclosing function on a failed command, exactly as the same form
followed by `?` does: the function must be able to fail (`check.try-context`),
the propagation needs the `error` effect, and the error is the
`ProcessError`.

```xsh
{{.spec.run_propagation.source}}
```

`try` before the form keeps the failure as a value instead:

```xsh
{{.spec.try_run.source}}
```

`try run...` is a `Result` of what the form yields and a `ProcessError`. It
reads its words to the same end as the form, and writing a `?` after it is a
parse error. It applies to the capturing forms; plain `run` and `run.status`
yield a `Status`, so `try` before them is `check.try-result`.

A trailing `?` applies to the whole run form and is still accepted after a
capturing form, where it says nothing more: `run.text git rev-parse HEAD ?`
is `run.text git rev-parse HEAD`, and `lint.redundant-propagation` removes
it. A run form reads its words to the end of its line, a `;`, a `}`, a `|>`,
a `?`, or the `)` of the parentheses that group it. Before anything else,
such as the `,` or `)` of a call's arguments, an operator, or a postfix
guard, the `?` is also what ends the form, and there it stays:
`render(run.text git describe?, width)`. The lint decides this from where the
form sits in its expression, so parentheses that group nothing and line breaks
do not change what it reports. A postfix `?`, `?.`, or `?[` on a
grouped form is the form's propagation: `(run.text cmd)?` is
`(run.text cmd)`.
A run form followed by `|>` heads a value pipeline wherever it is written,
including at the start of a statement or initializer:
`let rows = run.stream --text git log |> take(5)`.
The target is resolved as follows: a bare word with no `/` is looked up in
`PATH`; a target containing `/` is a relative or absolute path; a `Path` value
uses its native bytes; a `Str` value is UTF-8 and may not contain NUL. Failure
to find, access, or execute the target is a distinct `ProcessError` variant.
The child's `argv[0]` is the target as written, not the path it resolves to,
so `run tar ...` presents `tar` to the program as a shell does.

A spliced target, `run @argv` or `run @(expr)`, is a whole command vector: its
first element is the target, resolved by the rules above exactly as a target
written in its place; the remaining elements lead the arguments, ahead of any
written after the splice. Every run form accepts it, as do the segments of a byte
pipeline, and `spawn run`.

```xsh
{{.spec.run_argv.source}}
```

An empty vector names no program. The run form fails with
`ProcessError.InvalidTarget` before anything starts, in value position too,
and an empty list literal in target position is a check error
(`check.run-target`). A vector of type `NonEmpty[T]` (4.13) cannot be empty,
so a function that runs its argument declares the parameter that way and its
callers prove it; a plain `List[T]` is still accepted and still fails at run
time when it is empty. A standalone interpolation in target position
(`run $program`) is still exactly one argv item.

A grouped body may span lines when `(` is followed by a newline:

```xsh
{{.spec.run_block.source}}
```

### 11.2 Success and failure

Plain `run` in statement position, and every byte pipeline in statement
position whose first segment is plain `run`, fails with `ProcessError` on a
nonzero exit, a signal death, a setup failure, or a failed pipeline segment.
A pipeline is pipefail: every started segment runs to completion and is
reaped, and the error is `PipelineFailure` naming the failing segment's index
and target. One exception keeps `cmd | head` usable: a segment killed by
`SIGPIPE` is not a failure when a later segment exited with an accepted code
(`0`, or a code in its own `--accept` list); its `Status` segment still reports
the signal. When several segments fail, the error names the first that was not
killed by `SIGPIPE`. In value position plain `run` and `run.status` yield the
`Status` as data, for a pipeline too: `status.success` is false when any
segment failed under the same rule, and `status.segments` holds each segment.
A pipeline whose first segment is `run.status` discards the status in
statement position. `run.text`, `run.bytes`, and
`run.stream` fail on an unsuccessful exit. `run.capture` yields its record
even for a nonzero exit, and fails only on setup, timeout, cancellation,
capture-limit, and decoding errors.
An executable with an unrecognized format fails with `exec-format`; XSH does
not invoke a shell to interpret it.

Diagnostics for failed commands include the working directory and a quoted
rendering of argv. Environment overlays are not shown.

### 11.3 Run options

Options follow the run form, before environment overlays:

```xsh
{{.spec.run_options.source}}
```

Within each segment, option values evaluate in written order, followed by
environment values and the command target. Arguments and redirection targets
then evaluate in their written order. Each operand value is converted and
checked before the next operand evaluates. A failure skips later operands.
The run form starts its child processes after all segments finish operand
evaluation.

- `--timeout=DURATION` measures from spawn. When it expires, the child is
  terminated and the form fails with `Timeout`.
- `--cpumax=N` requests a CPU quota of `N` percent of one core (values above
  100 are allowed). Linux enforces it with cgroups v2 and fails with a
  `ProcessError` if that is unavailable. macOS ignores it, and other platforms
  reject it. In a pipeline it is allowed only on the first segment and covers
  the whole pipeline.
- `--accept=CODES` takes a non-empty `List[Int]` of unique codes in `0..=255`,
  evaluated once before spawning. An ordinary exit counts as success exactly
  when its code is in the list, including rejecting `0` if `0` is absent. The
  `Status` and captured records still report the actual code. A signal
  death is never accepted. A rejected exit is `Err(UnexpectedExit)` for
  `Result` forms and a propagated failure for status forms. A malformed
  dynamic list is a runtime error before any child starts. In a pipeline each
  segment applies its own list. The option requires the `error` effect.

### 11.4 Argv conversion

Every argv item is a byte string without NUL. Conversions:

| Value | Argv bytes |
|---|---|
| `Str` | UTF-8 |
| `Path` | native bytes |
| `Int`, `UInt` | decimal |
| `Bool` | `true` / `false` |
| `List[T]` | only via `@` or a standalone interpolation, one item per element |
| `Union[...]` of the scalar types above | as the member the value is |

`Null`, `Bytes`, records, maps, `Result`, `Status`, errors, handles, callables,
and `Unit` are rejected at check time where the type is known and at runtime
otherwise. Convert explicitly (`.utf8()?`, `.pid`); a `Path` needs no
`.display()`, which would only replace its non-UTF-8 bytes. There is no
word splitting at any point: `run rm $file` passes exactly one argument
whatever `file` contains.

Every place that hands bytes to the operating system converts this way, so a
`Path` goes there as itself: an item of `process.command_argv`'s `argv` and
its `target`, the name given to `process.which`, an item of the `args` of
`test.run_script` and `test.expect`, a value of an `env` scope overlay, and a
value of the `env` of a command plan (`process.command_argv`) or of a native test run (`test.run_script`,
`test.run_xsh`, `test.run_xsht_trace`). `.display()` before such a sink only
replaces the bytes that are not UTF-8.

An argument list may be written in the call or built first. Its type is then
`List[Str]`, `List[Path]`, or `List[Union[Str, Path]]` when it holds both:

```xsh
{{.spec.argv_union.source}}
```

### 11.5 Capture

`run.text`, `run.bytes`, and `run.stream` capture stdout and inherit stdin and
stderr. `run.capture` captures stdout and stderr. Output is exact, with no
trailing newline stripped. `--text` requires valid UTF-8, while `--bytes`
decodes nothing. Each captured stream is limited to 16 MiB; exceeding the
limit terminates the child and fails with `CaptureLimit`. Captures never
deadlock on full pipes. A process stream yields lines as the child produces
them. Its completion check (exit status, `--accept`, decoding) can fail after
rows were consumed, and a consumer that stops early cancels and reaps the
child.

Starting a process stream propagates `ProcessError`. Pulling its items has the
same checked error contract as any fallible `Stream[T]`: `Error`, because the
stream type carries no pull-error type. A `try` that consumes the stream must
therefore allow `Error`, even when the stream came directly from `run.stream`.
The runtime error keeps its concrete family and variant, so the captured value
can still match `ProcessError.UnexpectedExit`, `ProcessError.Timeout`, or another
process error.

Timed `run.stream` needs the host to retain child exit status. Starting a timed
stream while `SIGCHLD` is ignored or `SA_NOCLDWAIT` is set fails with `HostIo`
before the child starts. Setting `SIGCHLD` to ignore or enabling `SA_NOCLDWAIT`
while a timed stream is active invalidates its child identity, even if you later
restore status collection. The stream reports `HostIo` when it next checks
completion and does not signal or reap an unverified process ID.

### 11.6 Pipelines, redirections, and environment

```xsh
{{.spec.redirections.source}}
```

Byte pipelines connect stdout to stdin; each segment must be its own `run`.
The first segment's form chooses the form of the whole pipeline. Only the first
segment may name a form other than plain `run` or `run.status`. A
`run.text`, `run.bytes`, or `run.capture` head captures the last segment's
stdout, and every later segment must be plain `run`:

```xsh
{{.spec.captured_pipelines.source}}
```

A capturing pipeline fails under the same pipefail rule as a statement
pipeline (§11.2), naming the failing segment, except that `run.capture` returns
its record for a completed pipeline and reports the failure in `status`.
`run.text` and `run.bytes` inherit stderr for every segment. `run.capture`
captures every segment's stderr into one `stderr` buffer, interleaved in
arrival order. Each captured buffer has the §11.5 limit, and exceeding it
terminates the whole pipeline with `CaptureLimit`. `run.stream` cannot head a
pipeline. A pipeline that breaks these form rules is a check-time error
(`check.pipeline-capture`).
Redirection targets are typed path values or non-negative file descriptors
(`>& 2`). `>`/`2>` truncate and `>>`/`2>>` append. Stdin `<` also accepts
`Bytes`, sent exactly with no temporary file (empty bytes closes stdin at
once); a `Str` is a file path. `NAME=value` words before the target set the
child's environment only. Traces record argv, environment overlays, cwd,
segments, and redirections as structure, never as reconstructed shell
strings.

### 11.7 `spawn`, `wait`, and `cancel`

```xsh
{{.spec.spawn_wait.source}}
```

- `spawn run ...` starts exactly one child immediately and returns
  `Result[ProcessHandle, ProcessError]`. It accepts the arguments, options,
  overlays, and redirections of plain `run`, but not pipelines, captures, or
  streams. `spawn command` starts a `Command` plan the same way.
- `wait handle` returns `Result[Status, ProcessError]`; `wait [h1, h2]` waits
  for every distinct handle in order and returns `Result[List[Status],
  ProcessError]`. After an error it keeps draining the remaining handles,
  then returns the first error without partial statuses.
- `handle.cancel(signal: "TERM", kill_after: 2s)` signals the child's process
  group, sends `SIGKILL` after `kill_after` if needed, reaps it, and returns
  `Result[Unit, ProcessError]`. Cancelling is idempotent: on a handle whose
  child has already exited, or that a `wait`, an earlier `cancel`, or its
  owning scope (11.8) has already consumed, it does nothing and returns
  `Ok()`, so `defer handle.cancel()` is safe in the scope that owns the
  handle. An unknown `signal` name is still an error.
- Nonzero exits and signal deaths are `Status` data. Setup failures, timeouts,
  cancellation, and invalid handles are `ProcessError`. A trailing `?` applies
  to the whole `spawn`, `wait`, or `cancel` expression.
- A handle exposes `pid`, `command`, `argv`, and `detached`, which stay
  readable after the child is gone. `command` is the target and `argv` the
  vector the child received, `argv[0]` first. The first `wait` or `cancel` consumes the
  child; a later `wait` through any alias fails with `ProcessError.Unknown`,
  and a later `cancel` is the no-op above.
- `wait until` begins the polling statement of 8.6; `until` is reserved, so it
  never names a handle.

### 11.8 Ownership of live resources

The lexical scope that creates a live resource owns it. This applies to
`ProcessHandle`, `NetJob`, open streams, `FsRoot`, `FsLock`, and `SshSession`. When a value
containing a resource becomes part of a value in an enclosing scope, ownership
moves to that receiving scope: this happens for a returned or block value, a
`break` value, an assignment to an outer binding, or a yielded value. A
resource created in any nested scope inside the receiving scope moves with the
value, so an intermediate scope does not release a resource that remains
reachable from an outer value. Passing a handle as an argument lends it; it
does not transfer ownership. `process.spawn(plan)` is separate: it returns a
record containing the child's pid and releases the child to the background
reaper instead of returning a live `ProcessHandle`.

Scope exit has two phases around its deferred actions. First, the scope stops
its owned activities: open streams are cancelled, non-detached process handles
are cancelled and reaped, detached handles are released to a background
reaper, and network jobs are cancelled and drained. Cancelling a suspended
script producer runs that producer's own defers. Then the scope's `defer`
actions run. After them, the scope closes its still-owned roots and unlocks its
still-owned locks, newest first; closing a temporary root also removes its
directory. Removal works through the opened directory, never the saved path: if
the directory was moved, or its path now names another entry, the directory is
left in place and an explicit `root.close()` returns an `fs-root` error. A defer can use these capabilities and can release them early. An
explicit `root.close()` or `fs.unlock(lock)` returns an error for an already
released capability, while scope cleanup skips a capability released earlier.
For an exact local `ProcessHandle`, `NetJob`, `FsRoot`, `FsLock`, or `SshSession`, a direct
unconditional consuming operation makes later uses of that binding a
`check.use-after-release` error:

```xsh
{{.spec.use_after_release.source}}
```

The check follows binding identity within its block, including later evaluated
subexpressions of the consuming statement. A call consumes its receiver or
argument after evaluating its receiver and arguments. Earlier reads in the
same statement remain valid. A release hidden in a branch, loop, comprehension,
deferred action, short-circuit expression, conditional comparison operand,
pipeline, or another function does not establish that the local was consumed.
Reassigning a mutable local gives it a fresh live value. Alias locals, resources
stored in containers, and values reached through projections are not tracked. `ProcessHandle.cancel`
remains allowed after release because cancellation is idempotent.
Ordinary block cleanup drops capability-release errors. A `with` resource
scope (10.4) reports a release failure as its `Err` when the body reaches its
end. Activities created by a defer are stopped as the scope finishes.

A `NetJob` is consumed by its first `wait()` or `cancel()`, and either one
fails on a consumed job (`net-job-not-live`): only a process handle's `cancel`
is idempotent. `process.kill(pid)` names a pid, not an owned handle, and fails
with `process-missing` once the child is reaped. These are process and transfer
fan-out, not an async runtime: there are no futures, asynchronous callbacks,
channels, or `await`. `process.wait_any` waits for one of the supplied process
handles, and a work list (13.5) hands a `for` loop each callback result as it
finishes.

### 11.9 Command plans

```xsh
{{.spec.command_plan.source}}
```

`process.command_argv(target, argv)` builds a plan from data; its `argv`
includes `argv[0]`. `target` selects the program, resolved as a run target
(11.1), and the child receives `argv` exactly: its `argv[0]` is the first item,
which need not name `target`, as a multi-call program needs. Only
`unix.exec_env` with `argv0` replaces it, and a plan from `FsRoot.command`
presents its path instead. Named arguments set the plan's `cwd`, `env`, `stdin`
(`Path` or `Bytes`), `stdout`, `stderr`, `stdout_append`, `stderr_append`,
`timeout`, `cpu_max`, `accept`, `detach`, `new_session`, `ignore_hup`, and
`same_group`; an unknown, duplicate, or invalid argument is a check-time error.
At process start, host limits on the combined argument and environment size
apply; an oversized launch fails to spawn.
A `process.command { ... }` block is not a call argument and is rejected with
`parse.builder-block`:

```xsh
{{.spec.builder_block.source}}
```

An unannotated wrapper retains the requirement that
its target and each argv item are `Str` or `Path`; separate calls may use either
domain. An unannotated stdin parameter likewise accepts either `Path` or `Bytes`
at separate calls. This does not widen list storage or admit ordinary argv conversions such
as `Int` and `Bool`. When the executable is `argv[0]`, the vector alone is
the command (`run @argv`, 11.1); `command_argv` is for an executable that
intentionally differs from it. `process.run(plan)` returns `Ok(Status)` for any
completed process and `Err` for setup, timeout, or cancellation failures.
Pipelines, captures, propagation, and redirection syntax are not plan inputs;
use the `stdin`, `stdout`, and `stderr` arguments for redirections. `same_group` applies to `spawn`: the
child stays in the caller's process group instead of leading its own, so
cancelling its handle signals only its pid, and it conflicts with `detach` and
`new_session`.

## 12. Signals, Cancellation, And Exit Status

### 12.1 Cancellation

Every `run` command gets its own process group, and a byte pipeline shares one
group. When XSH receives `SIGINT` or `SIGTERM` with no matching hook, it
forwards the same signal to active child groups, waits a short grace period,
kills the remaining children with `SIGKILL`, cancels live handles and network
jobs, runs cleanup, and fails with `Canceled`; the script exits `3`. Cleanup
is every `defer` and every `errdefer` action (8.7) of the scopes that were
open: cancellation leaves each of them with an error. A scope's outcome is
decided once, at the checkpoint immediately before its cleanup starts, so a
signal recorded by then runs both its `errdefer` and its `defer` actions. The
script's outcome is decided with the last scope whose statements it runs: at
the checkpoint after its last top-level statement or, when `main` is called
automatically, at the checkpoint before the cleanup of `main`. A signal
recorded after the script's outcome was decided as success does not cancel it,
with or without a hook: a hook still runs (12.2), the remaining `defer` actions
run under the rules of cancellation cleanup below, and the script keeps its
exit status unless a deferred action fails (`3`) or the hook ends the run with
a nonzero status (12.2).

Cleanup that runs after a signal was handled, or after the script's outcome
was decided, and the body of a running hook are not canceled by that signal:
their process and pipeline waits, `fs.copy_file` reads, network job waits,
`unix.poll_fds` waits, and parallel stream work run to completion. A second
signal escalates them (12.2). XSH does
not manage descendants that move to another process group or session.

OS signal handlers only record that a signal arrived. XSH code runs only at
checkpoints: between statements, at loop iterations, around deferred actions,
while waiting on processes, pipelines, and network jobs, during `time.sleep`
and `unix.poll_fds`, and while scheduling or collecting parallel stream work.
While `fs.copy_file` reads a FIFO or device, a recorded signal ends the copy
with a `canceled` error before its next read. CPU-bound expression evaluation
and blocking host calls other than those waits observe a signal at the next
checkpoint. A
top-level runner clears prior signal state before installing its handlers.
No hook is armed before the first statement runs (12.2), so a `SIGINT` or
`SIGTERM` recorded while the `xsh` runner prepares a program ends the run with
status `3` and no output. Preparation observes it once per parsed top-level
statement, loaded module, checked top-level statement, type expansion, lowered
function, and verified function, including the verification of a
prepared-cache image, so no statement runs and no partial prepared-cache entry
is published. An embedding host
that starts another independent run in the same process clears old state before
preparing that run; nested work shares the active run's signal state.
At startup, the script runner leaves inherited `SIGINT` and `SIGTERM` actions
set to `SIG_IGN` unchanged, so an ignored signal remains ignored across an
`exec` into XSH.
An inherited ignored `SIGCHLD` is the exception: the runner restores its default
action, because a kernel that discards child statuses would leave every started
command unobservable.

### 12.2 Signal hooks

An entry script may declare one hook per signal at its top level:

```xsh
{{.spec.signal_hook.source}}
```

- Names may omit `SIG` and are case-insensitive: `HUP`, `INT`, `QUIT`, `TERM`,
  `USR1`, `USR2`, `ALRM`, `XCPU`, and `XFSZ` (where the platform has them).
  Numbers, `KILL`, `STOP`, `PIPE`, and job-control signals are rejected, and
  `TERM` and `SIGTERM` conflict.
- The effect list is required (`[]` for none). Hooks are not allowed in
  imported or loaded modules, cannot be exported, and are unsupported in
  `xshi`.
- A hook is armed when its statement executes. It sees procs, pure functions,
  and top-level values evaluated before it, with binding values captured when
  it is armed. Helper calls share that snapshot. A signal that arrived before
  arming is treated as having no hook.
- The first handled signal starts shutdown and runs its hook at most once,
  with its own defers. A second handled signal escalates: no hook re-entry,
  immediate `SIGKILL` of owned process groups, and remaining cleanup may be
  skipped.
- `SIGKILL` of the script process itself runs no hook, `defer` or `errdefer`.
  Owned children run in their own process groups, so they outlive it; a
  supervisor that must stop them signals those groups or their cgroup.
- Shutdown during top-level initialization skips the automatic `main` call;
  bindings whose initializers did not run remain uninitialized.
- `--pre-cancel` (default `150ms`) is how long the hook may delay forwarding
  the signal to already running children. The signal is forwarded when the
  hook finishes or when the hook reaches a checkpoint after the budget. Work
  the hook itself starts is not sent the primary signal, so a hook can run
  orderly handoff commands, but it is killed on escalation.

Hook exit status: `exit status` in the hook commits `status`, still
cancelling owned children (`force: true` also skips defers). A hook that
finishes normally exits `3` for `INT` and `TERM` and `128 + signal` for other
signals, unless the script's outcome was already decided as success (12.1),
which it then keeps. A hook that fails exits `3` with a traceback. A hook runs
at a checkpoint of the statement the signal interrupted, and a hook that fails
fails that statement there. After the script's outcome was decided as success,
a hook that ends the run with a nonzero status, by failing or by `exit` with a
nonzero status, makes the script a failed one from that point: the statement
it interrupted stops, and the `errdefer` actions cleanup has not yet passed run
with the remaining `defer` actions in their usual order (8.7). `exit 0` in the
hook keeps the decided success.

`unix.signal_setup(signals)` installs evaluator-owned capture before unblocking
those signals inherited from a daemon launcher. `unix.take_signals()` returns
`Result[List[Str]]`, draining canonical signal names while preserving distinct
signal kinds and coalescing repeats. Without installed capture it returns
`Err` with kind `unix-signal`. The daemon-start, signal-setup, and signal-drain
APIs cannot be combined with entry-script signal hooks; daemon-start rejects
hooks before spawning a child or replacing handlers. Capture restores the
previous dispositions and the thread signal mask when the evaluator ends.
Uncatchable signals and `CHLD` are rejected.

`unix.daemon_start(command, signals)` starts a fresh worker with inherited stdio,
the command environment and cwd, and the existing process group and session.
It forwards captured startup signals until the worker writes a readiness byte
to the inherited `NOTIFY_FD` writer or exits. Its `Result[Status?]` contains
`null` only after readiness, transferring daemon ownership to the service policy;
a non-null `Status` is the actual exit before readiness. It observes and reaps
only its worker. Before spawning, it rejects a `CHLD` disposition that discards
child status (`ignore` or `SA_NOCLDWAIT`). It retains child-status authority
until startup ownership transfers or its worker is waited for. A worker
duplicates the readiness descriptor with `unix.duplicate_fd`, closes the inherited original before running commands,
and acknowledges only after its initialization and session changes succeed.

`unix.spawn_process_group` starts the child in a new process group of its own;
with `new_session: true` it calls `setsid` instead, so the child leads a new
session and group whose IDs are its PID, and the result's `new_session` is
`true`. Descendants stay in that session unless they leave it, which lets a
supervisor find every process a dead child left behind by session ID.
`unix.spawn_with_tty` always starts a new session.

`unix.spawn_process_group`, `unix.spawn_process_group_log`, and
`unix.spawn_with_tty` reject ignored `SIGCHLD` or `SA_NOCLDWAIT` before launch
when the command has a CPU limit. `unix.spawn_logged_process_group` requires
retained child status for every command. Setup retains exact child identities
until success transfers PID ownership to the caller. A setup failure attempts
to terminate and reap owned children. Any cleanup failure accompanies the
primary error.

### 12.3 Exit statuses

| Status | Meaning |
|---|---|
| `0` | success |
| script-chosen `0..=255` | a final top-level `Int`/`UInt`, or `exit status` |
| `1` | `xsht lint` findings, `xsht fmt --check` mismatch, or `xsht test` failure |
| `2` | usage error, or a source, parse, or check failure (including invalid arguments to `cli main`) |
| `3` | runtime failure, top-level propagated `Err`, cancellation, or a failed hook |
| `4` | internal implementation error |
| `128 + signal` | tooling interrupted by a signal, or a non-`INT`/`TERM` hook that finished normally before the script's outcome was decided as success |

Tool and runtime failures take precedence over script-chosen statuses.
`xshi` statuses are defined in `docs/SPEC-INTERACTIVE.md`.

## 13. Structured Streams

### 13.1 Pipelines

A structured pipeline passes typed items through stages: `source |> stage |>
... |> stage`. It is unrelated to byte pipelines (`|`), and nothing in it is
text-split or globbed.

```xsh
{{.spec.pipelines.source}}
```

A collection source is a `List`, `Set`, or `Stream`, optionally inside one
outer `Result`. The source view removes only that outer layer; an additional
`Result` layer is a `check.stream-input` error. Use `?` explicitly to remove
another layer when the enclosing error boundary allows it. `Result` values
inside the source's item type remain ordinary item data.

The result of a pipeline depends on its last stage:

- a transformation stage yields `List[T]`, collected at the pipeline boundary;
- `collect()` yields `List[T]` explicitly;
- a terminal stage yields its own value (see 13.3).

Stage blocks see the current item as `.` (`where .kind == "file"`,
`map { .path.name }`) or bind it explicitly with `{ |item| ... }`, but not
both (6.9). They may contain statements followed by a tail. Inside a stage
block `.name` is always a field of the item, never a target-typed variant (5.5).

A `(` after a stage name always opens that stage's arguments, and a `{` after
the name or its arguments is the block of a stage that takes one. In the head
of a `for`, `while`, `if`, `match`, `with`, or `tempdir ... at`, a `{` right
after an empty `()` is the body instead: `for x in xs |> collect() { ... }`
loops over the collected list. Any other `{` there still belongs to the stage:
in `for x in xs |> fold(0) { ... }` the block belongs to `fold` and the loop
has no body, so group the pipeline or bind it first.

A stage that is not a stream stage is a value call: a bare method name uses
the previous value as its receiver (`text |> split(",")` is `text.split(",")`),
and a qualified function receives it as the first argument. One whole argument
may be `_` to place the value explicitly: `data |> render(template, data: _)`.
A trailing `?` propagates that call's `Result`. Any other value stage is an
error (`check.pipeline-stage`); an operator after a value call applies to the
whole pipeline, which must be grouped (`check.ambiguous-grouping`).

### 13.2 Laziness

Live sources produce items on demand: `fs.walk`, `fs.files`, `fs.dirs`,
`fs.children`, `fs.scan`, `Path.lines()`, `Path.bytes_lines()`, `run.stream`,
`List.to_queue()`, and `stream` producers. `Str.lines()` and `Bytes.lines()` split an existing buffer.

Bare `range(n)` and `range(start, n)` return `Stream[Int]` values that produce
each item when it is pulled, so a loop that leaves early holds no items it never
reached. Bounds are checked, and a range with more items than any list could
hold fails with a catchable allocation error, before the first item is pulled.
Pipeline `range` retains its eager materialization and its catchable allocation
failures.

Range source bounds must be positional `Int` expressions. The checker validates
each bound before execution, including bounds inside functions that are never
called.

`where`, `map`, `flat-map`, `tee`, `enumerate`, `take`, and `drop` process each
live item before the next is pulled. So do the folding terminals (`count`,
`sum`, `min`, `max`, `last`, `fold`, `reduce`, `reduce-by`, `each`, keyed
`count`, `group-by`, `unique-by`), which close the source at the first error.
`take`, `first`, `any`, and `all` stop pulling as soon as the answer is known
and close the source, so a producer's defers run. `sort`, `sort-by`,
`shuffle`, `batch`, `zip`, `par-map`, `table.print`, `collect()`, and binding a
pipeline with `let` materialize their input. The one exception is a `for` loop
over a queue piped straight into `par-map`, which runs as a work list (13.5).

`for item in pipeline { ... }` consumes serial stages item by item without
building a list. `break`, `continue`, errors, and `take` close the source.

### 13.3 Stages

| Stage | Result |
|---|---|
| `where`, `map`, `flat-map`, `tee`, `enumerate`, `take(n)`, `drop(n)`, `unique-by`, `sort`, `sort-by`, `batch`, `zip(other)`, `repeat(n)`, `range`, `par-map` | stream of items (collected as `List`) |
| `collect()` | `List[T]` |
| `count()`, `count { key }` | `Int`; or `Map[Int]` of counts keyed by the key's text |
| `sum()` | `Int` |
| `min()`, `max()`, `first()`, `last()` | `Result[T]` (empty input is `Err`) |
| `any`, `all` | `Bool` |
| `fold(init) { |acc, item| ... }`, `reduce { |acc, item| ... }` | accumulator |
| `reduce-by(sum:/min:/max: true) { {key, value} }` | `Map` of reduced values |
| `group-by { key }` | list of `{key, items}` groups in first-seen order |
| `shuffle(seed)` | shuffled `List[T]` |
| `each { ... }`, `table.print(...)` | `Unit` |

Inferred pipeline bodies retain the `sum()` input requirement `Int` and its
`Int` result. `min()` and `max()` retain their actual item type in `Result[T]`.
Their inferred `MinMaxItem(T)` predicate admits Bool, Int, UInt, Float,
Duration, Str, Path, and records whose fields recursively satisfy this predicate.
Lists, Result values, Any, and other opaque values are rejected. Records compare
lexicographically by sorted field name and then by field value; a shorter record
precedes a longer record when all shared fields compare equal. Floats compare
numerically, including infinities, and signed zeros compare equal. NaN anywhere
in an item produces an `unordered-extrema` error, even in a singleton input.
Values of different scalar kinds cannot be compared and produce an
`unordered-extrema` error, including in corresponding record fields. Equal
extrema retain the first item. `reduce-by(min: true)` and
`reduce-by(max: true)` apply the same ordering to projected values. This domain
is distinct from the sort-key domain. Empty selections return an error. Source
failures and cleanup keep the ordinary pipeline behavior.

The adapters `text.lines()`, `bytes.chunks(size)`, `json.lines()`, and
`json.stream()` are valid only as the first stage.
`text.lines()` takes `Str` and produces `Str` items; `bytes.chunks(size)` takes
`Bytes` and produces `Bytes` items, with a positive `Int` size. Both JSON
spellings take `Str` containing newline-separated JSON values and produce `Any`
items. These adapters materialize the buffer before downstream stages run,
including `take(0)`. JSON parsing skips whitespace-only lines and rejects a
malformed line even when a later stage would discard it. The source expression
finishes, including its defers, before chunk-size evaluation.

`table.print(columns: ...)` requires record items, including records with opaque
`Any` fields. It adds no display requirement to individual fields. Columns are
an optional `List[Str]`; without it, columns come from the records' field names.
A selected field that is absent renders as an empty cell. Configuration is
evaluated before pulling a live source. The stage materializes and closes that
source before rendering; a failed pull produces no partial table. Its result
is `Unit`.

### 13.4 Callbacks and errors

Callback parameters may shadow enclosing bindings; names within one parameter
list must be distinct (`check.duplicate-name`). A fold or reduce initializer
uses the enclosing scope before the callback parameters are bound.

- `where`, `any`, and `all` require a `Bool` callback result, `sort-by` a
  sortable key, and keyed `count` a `Str`, `Int`, `UInt`, or `Bool` key. A
  `Result` there is a type error: add `?` to propagate.
- `map` and `par-map` keep whatever the callback returns. Without `?`, a
  fallible callback yields `List[Result[T, E]]` and every item runs (collect
  all). With `?`, the first failure stops the stage and propagates
  (short-circuit).
- `each` and `tee` callbacks are statement bodies: a `Result[Unit]` failure
  propagates. Generic functions use the same rule. Passing a `Result` as an
  input item does not propagate its error.
- `flat-map` callbacks return a `List` or `Stream` per item (a live stream is
  drained before the next item). A `Result` is not implicitly unwrapped; a
  callback returning one is a check error (`check.flat-map`). Use `?` inside
  the callback to propagate its error.
- `fold` and `reduce` callbacks must return exactly the accumulator's type and
  run serially. A `Result[T]` accumulator keeps `Err` values as data.
- `reduce-by` keeps one accumulator per key, and its callback must return the
  `{key, value}` record directly. String, integer, and boolean keys convert
  to text; other keys fail at runtime. Generic callbacks retain their actual
  value type, including opaque `Result` data. `sum` adds numbers, or records
  field by field. Exactly one of `sum`, `min`, `max` must be true.
- `group-by` and `unique-by` compare whole key values (including `Result`s).
  `unique-by` keeps the first item per key.

`map`, `where`, `flat-map`, `each`, `tee`, `sort-by`, `group-by`, `unique-by`,
`any`, and `all` also accept a statically known function in place of a block:
`map(normalize)`, `sort-by(size_key, desc: true)`. It means exactly
`{ |item| normalize(item) }`. Dynamic callables and bound methods need an
explicit block.

### 13.5 Configuration and parallelism

Stage options are ordinary named arguments: `par-map(jobs: 8)`,
`sort-by(desc: true) .size`, `batch(count: 100, max_bytes: 65536)`,
`take(10)`. They evaluate once, in written order, when the stage starts, never
per item. `jobs`, `batch` limits, and chunk sizes must be positive; `take`,
`drop`, and `repeat` accept zero. `batch` needs at least one limit, closes a
batch at the first limit reached, and keeps a final short batch.
`batch(max_argv: true)` sizes batches to fit an argv.
Count-only batches preserve arbitrary item values. Byte-bounded and
argv-bounded batches require argv-compatible items: `Str`, `Int`, `UInt`,
`Bool`, `Path`, `Duration`, or a union whose members all support that
conversion. Generic batches retain the same requirement for each call.
An explicit `max_argv: false` adds no item conversion requirement.

`par-map` maps items on a bounded pool of workers (by default about one per
CPU) and keeps input order. The stage is eager: it maps every item before the
next stage sees one, and the code around the pipeline does not run while it
does. So a later `take`, a `break` around the pipeline, or a `return` after
it never finds a worker running, and none of them can leave while the stage
runs. Only what happens inside an item, or outside the script, ends the stage
early.

A callback may read bindings declared outside it and assign to its own locals.
The checker rejects a direct assignment to an outer binding, field or element,
including in a procedure declared inside the callback. It also rejects a
direct environment assignment unless the callback has opened its own `env`
scope (`check.par-map-captured-write`). When a called procedure attempts one
of these writes, the item fails at the assignment with
`par-map-captured-write`. This rule also applies to a call through an erased
`Proc`, to a single item or worker, to tracing, and to a fused reduction.
An `env` scope opened inside the callback gives it a private environment.
Independent I/O remains available. To combine items, return their values and
fold them after the stage, or use `reduce-by`.

An item fails when a failure leaves its callback: a `?` on an `Err`, a failed
statement-position `Result[Unit]`, a failed command or assertion, a runtime
failure, or `fail` (a `return` of an `Err`). When an item fails, the stage
stops: no new item starts, and each item still running is stopped as a
deadline (10.4) stops it. Its worker sends the child process it is running
`SIGTERM`, and `SIGKILL` after the grace period (12.1), fails the item at its
next checkpoint, and runs the item's cleanup; an item that handles that
failure is failed again at its next statement. The stage returns when every
worker has, and then propagates exactly as `map` does: one item's failure
becomes the enclosing function's `Err`. That item is the first, in input
order, of the items that failed on their own, meaning before their worker
acted on the stop. An item the stage stopped never reports, whatever it was
doing and wherever it stands in the input. So one failing item is always the
one reported, and when several items fail independently before the stop
reaches them, the earliest of those in the input is.

An item that leaves by a `return` that is not an `Err`, or by `break` or
`continue`, is not a failure: no new item starts, the items already running
run to their end, and the earliest item in input order that left or failed
decides the stage.

When the stage is given up from outside, by cancellation, a `within` deadline
(10.4), or the script shutting down, every item still running is stopped the
same way and the stage then fails with the reason it was given up.

A queue is a `Stream` that `List.to_queue()` starts with the list's items and
that `queue.push(item)` extends. Pulls take the oldest item. A pull that finds
the queue empty ends it, and a `push` to an ended queue, or to any stream that
is not a queue, fails with `stream-push`. A `for` loop whose iterable is a queue
piped straight into one `par-map` stage runs as a work list:

```xsh
{{.spec.work_list.source}}
```

The loop starts items from the queue while fewer than `jobs` run, and runs its
body with each result as soon as that item finishes, so results arrive in
completion order rather than input order. Items the body pushes start as
workers free up, and the loop ends when the queue is empty and no item is
running. An item starts with the bindings as they are when it starts. Its
callback follows the rules above and also cannot push to the queue
(`par-map-captured-write`), so only the body decides what runs next. An item
that returns an `Err` value is a result like any other. An item that fails, or
leaves its callback by a flow, ends the loop as it ends the eager stage, once
the loop reaches it in completion order; results that finished before it have
already run the body. A `break`, `return`, or failure in the body, a `within`
deadline, cancellation, and shutdown stop every item still running the same
way before the loop is left. Leaving the loop by any of these cancels the queue.
Any other source, a pipeline with more stages, or a `par-map` that is not
consumed by a `for` loop keeps the eager stage. `par-map`
followed by `reduce-by`, with or without an identity `flat-map` between them,
runs as one stage that reduces on the workers; it stops and reports as
`par-map` does. Every other stage runs serially. `each`,
`group-by`, and `count` reject `jobs:`.

`sort` and `sort-by` are stable. They order `Int`, `Str`, `Bool`, and `Path`
values, and records whose fields are themselves orderable (compared field by
field in field-name order). `desc: true` reverses. An `Any` item or key must be
validated to an orderable type before sorting; other unsupported types are
check-time errors.

Generic sorting retains the same key requirement for every call. A generic
record key includes every field supplied through its row tail. Keyed `count`
retains its separate requirement for `Str`, `Int`, `UInt`, or `Bool` keys and
converts each key to text. A callable that requires both domains accepts only
their intersection. Generic key requirements do not admit `Any`, callable
values, or resource handles.

### 13.6 Guidance

- Recursive walks follow filesystem order, which is not sorted. Add
  `|> sort-by .path` when order matters, including before `take` or `first`.
- For per-key counts or sums, use `reduce-by` or `count { key }`. `group-by`
  keeps every item.
- `par-map` pays for coordination; use it for heavy independent items such as
  hashing or running processes. Plain `map` is faster for cheap work.
- Binding a pipeline with `let` materializes it. Laziness and early stopping
  apply only when the pipeline is consumed in place by `for` or a terminal.
- Put `take` before `par-map` when a producer must stop early.
- When finishing one item decides what starts next, as in a dependency graph,
  push ready items to a queue and loop over `queue |> par-map`: a work list
  refills a worker as soon as it is free, where repeated list `par-map`
  batches wait for their slowest item.
- Prefer builtin methods inside stage blocks to small helper functions; each
  user call has a cost per item.

## 14. JSON

JSON is a boundary format. Decode it at the edge, check the shape the program
relies on, and keep the rest of the program in typed values.

```xsh
{{.spec.json_require.source}}
```

`json.read` and `json.decode` return `Any`, because parsing proves only that
the text was JSON. `.require(Package)?` is the trust boundary (5.3). Integers
that fit decode as `Int` and other finite numbers as `Float`. Integer tokens
outside i64 fail with `CodecError.Overflow`; integral finite floating-point
numbers normalize to `Int` when exactly representable. Duplicate object keys
fail with `CodecError.DuplicateKey` rather than replacing an earlier field.

JSON parsing and emission use the vendored Deser codec through direct XSH value
sinks and borrowed runtime/lowered views. Failures use `CodecError`: `Syntax`,
`Encoding`, `UnsupportedFormat`, `UnsupportedValue`, `Overflow`, `DuplicateKey`,
`Limit` and `Options`. Each carries `message`, `format`, optional `input_path`,
`line`, `column`, `offset` and `value_path`. Coordinates are absent when unknown;
line/column are one-based and offsets are zero-based. Syntax/encoding, overflow
and duplicate failures implement `InvalidData`; limits implement `CaptureLimit`.

Supplied JSON input is limited to 64 MiB, scalar strings to 16 MiB, nesting to
128 containers, each container to 1,000,000 entries, each value to 4,000,000
events and encoded output to 128 MiB. Exceeding a bound returns `CodecError.Limit`.
An unsupported value returns `CodecError.UnsupportedValue` before a JSON file
write changes its destination.

JSON-compatible values are `Null`, `Bool`, representable `Int`, finite
`Float`, `Str`, lists and sets, `Str`-keyed maps and records of compatible values,
optional values (absent as `null`), unions of compatible members, and
Str-backed enums (as their wire strings). Everything else needs explicit conversion: `Path` (`.display()`),
`Bytes` (`.base64()`), `Digest` (`.hex()`), `Duration`, `Status`, `Result`,
errors, handles, command plans, ordinary enums, non-`Str`-keyed maps, and
non-finite floats.

`json.encode` and `json.write` sort record keys in both compact and pretty
output; `pretty: true` changes indentation. A set is written as an array
of its elements in key order, so a `Set[Str]` is a sorted array.
`.require(Set[T])` accepts a set, or an array whose elements are distinct
values of `T`; an array that repeats an element fails with `schema`, because
a validation boundary does not drop data. `json.encode_lines` and
`json.write_lines` emit one compact value per line, each followed by a newline.
Both apply the codec sequence limits of 1,000,000 items and 128 MiB of total
encoded output. They build the complete output before returning or writing;
an encoding failure produces no partial text and leaves the destination intact.

Not every temporary value needs a schema. A record literal is already typed:

```xsh
{{.spec.json_write.source}}
```

Programs that operate on unknown JSON (formatters, filters, validators) branch
on runtime shape with type patterns:

```xsh
{{.spec.json_scalar_match.source}}
```

Path helpers address nested values with segment lists of `Str` keys and
non-negative `Int` indices; `[]` is the root. `json.get(value, path)` returns a
`Result`, and `json.get(value, path, fallback)` returns the fallback when the
path is missing. `json.set` updates or inserts at an existing parent, and
`json.remove` fails when the target is absent. Path errors use `json-path`.

Treat `Any` as a short-lived boundary value. Use `.require(T)?` when the
program knows the shape, and keep dynamic matching inside small helpers.


### Structured text codecs

`codec.decode(format, text)` and `codec.encode(format, value)` return
`Result[Any, CodecError]` and `Result[Str, CodecError]`. `codec.decode_bytes`
and `codec.encode_bytes` accept bytes only after strict UTF-8 validation and
emit UTF-8 bytes. Identifiers are fixed and case-sensitive: `json`, `yaml`,
`toml`, `ini`, `csv`, `tsv`. Other identifiers fail with
`CodecError.UnsupportedFormat`.
No filename detection or aliases apply. `codec.formats()` returns capabilities
in that order. `yaml` and `toml` expose thin decode/encode/read/write entries.

TOML calendar values decode to normalized strings: a date retains its civil
date, a local time or date-time has no inferred offset, and an offset
date-time retains its explicit offset. Encoding a string without a source
emits a quoted TOML string; it does not infer a calendar type.

`codec.encode("toml", value, source: original)` and
`toml.encode(value, source: original)` edit the supplied TOML text. Unchanged
documents are returned verbatim; edits preserve the order, spelling and
trivia (comments and whitespace) of retained entries where possible. Replaced
structures or removed entries may lose their trivia. Arrays are matched by
position. Formatting is not part of the decoded `Any` value, so encoding
without a source produces fresh text. Non-TOML formats reject a source.

`toml.declared_keys(text, path: [])` returns `Result[List[Str], CodecError]`:
the immediate keys of the table at `path` (the root when empty) in the order
the document first defines them, which decoding into a key-ordered value
discards. It decodes the whole document with the limits, syntax,
duplicate-key and unsupported-value errors of `toml.decode`. A key created
implicitly by a deeper header or dotted key counts where it first appears, so
`[a.b]`, `[c]`, `[a.d]` gives `["a", "c"]` at the root and `["b", "d"]` at
`["a"]`. A missing component, or one naming a non-table value or an array of
tables, fails with `CodecError.Schema` whose `value_path` joins the components
up to the failing one with `.`.

`codec.read(format, path)` returns a normal result containing host or codec
errors. Codec failures carry the input path. `codec.write(format, path, value,
overwrite: false)` encodes completely before opening its destination. The
default atomically creates a new file and refuses existing leaf paths,
including symlinks. `overwrite: true` uses normal host replacement writes;
parent symlinks follow host path resolution. Encoding failure leaves an existing
file unchanged; a later host write failure may leave partial output. These
operations do not promise crash durability. Existing JSON write behavior and
INI's default `overwrite: true` remain unchanged.

All formats enforce the JSON input, scalar, nesting, container, event and output
bounds above, including native byte scalars. Encoders additionally bound total
raw scalar payload to 128 MiB before buffered serialization. Values that cannot
be represented faithfully fail instead of being stringified or omitted.

YAML uses version 1.2 scalar resolution, including explicit 1.2 directives;
1.1 directives fail. Quoted values remain strings. Native binary scalars become
Bytes. Custom tags, timestamps and non-string keys fail. Aliases may expand at
most 10,000 events and 128 MiB of scalar/key bytes. Disjoint merge keys work;
conflicting merged or explicit keys fail as duplicates. Single decode rejects
additional documents.

TOML preserves arrays of tables and finite floats. Datetime values have no XSH
representation and fail. Null fields and native Bytes fail during encoding
rather than disappearing. INI preserves key and section case; global keys and
one level of sections contain strings. Whole quoted values are unquoted;
whitespace-delimited inline comments and continuations use Deser's common
dialect. Repeated sections merge only when keys are disjoint. Untyped fields
remain strings. Nested sections and non-string output fields fail.

`codec.decode_as(format, text, T)` and `codec.read_as(format, path, T)` return
`Result[T]`. The mandatory third operand uses schema type syntax; it is not a
runtime value and is never inferred from an assignment or adjacent require.
The two value operands retain declared order and evaluate left to right.
Matching labels in that order are allowed; reordered, duplicate or spread
arguments and runtime third operands fail checking.
Only CSV, TSV and INI support this lexical boundary. Other formats and unknown identifiers fail with
`CodecError.UnsupportedFormat`.
Plain decoding and ordinary `.require(T)` remain strict.

Typed lexical Str, Any and extra fields retain exact text. Int accepts signed
decimal within i64; UInt also requires a nonnegative value. Bool accepts exactly
`true` or `false`. Float accepts finite decimal/exponent text with f64 rounding.
There is no whitespace trimming, radix, underscore, truthiness or date inference
at this boundary. Empty fields become null only for optional targets. A union
that admits Str preserves its string; otherwise exactly one distinct primitive
interpretation must satisfy admission. Ambiguity and schema failures return
`CodecError.Schema` with value_path. Existing schema admission owns missing
fields, refinements, wire enums and nested shapes, preserves extra fields, and
runs after the direct lexical sink. File codec failures also retain input_path.
CSV cell strings are not parsed as nested container encodings.

`csv.decode(text, headers: true, delimiter: ",")` returns row records; setting
headers false returns row lists. Headers are unique and row widths equal.
`csv.encode(value, headers: true, delimiter: ",", columns: null,
escape_formulas: false)` accepts explicit column order for record rows.
Headerless output omits the header while retaining that order. Decode rejects
columns. Delimiters are one ASCII byte excluding NUL, newline and quote.
`csv.read` and `csv.write` expose the same options at the filesystem boundary;
write defaults overwrite to false and encodes before touching its destination.
Generic CSV/TSV operations use fixed presets without an options bag.

`codec.decode_all(format, text)` and `codec.decode_all_bytes(format, bytes)`
return `Result[Stream[Result[Any, CodecError]], CodecError]`.
`codec.read_all(format, path)` returns the same owned stream through the ordinary
file-error union and declares filesystem effects. Supported sequences are JSON
Lines, YAML documents and CSV/TSV records.
TOML and INI reject sequence operations. The byte operation validates text
frames as UTF-8. Stream construction consumes no item. Memory input remains owned for the
stream lifetime; file input has one reader owner. Exhaustion, terminal error,
cancellation and early drop release that reader. File-opening failures return
from read_all; later host read failures propagate at the pulling site with
their host facets. Codec errors retain the original input Path, including
format and option failures discovered before opening a file.

Each pull yields one Ok(value) or Err(CodecError). Blank JSON Lines are skipped.
A failed framed JSON line or CSV data record may be followed by another item.
Header/framing failures, all limit failures, and YAML/binary failures terminate
after one error. The value_path field identifies the one-based sequence item as
`[n]`; available global source coordinates are preserved. Pulls provide backpressure; there is no
worker thread or producer queue.

Sequence input is limited cumulatively to 256 MiB and 1,000,000 items, with the
existing per-value bounds. Supplied memory input is still limited to 64 MiB.
YAML alias replay is limited to 10,000 events across the whole sequence.
Each framed value is at most 64 MiB; a fixed, bounded delimiter lookahead is
separate from that value limit. Parser storage is bounded before growth from
declared lengths or incomplete frames.

Decoded sequence output has a 128 MiB logical-payload allowance. Null costs one
byte; Bool costs two; numeric scalars cost nine. Str, Bytes and Path cost nine
plus their byte length. Containers cost nine plus their keys and children;
Result envelopes cost one plus their payload. CodecError charges its family,
variant, kind, message, payload record and facets. This is a deterministic
logical bound, not a heap-size claim. One bounded terminal Limit item is reserved
inside the allowance; ordinary values and recoverable errors share the remainder.
An item that cannot fit is discarded, the reader closes, and that final error is
emitted once. YAML alias replay consumes the same output allowance.

`codec.encode_all(format, values)` and `codec.encode_all_bytes(format, values)`
encode an explicit List[Any] as a sequence and return Str or Bytes. The text
operation rejects binary formats. They never resume a Stream or execute script
callbacks. CSV/TSV retain one header order and require the same record keys in
every row. Per-value limits apply independently, with a cumulative maximum of
1,000,000 values and 128 MiB of encoded output. Failure returns an error without
publishing a partial result.

## 15. Standard Modules

Standard modules are always in scope. Operations on a value are methods on its
type; modules hold factories and operations with no natural receiver. The
generated [standard-library index](reference/stdlib.md) lists the modules and
signatures. Query `xsht api module:NAME`, `xsht api method:Type.name`, or
`xsht api search:TERMS` for full contracts and examples.


### SQLite

`sqlite.open(path, mode:, busy_timeout:)` opens a file at a `Path` resolved in
the current working-directory scope. `.Create` is the default mode.
`.ReadWrite` requires an existing database. `.ReadOnly` opens the existing
database read-only and does not create it. `sqlite.memory(busy_timeout:)` opens
a private in-memory database. The default busy timeout is 5 seconds. A Duration
from zero through 2,147,483,647 milliseconds may override it. Busy timeout
bounds lock waiting. Cancellation and `within` deadlines govern computation.
Foreign keys are enabled for every connection. The module does not change the
journal or synchronization mode and does not load extensions.

`SqliteDb.execute(sql, params)` and `SqliteDb.query(sql, params)` prepare exactly
one statement. Whitespace and comments may follow it. `execute` requires no
result columns and checks that before running the statement. It returns the
SQLite connection's most recent completed INSERT, UPDATE, or DELETE change
count. Other statements leave that count unchanged. `query` requires result
columns, runs the statement to completion, and returns
`{columns: List[Str], rows: List[List[SqlCell]]}`. Column and row order are
preserved, as are duplicate column names and columns in an empty result.
Every row has one cell per column. Results are limited to 1,000,000 cells and
16 MiB of column names, text and blob bytes. Exceeding either limit fails.

Parameters default to an empty list. `?` and `?NNN` bind by position. SQLite
counts parameters through the highest index, including gaps. Repeated numbered
parameters share one binding. Named parameters and incorrect counts fail.
`null`, `Int`, finite `Float`, `Str`, and `Bytes` bind as SQLite NULL, INTEGER,
REAL, TEXT, and BLOB. `Bool` binds as INTEGER 0 or 1. Query results return
INTEGER as `Int`. TEXT must be UTF-8. Empty text, empty blobs, embedded NULs,
and null remain distinct. Unsupported values and non-finite floats fail.

`begin(mode:)` defaults to `.Deferred` and also accepts `.Immediate` or
`.Exclusive`. `commit()` and `rollback()` end the transaction when SQLite
accepts them. `in_transaction()` reads SQLite's current state. A failed
statement does not necessarily abort a transaction. Closing a database rolls
back unfinished work, and `with` releases its database on every exit. Cleanup
never commits. Use an explicit transaction when a group of statements must be
atomic: an adapter error does not undo earlier SQL effects.

Operations return `SqliteError` with an operation and message. Engine errors
carry SQLite primary and extended numeric codes where available. Errors raised
by the adapter have null codes. Categories include invalid arguments, closed or
foreign handles, busy or locked databases, constraints, open or read-only
failures, invalid data, cancellation, result limits, and engine failures.
A handle belongs to its evaluator and cannot be used by another worker.
External commands may run while a database is open. A child created for a
command does not use or close the inherited connection before exec or exit.
SQLite may create journal or shared-memory files beside a file database.
Typed paths and effects do not provide an operating-system sandbox.

Contracts worth knowing without consulting the reference:

- `random.bytes(count)` requires the `env` effect and returns `count` non-cryptographic pseudorandom bytes. Not suitable for keys, tokens or other secrets. A negative count returns an error; zero returns empty bytes.

- `archive.list`, `archive.extract` and `archive.create` take a `format:`
  (`.Tar`, `.Zip`, `.Cpio`) and a `compression:` (`.Auto`, `.Plain`, `.Gzip`,
  `.Bzip2`, `.Xz`, `.Lzma`, `.Zstd`), both built-in enums (4.8). `.Auto`
  detects the compression from the first bytes when reading and from the
  destination suffix when writing. A source is a `Path`, a `Bytes` value or a
  `Stream[Bytes]`; TAR and CPIO read sequentially, and ZIP needs random access,
  so a stream is `ArchiveError.NeedsSeek`. A source stream is read as the
  archive is processed (a script-produced stream through a bounded hand-off to
  the archive reader). `list` yields records whose unknown fields are `null`,
  never zero, and checks the archive structure and compression trailer only
  when it is consumed to the end. `extract` writes into a private staging
  directory beneath a retained root, never follows a symbolic link, and
  publishes only after the archive and its compression read to their ends: a
  new destination appears whole, an existing one receives no-replace renames.
  Its parameters `collision`, `links`, `special`, `modes` and `ownership` default
  to the safe untrusted policy: refuse existing names, links that stay inside the
  destination, no devices or FIFOs, permission bits only, no ownership. A shared
  budget (`max_output`, `max_entry`, `max_entries`, with fixed metadata and
  decoder-workspace limits) bounds every layer. XZ checks its estimated decoder
  workspace for every block and concatenated member, including filter state and
  the decoder's 32 KiB base allowance. The 64 KiB input buffer is additional;
  this is not a limit on all allocator use. Exceeding the workspace limit reports
  `ArchiveError.Limit` while reading; allocation and source I/O failures remain
  I/O errors. An integrity check the decoder cannot verify is rejected.
  Publication is atomic per entry,
  not durable. Checksums are integrity checks, not authenticity. `create` writes
  tar or cpio through one compression lifecycle to a temporary file published
  with a no-replace rename, and `compress`, `decompress` and `decompress_bytes`
  do the same for single files. `create` records every symbolic link with mode
  `0777`, so an archive does not depend on the host's symlink permissions.
- `linux.mount(source, target)` accepts the kernel source operand as `Bytes` so
  symbolic sources and filesystem paths keep their exact bytes; `target` is a
  `Path` resolved through the host filesystem boundary. `linux.modinfo` treats a
  `Str` only as a module name and reads a file only when given a `Path`. For a
  Path whose filename is not UTF-8, `name` uses the reversible byte-quoted
  representation and `filename` retains the original Path bytes.
- `applet.su_session` takes an optional shell `Path`. `null` keeps the selected
  account's existing passwd-shell policy; `command` remains `Str` text passed
  to that executable with `-c`.
- `crypto.ed25519_verify(message, public_key, signature)` verifies a detached
  PureEd25519 signature under RFC 8032. It passes the exact `Bytes` message to
  the verifier without UTF-8 decoding or prehashing. Public keys must be 32
  bytes and signatures 64 bytes. A valid-length invalid signature returns
  `Ok(false)`; malformed lengths, invalid public-key encodings, and provider
  failures return structured `Err` values with kinds
  `crypto-ed25519-public-key-length`,
  `crypto-ed25519-signature-length`, `crypto-ed25519-public-key`, or
  `crypto-ed25519-provider`. A missing CPU feature returns
  `crypto-ed25519-hardware` with the feature named in the message. Small-order
  public keys are accepted, as in OpenSSH; callers taking untrusted keys must
  check them. The operation is pure and has no filesystem or
  network effects.
- `net.pool` `idle_timeout` and every HTTP request timeout (`timeout`,
  `dns_timeout`, `connect_timeout`, `tls_timeout`, `headers_timeout`, and
  `body_idle_timeout`) must be positive.
- HTTP requests from the `net` module send `User-Agent: xsh/<version>` by
  default. A supplied `User-Agent` header replaces the default regardless of
  the header name's case.
- `net.request`, `net.download` and `net.upload` follow up to `redirects`
  redirects (default 3). `redirect_limit: "return"` makes a redirect they will
  not follow the result instead of a `NetError.Redirect` failure, so a caller
  can read its `Location` and follow it itself; the default `"error"` is
  unchanged. A followed 301 or 302 answer to POST, and a 303 answer to any
  method but GET and HEAD, is repeated as GET without a body, as curl does;
  307 and 308 repeat the method and body. `Authorization`, `Cookie` and an
  explicit `Host` header are dropped when a redirect leaves the origin. A
  response's `url` is the URL the request was submitted with, `effective_url`
  the URL it came from after redirects, and `redirect_count` how many were
  followed.
- `fail_status: true` fails a final response whose status is outside 2xx
  with `NetError.Status` before its body is read, so `max_body_bytes` cannot
  replace the status error with a body-limit failure.
- A response body larger than `max_body_bytes` (default 10 MiB) fails with
  `NetError.Other` unless the request sets `truncate_body: true`. `net.request`,
  `net.request_many` and `net.start` take that option: the body is cut at the
  limit, the connection is closed instead of read to its end, and the response
  keeps its status and headers and has `truncated: true`. `truncated` is false
  on every other response; a body of exactly `max_body_bytes` bytes is not
  truncated. `net.download` and `net.upload` do not take `truncate_body`.
- `net.validate_root_bundle(pem)` validates a nonempty PEM certificate bundle
  without reading files, making connections, or changing trust. Every certificate
  must decode and be accepted by the TLS root store. Empty input, raw DER,
  malformed certificates, nested or unknown PEM markers, and other PEM section
  types fail with `NetError.TrustStore`. UTF-8 explanatory text without control
  characters is allowed outside PEM sections, including CA names and title
  separators in curl bundles. Every certificate section is validated. Validation
  does not establish certificate dates, revocation status,
  hostname validity, or trustworthiness.
- HTTPS clients read the optional administrator policy at
  `/etc/laputa/trust-policy`. A blocked SHA-256 SPKI digest rejects every supplied
  peer certificate with that key, including unused intermediates and alternate
  cross-signed certificates. Custom CA bundles cannot override a block. With an
  installed policy, `tls_verify: false` is rejected because an unverified peer can
  omit its issuer and hide that issuer's key. General XSH use without a policy
  retains the verification-disable option. Verified TLS retains hostname and
  handshake-signature checks.
  The file uses UTF-8 with LF line endings and a final LF:

  ```text
  laputa-trust-policy-v1
  generation 1
  blocked-spki-sha256 <64 lowercase hexadecimal digits>
  ```

  `generation` is a positive canonical decimal `u64`. Zero blocked-key lines are
  valid. Duplicate hashes, unknown lines, CRLF, and files larger than 1 MiB fail.
  Laputa authenticates policy before atomically publishing this root-administered
  file. XSH does not authenticate signatures or enforce monotonic generations.
  A truly absent path allows general XSH use. An installed dangling symlink fails.
  Laputa installations must provide the policy.
- On Linux, `SSL_CERT_FILE` selects the authoritative bundle. Otherwise XSH selects
  the first existing canonical bundle. XSH never scans implicit certificate
  directories. Explicit `SSL_CERT_DIR` directories add roots from regular files,
  following symlinks. Unreadable or malformed selected bundles and configured
  extra roots fail closed. Blocked
  anchors are excluded even when the peer omits them from its chain.
- Custom CA bundles are read when the client is created. The first HTTPS request
  snapshots the policy and system root bytes. Before each later admission to the
  HTTP transport, including redirects and pooled connections, XSH compares the
  current files with that snapshot. An observed change, removal, or malformed
  replacement permanently rejects further HTTPS requests from that client.
  Recreate the pool with `net.close_pool`, `net.close_all_pools`, or `net.pool`,
  or restart the process to load new trust. Operations already admitted to the
  transport may finish, including internal queues, retries, TLS resumption, and
  response streams. Operations submitted but not yet admitted must pass the
  current snapshot check. Immediate cutover requires draining or restarting the
  workload. File publication alone cannot cancel admitted operations. Plain HTTP
  does not load TLS policy or roots.
- macOS uses the native platform verifier unless a CA bundle is selected.
  Supplied peer certificates still follow the SPKI policy. Native platform anchors
  omitted by the peer remain under macOS policy because the platform verifier
  does not expose its selected anchor. Explicit bundles follow XSH anchor blocks.
- Standard API failures are structured errors located at the call site.
- `fs.scan(path, exclude: [], one_file_system: true)` streams one record per
  directory entry and a closing `done` record per scanned directory. Each
  record carries the entry's allocated and apparent sizes, modification
  seconds, link count, kind, state, read error, and full path; a directory's
  `done` record reports whether an exact root-relative exclusion or a read
  failure made it incomplete. A directory iteration failure retains the entries
  read successfully. That directory and its ancestors report their first
  recorded read error. Mount boundaries and repeated directory
  identities are excluded rather than entered, and symbolic links are never
  followed. Record order is children before their directory's `done` record.
- `fs.walk`, `fs.files`, and `fs.dirs` skip hidden entries and honor
  `.gitignore` by default (`hidden: true`, `gitignore: false` change that).
  With `stat: false`, metadata fields are unavailable and reading one fails
  with `metadata-unavailable` instead of returning a placeholder.
- `root.glob(pattern)` expands a relative pattern below `root` and returns
  `Result[List[Path]]`: each match is `root` joined with the components that
  matched, in byte order, without duplicates. `root.rglob(pattern)` is
  `root.glob("**/" + pattern)`, a match at any depth. Both use the matcher of
  `g"..."`: `*`, `?`, and `[...]` match inside one component and never match
  a leading `.` unless the pattern component starts with one; `**` as a whole
  component matches any depth of directories, hidden ones included, and does
  not follow a symbolic link to a directory. So `p"src".glob("*.xsh")` is
  `g"src/*.xsh"`, with two differences: the receiver is never read as a
  pattern, and the pattern is an ordinary `Str` computed at run time. A root
  that is missing or is not a directory matches nothing. An empty pattern, an
  absolute pattern, and a directory that cannot be read are errors.
  `fs.walk`, `fs.files`, and `fs.dirs` answer a different question: they
  stream `FsEntry` records lazily in traversal order and skip hidden and
  git-ignored entries by default, while a glob is eager, sorted, returns paths
  alone, and never reads `.gitignore`.

```xsh
{{.spec.path_glob.source}}
```

- An operation on one path is a `Path` method: `out.write(text)`. The `fs`
  functions that took the path first and did the same were removed: `chmod`,
  `copy`, `executable` (of a path), `exists`, `metadata`, `mkdir`,
  `read_text`, `remove`, `rename`, `write`, and `write_atomic`, with their
  command forms. A call of one is `check.removed-fs-function`, which names
  the method. Where the first argument is statically a `Path` or is a string
  literal, the diagnostic carries the rewrite, which `xsht lint --fix`
  applies: that argument moves in front of the call and the rest stays as
  written, so operands are still evaluated left to right, and the destination
  of `copy` and `rename` gets its label `to:`. Text that is not a literal is
  converted first (`Path(text)`), and a command form, a comment beside the
  path, or a literal with no `p"..."` spelling is rewritten by hand.
  `fs.executable(mode)` tests a mode and stays. `fs` keeps what has no single
  path to be a method of: the working directory and roots, traversal, locks,
  mounts, temporary files, and installs.
- `p.remove()` leaves the path gone. It removes a file, a symlink (itself,
  never its target), or a directory with everything below it, and it succeeds
  when nothing is there: `missing_ok` defaults to `true`, in the method, the
  function, and the command spelling. `p.remove(missing_ok: false)` makes a
  missing path an error, for a caller that reads absence as a sign that
  something else went wrong. `lint.redundant-default` removes a written
  `missing_ok: true`. `p.remove_dir()` removes one empty directory and fails
  on a missing path.
- `Path.is_dir()`, `Path.is_file()`, and `Path.is_symlink()` each return
  `Result[Bool]` and ask what the path itself is:

  ```xsh
  {{.spec.path_kind.source}}
  ```

  `p.is_dir()` is exactly `p.metadata()?.kind == "dir"`, and likewise for
  `"file"` and `"symlink"`, without building the entry. None of them follows
  a symbolic link in the last component: for a link `is_symlink` is `true`
  and the other two are `false`, whatever the link names. A path that does
  not exist is an error (`fs-metadata`), as it is for `metadata`, not
  `false`; ask `exists()` first where absence is expected. Every other kind
  of entry (a socket, a device) is `false` for all three.
  `lint.prefer-path-kind` rewrites the comparison, and `!=` to the negated
  call.
- `Path.exists(follow_symlinks: Bool = true)` returns `Result[Bool]` and
  follows a symbolic link, like `test -e`: a link to a missing path does not
  exist, so `exists()` is `false` for a dangling link and for a link loop, and
  `true` for a link to an existing path. A missing path is `false`, not an
  error; a failure of the lookup itself (permission denied on a parent) is an
  error. `exists(follow_symlinks: false)` asks about the entry itself, like
  `test -e` on the link's own `lstat`: it is `true` for any link, dangling or
  looping, and `false` only where nothing is at the path; the error rule is
  the same. The three kind predicates above are the other half: they never
  follow the last component, and `Path.executable()` does not follow it
  either (a link is not executable whatever it names, and a missing path is an
  `fs-executable` error). `fs.stat(p, follow_symlinks: false)` and
  `p.metadata()` also answer for the entry itself, but fail with `NotFound`
  where nothing is at `p`, and give kind `"symlink"` for a dangling link.
  `FsRoot.exists(path, follow_symlinks: Bool = true)` follows links too, but
  only inside its root: a link with a relative target that stays below the
  root is followed (a dangling one is `false`), while a link with an absolute
  target, even one that names a place inside the root, or one that leaves the
  root, is an error, and so is a link loop; a missing path is `false`. A
  refused link is an error, not `false`, because the answer is not known.
  `exists(path, follow_symlinks: false)` asks about the entry itself and never
  follows its last component: it is `true` for any link, whatever its target,
  and `false` only where nothing is at the path; a lookup failure is an error.
- `Path.write(data, mode: M)` writes a file whose permission bits are
  exactly `M` (`0` through `0o7777`), as `chmod` would set them, before any
  of the data is in it:

  ```xsh
  {{.spec.write_mode.source}}
  ```

  A new file is created with `M` narrowed by the process umask and then set to
  `M`, so it is never open to anyone `M` excludes. An existing file is not
  replaced: its bits are set to `M` first, then it is truncated and written,
  so a process that already has it open keeps that access, and a failure to
  set the bits (`fs-chmod`) leaves its contents alone. A mode out of range
  fails with `fs-chmod` before the file is opened. Without `mode` a new file
  gets `0o666` narrowed by the umask and an existing file keeps its bits.
  `lint.prefer-write-mode` merges a `write` that is directly followed by a
  `chmod` of the same path.
- `Path.write_lines(lines)` writes each element of a `List[Str]` followed by
  `\n`, so every line is terminated and an empty list writes an empty file.
  Creating, replacing, the file mode, and failures are those of `Path.write`.
  It is not `p.write(lines.join("\n") + "\n")`, which writes one newline for
  an empty list.
- `Path.read_lines()` is its partner and is exactly `p.read_text()?.lines()`:
  it reads the whole file, fails as `read_text` fails (including on bytes that
  are not UTF-8), and returns a `List[Str]` without line terminators. It is
  eager, so every failure happens at the call; `Path.lines()` is the lazy
  stream for a file read once, line by line. `read_lines` returns what
  `write_lines` wrote when no element contains `\n` or ends with `\r`.
- File-utility primitives in `fs` report the kernel's view and never emulate
  it. `fs.stat` returns every `lstat` field (`follow_symlinks: true` gives
  `stat`): full file kind (`fifo`, `socket`, `block`, `char`), `nlink`, `dev`,
  `ino`, `rdev`, and nanosecond `atime_ns`/`mtime_ns`/`ctime_ns`; two paths are
  one file when `dev` and `ino` match. A relative path is passed to the kernel
  as written while the evaluator's directory is the process directory (one
  `lstat` or `stat` of the operand); inside a `cd` scope it is anchored at the
  scope's directory. `fs.set_owner`, `fs.set_times` (explicit
  nanoseconds, whole seconds with a nanosecond part for instants outside the
  signed nanosecond range, kernel "now", or unchanged per field), and
  `fs.link` take `follow_symlinks`, and so does the method `PATH.chmod(mode,
  follow_symlinks: B)`, which follows a final symlink by default.
  `follow_symlinks: false` changes the path itself: on anything but a symlink
  that is the same change, and on a symlink it changes the link's own mode
  where the platform has one. macOS applies the process umask to symlink mode
  bits at creation; Linux symlinks report mode `0777`. Linux cannot change a
  symlink's mode, so there
  the no-follow `chmod` of a symlink fails with `fs-chmod` and errno
  `EOPNOTSUPP`, and the link's target is left alone. Hard-link attempts retain
  host errno: for a directory source and an existing destination, Linux reports
  `EEXIST` while macOS reports `EPERM`. `fs.mknod`
  creates FIFOs, sockets, and device nodes under the umask (`fs.umask()`).
  `fs.copy_file` creates the destination with the source's permission bits
  (or `mode`), copies by `FICLONE`, `copy_file_range`, or read and write
  (`reflink: "auto"|"always"|"never"`, default `never`), and preserves holes
  (`sparse: "auto"|"always"|"never"`, default `auto`; `always` also turns
  zero blocks into holes); physical allocation around holes remains dependent
  on the filesystem. It sets no other metadata, and `overwrite: false`
  is `O_EXCL`. `fs.rename_noreplace` is `RENAME_NOREPLACE`; it never falls
  back to a racy check on a filesystem that lacks it. A facility the host
  or filesystem lacks fails with its errno (`failure.errno`), so callers
  test for `EOPNOTSUPP`, `EXDEV`, or `EEXIST` rather than parse messages.
- `Path.read_bytes()` reads through EOF even when the reported file size is
  zero, as for procfs and FIFOs. Size is an allocation hint, not proof of EOF.
  `Path.read_prefix(count)` opens the path as `read_bytes` does and returns at
  most `count` bytes, fewer at end of file, without reading past `count`; a
  negative `count` fails with kind `fs-read`.
  `fs.copy_file` also streams virtual files, FIFOs, and devices with bounded
  buffers. Virtual regular sources attempt kernel copying before streaming,
  except with `sparse: "always"`; their reported size never bounds the copy.
  A FIFO or device destination receives all bytes under every sparse
  policy, keeps its file type, and reports zero hole bytes; `reflink: "always"`
  still asks the kernel to clone, so it fails there with the kernel's errno
  (`EINVAL` for a device destination, `EXDEV` across mounts) and never copies
  by another method. Equal source/destination identities are refused before any
  truncation. `force: true` retries only a failed destination open, after the
  source is pinned, and never overrides `overwrite: false`. The result retains
  a failed automatic clone attempt as `reflink_error` and the first failed
  kernel copy attempt as `offload_error`, with their actual host errno. Both
  are nullable `Error` values; mechanisms with no failed attempt report null.
  On macOS, automatic cloning and `copy_file_range` offloading are not
  attempted, so these error fields are null. With default options, `cp --debug`
  reports those two mechanisms as `unknown`.
- `fs.xattr_list/get/set/remove` use raw `Bytes` values on Linux and macOS;
  attribute names must be UTF-8. Following the final symlink is explicit and
  defaults to true. Set modes distinguish upsert, create-only, and
  replace-only; missing attributes retain the host errno. The APIs do not
  interpret ACL, capability, or security-label payloads.
- `fs.access` observes effective credentials, including ACL and group rules.
  Permission denials are false; other failures remain errors. This is a
  point-in-time observation, not an authorization token for a later operation.
  `fs.sync_path` distinguishes file synchronization, Linux data-only
  synchronization, and Linux filesystem synchronization; unsupported modes
  fail. `fs.rename_exchange` swaps two entries atomically with no temporary-name
  fallback. `fs.path_limits` reports host limits, including the NUL byte in
  `path_max`, and fails when the host leaves a limit undefined.
  `fs.statvfs` reports host filesystem counters, which can change between
  calls as files and blocks are allocated or released.
- Calendar conversion returns signed epoch nanoseconds, so dates outside that
  integer range fail. Local conversion follows the process's timezone; UTC is
  explicit. `time.from_calendar` rejects invalid civil dates and missing DST
  hours by default. Explicit normalization delegates host calendar resolution
  to libc. `time.to_calendar` reports civil fields, the UTC offset, and
  nanoseconds without parsing formatted text. Formatting bounds directive
  widths and total output to 64 KiB. Human and relative date grammar belongs
  to the XSH `lib.date_parse` module used by `date` and `touch`; it can take an
  explicit baseline and does not have a whole-parser native API.
  Relative calendar normalization follows libc for missing DST hours; `date`
  uses the host clock resolution for the default width of `%-N`.
- Three clocks never mix. `time.now()` is wall-clock epoch milliseconds and may
  step in either direction; use it for display and calendar decisions only.
  `time.monotonic()` is nanoseconds from a process-local origin; use it for
  elapsed time and timeouts inside one process, never persisted. `time.boottime()`
  is nanoseconds since the host booted, shared by every process on that boot
  and counting through suspend (Linux `CLOCK_BOOTTIME`; macOS
  `CLOCK_MONOTONIC`; other hosts fail). Use it for deadlines that are compared
  across processes, or across a process restart within one boot, and store the boot identity with it
  because a reboot restarts the origin.
- `FsRoot` methods and `fs.root_install_file` resolve paths beneath open
  directory handles. Their rooted path parameters take `RelPath` (4.13), which
  excludes absolute paths and `..` that climbs above the starting point. A
  function that passes a path to a rooted operation should declare it
  `RelPath`. Filesystem resolution checks the actual path and rejects symlink
  escapes. `FsRoot.symlink` keeps its
  `target` as `Path` because it records link contents; only its `path` is
  resolved beneath the root. `fs.root_install_file` takes `RelPath` source and
  destination names beneath its respective roots. `FsRoot.children` returns
  `RelPath` child paths, each the listed path joined with the entry name (a bare
  name when listing `.`) so it can be passed back to rooted operations, sorted by raw bytes by default; `ordered: false`
  preserves filesystem enumeration order, including partial results. `max_entries` defaults to
  65536 and accepts 0 through 65536; truncated results retain a prefix in
  the selected order and report `enumeration_succeeded: false`.
  `FsRoot.read_regular(path, max_bytes)` opens the path beneath the root with
  every symbolic link refused and without waiting for a peer, then decides on
  the opened object rather than a prior `lstat`: an entry that is not a regular
  file fails with kind `not-regular-file` (so a FIFO or device can neither
  block nor stream), and a file longer than `max_bytes` fails with kind
  `oversize` after reading at most one byte past the limit. Success returns
  `FsRootRegularRead` with `data` and the `kind`, `mode`, `size`, `uid`, `gid`,
  `nlink`, `dev` and `ino` of that same descriptor, so two calls can tell that
  the path was replaced between them. `max_bytes` defaults to 1 MiB and accepts
  0 through 16 MiB. Host failures keep kind `fs-root-read-regular` and the
  kernel's errno; they include a refused symbolic link (`ELOOP`) and an entry
  the kernel will not open, such as a socket. Unlike `read_result`,
  `read_regular` never reports a bounded prefix: an oversized file is a
  failure, not a truncated success.
  `FsRoot.read_chunks(path)` returns a `Stream[Bytes]` over one regular file.
  The path resolves beneath the root as for `read_bytes`, and is opened
  without waiting for a peer; an opened entry that is not a regular file fails
  with kind `not-regular-file` before any chunk exists. Each pull reads at most
  64 KiB from that same descriptor, so memory does not follow file length. A
  read failure fails the pull with kind `fs-root-read` and the kernel's errno.
- `hash.digest_stream(chunks, algorithm, length:)` hashes every `Bytes` item
  of a stream in order, with the algorithms and lengths of `hash.digest_file`.
  It returns a `Digest` only after the stream reports its end. A failed pull,
  including a producer's own failure, is returned as the `Err` with its kind
  and errno, so no digest exists for incomplete input; an invalid algorithm
  or length is returned before any pull. On every error the stream is closed
  undrained, which runs its producer's defers. Hashing a confined file
  without materializing it is
  `hash.digest_stream(root.read_chunks(rel)?, "sha256")`, and a `stream`
  producer that yields headers and delegates `yield @root.read_chunks(rel)?`
  hashes headers and file bodies as one input without a scratch copy.
  `FsRoot.rename(from:, to:, replace:)` renames beneath one root and refuses an
  existing destination unless `replace: true`; `FsRoot.fsync(path)` flushes a
  regular file or directory and refuses a symlink or special file;
  `FsRoot.syncfs()` flushes the whole filesystem holding the root (Linux only,
  ENOTSUP elsewhere). Both fail
  when any parent component is a symlink. Publication by `rename`,
  `write_atomic` or `fs.root_install_file` is atomic for readers and never
  durable on its own: fsync the file and its parent directory.
  `fs.fsync`, `FsRoot.fsync` and both `write_atomic` forms take
  `durability: fs.Durability`, which defaults to `.Full`: the data is on
  stable storage, with the drive's cache flushed, when the call returns
  (`F_FULLFSYNC` on macOS). `.Barrier` only orders the data before every
  write issued after the call, so a crash or power loss never keeps a later
  write without it, and the drive may still hold it in its cache
  (`F_BARRIERFSYNC` on macOS); that is enough for a journal that needs write
  order. Linux issues `fsync` for both, which is as strong as `.Full`. A
  filesystem that refuses the request fails with its errno; neither falls back
  to a weaker call. `write_atomic` synchronizes the new file before its rename
  and `FsRoot.write_atomic` the directory after it, both at the chosen
  durability; `Path.write_atomic` leaves the directory to `fs.fsync`.
  Every writer that stages a file beside its destination and publishes it by
  rename uses the one name that `fs.temp_sibling` (8.7) draws:
  `.NAME.RANDOM.tmp` in the destination's own directory, where `NAME` is the
  destination's final component and `RANDOM` is six ASCII letters and digits
  drawn anew for each write. `NAME` is shortened when the full name would
  not fit: the whole name is at most 255 bytes (the usual `NAME_MAX`; the
  directory's own limit is not asked for), so a `NAME` longer than 243 bytes
  is cut from its end, by bytes, which is exact on Unix, the only platform
  these writers build for. The writers are both `write_atomic` forms,
  `fs.install`, `fs.root_install_file` and its `_sha256` form, the
  `compression` module's output file, and the three module indexes that
  `linux.depmod` replaces (`NAME` is `modules.dep`, `modules.alias` or
  `modules.softdep`). The file is created exclusively, so a name that exists
  is drawn again. A write that is killed leaves its file under that name, and
  a cleanup that sweeps them matches that form for each destination `NAME`.
  `net.download` is the exception: with its default `atomic: true` it stages
  as `NAME.tmp.PID.COUNT` (no leading dot; `PID` is the process id and
  `COUNT` a per-process counter), created exclusively beside the destination,
  because the network crate cannot reach the shared naming. A cleanup of
  downloads matches that form separately.
  `fs.root_install_file`
  stages the destination and publishes it by rename, so a failed copy leaves
  the prior destination intact. `fs.root_install_file_sha256` takes the same
  arguments and returns the `Digest` of the bytes it copied, so the installed
  bytes can be checked against an expected digest without a second read.
  `FsRoot.mkdir(path, mode:, parents:)` creates directories the way
  `Path.mkdir` does. Without `mode` each new directory is created as `0o777`
  narrowed by the process umask (`fs.umask()`), so under umask `022` it is
  `0o755`, and no `chmod` follows, so on Linux a directory below a
  set-group-ID directory keeps the set-group-ID bit it inherits. With `mode`
  each directory the call creates is set to exactly that mode, as `chmod`
  would, whatever the umask, which clears an inherited set-group-ID bit;
  this differs from `Path.mkdir`, which has no `mode` here and leaves
  intermediate directories to the umask. Directories that already exist keep
  their bits. The directories `parents: true` creates for `FsRoot.symlink` and
  `fs.root_install_file` follow the no-`mode` rule.
  `FsRoot.tempdir(prefix: Str = default)` creates a private (mode 0700) uniquely
  named directory beneath the root and returns an owned `FsRoot` that removes it
  and its contents on close through the descriptor of the parent, so the parent
  tree may be moved first; `prefix` defaults to `.tmp-` and cannot contain a
  slash or NUL.
  `FsRoot.extract(source, dest, format, ...)` takes the arguments of
  `archive.extract` with a `RelPath` destination: staging, per-entry
  publication and rollback of created directories resolve beneath the root's
  descriptor, so replacing the root path or an ancestor after `open_root`
  cannot redirect a write. The destination and its ancestors may not be
  symlinks; a symlinked destination fails instead of being followed.
  `FsRoot.command(path, argv, ...)` returns `Result[Command]`: a command plan
  (11.9) whose executable is resolved beneath the root, refusing escapes, and
  opened when the plan is built. The child starts that open file with
  `execveat`, so replacing the path, an ancestor or the root path afterwards
  cannot change what runs. `argv` includes `argv[0]`, the other named
  arguments are those of `process.command_argv`, and the child's `argv[0]` is
  `path`. The path must name a readable executable regular file: a `#!`
  interpreter script fails with `interpreted-executable`, because the kernel
  would resolve its interpreter by host path, and any other entry fails with
  `not-executable`. `spawn`, `process.run`, `process.spawn` and `time.measure`
  start the plan; a consumer that would resolve the executable by pathname,
  such as `unix.exec`, fails with `rooted-executable-unsupported`. Only the
  executable is confined: the kernel still loads an ELF program interpreter
  by host path, and the program resolves its arguments, libraries and files
  as usual. Other hosts fail with `unsupported-platform`.
- Six methods take an argument whose label makes the call read as a
  sentence, so that two operands of one type cannot be swapped unnoticed:

  ```xsh
  {{.spec.argument_label.source}}
  ```

  They are `Path.copy(to:)`, `Path.rename(to:)`, `Path.hardlink(at:)`,
  `Path.symlink(to:)`, `Str.replace(from, with:)`, and
  `Regex.replace(text, with:)`. The receiver of `symlink` is the link and
  its argument is what the link names, stored as written; the receiver of
  `hardlink` is the file that exists and its argument is the new name. The
  label is a rule on the parameter in the registry (`xsht api` shows the
  parameter under that name), and it is required: the argument passed by
  position is rejected (`check.named-arg`).

  ```xsh
  {{.spec.argument_label_positional.source}}
  ```

  An unchecked `Any` receiver must be validated before any method call.
  `FsRoot.symlink(target:, path:)` requires both labels and evaluates the
  supplied operands in source order. `fs.symlink(target, link)` keeps its two positional operands;
  `lint.prefer-argument-label` rewrites it to `link.symlink(to: target)`.
  The method evaluates the link before the target, so the rewrite is offered
  only where the order cannot be observed: one operand is a literal, or both
  only read (a name, a field path, text that interpolates those). A function
  declared in XSH has no such rule: each of its parameters may be passed by
  position or by name, and `with` is a keyword, so it can label an argument
  of a standard method but cannot name a declared parameter.
- `fs.mounts()` and `linux.disk_usage()` without a path list every mount
  whose statistics the host gives the process. A mount that refuses them
  with a permission error (`EACCES`, `EPERM`) is left out, as `df` leaves it
  out, so an unprivileged listing does not fail on a mount it may not look
  into; any other failure fails the listing at that row. `fs.mount_for(path)`
  and `linux.disk_usage(path)` name one mount and fail with the host's error
  when it is refused.
- Archive extraction and `patch.apply` reject absolute paths, parent
  traversal, symlink escapes, and overwrites unless asked. Extraction and
  `patch.apply` open their destination root once and resolve every later
  create, rename and removal beneath that descriptor, so replacing the
  destination path or an ancestor with a symlink after the open cannot redirect
  a write; acquiring the root from a path is the one ambient step. Both stage
  each file and publish it by rename, which is atomic for readers and not
  durable. This is pathname confinement, not a process sandbox.
- Civil formatting uses the host calendar and locale through `time.format`;
  date input grammar is implemented in XSH.
- Regex syntax is the common Rust regex surface without Unicode property
  classes. Match offsets are byte offsets. `^` and `$` anchor to the start and
  end of the whole text, so `rx"(\d+)$"` does not match `"42\n"`: trim
  line-oriented input (`.trim()`) or use `(?m)` to anchor at line breaks.
- `linux` entries act on the host as soon as they are called, including
  destructive ones (`halt`, `reboot`, `mount`, `insmod`, link and address
  changes, `write_partition_table`). There is no environment gate or dry-run
  switch; the `process` effect is what makes these calls explicit. On other
  platforms entries fail with `linux-unsupported`, except the three IPC
  observation functions below, which fail with `unsupported-platform`. Native
  tests can install `test.linux_fake` (§17).
- `linux.posix_semaphore_value`, `linux.posix_message_queue_messages`, and
  `linux.system_v_semaphore_element` observe existing IPC objects. POSIX names
  are exact `Bytes`; embedded NUL bytes are rejected. These functions neither
  create IPC objects, receive queue messages, nor change semaphore values.
  The System V element record contains `value`, `waiting_for_increase`,
  `waiting_for_zero`, and `pid`. Its four fields come from separate `semctl`
  calls and do not form an atomic snapshot.
- The `linux` storage transport sends commands to a device descriptor
  (`unix.open_fd`) and returns what the device reported. `sg_io` and
  `sg_io_command` issue SCSI commands through `SG_IO` on SCSI generic, block,
  and bsg nodes; the result record carries `status`, `host_status`,
  `driver_status`, `sense`, `data` (only the bytes transferred), and `resid`,
  and a CHECK CONDITION is data, while a failing ioctl fails with
  `failure.errno`. `ata_identify` and the `ata_smart_*` helpers wrap ATA
  PASS-THROUGH (12 or 16 byte, `cdb_size`) and return raw 512-byte pages with
  the ATA status, error and LBA registers read from the status return
  descriptor; a device that sets ERR or DF is an error whose message holds
  the SCSI, host, and ATA status. `nvme_admin`, `nvme_namespace_id` and the
  `nvme_identify_*`, `nvme_log_page`, `nvme_get_feature` helpers drive
  `NVME_IOCTL_ADMIN_CMD` and `NVME_IOCTL_ID`; raw `nvme_admin` reports the
  controller status as data and the typed helpers fail on a nonzero status.
  Reading and mutating are separate names. `sg_io` accepts only SCSI
  operation codes known to leave the device unchanged and `nvme_admin` only
  Get Log Page, Identify and Get Features; ATA pass-through is reachable only
  through the `ata_*` helpers. `sg_io_command`, `nvme_admin_command`,
  `ata_smart_enable`, `ata_smart_disable`, `ata_smart_start_self_test`, and
  `nvme_set_feature` can change a device. `storage_candidates` lists SCSI
  disks, NVMe namespaces and NVMe controllers from sysfs without opening any
  node. Under `test.linux_fake` these functions never touch the descriptor:
  they answer from the `storage_fixture` file (§17) and fail with
  `linux-storage-fake` when no line matches or no fixture is set.
- `linux.run_in_namespaces` makes its namespace changes in a forked child and
  never in the caller: scripts run on a thread of a multithreaded process, and
  the kernel refuses a user namespace to such a process. The command is always
  that child (or, with `fork: true`, a second child of it, so the command is the
  first process of a pid namespace the child created or joined; the first
  child relays its exit status, or repeats a death by signal). `linux.namespaces`
  lists what processes the caller may inspect hold. The `linux` fake implements
  neither: both fail with `linux-fake-unsupported`.
- `linux.run_confined(command, read:, write:, tcp: false)` runs the command
  in a child the kernel confines; it is the one OS-enforced confinement
  profile and is Linux only. It requires Landlock ABI 6 or newer: an older
  kernel, Landlock disabled at boot, or a declared path that cannot be opened
  fails the call with `ProcessError.Spawn` before anything is spawned, and no
  weaker profile is substituted. `read` and `write` accept `Path` or `FsRoot`
  entries. Stored `List[Path]` and `List[FsRoot]` values remain accepted. Give
  mixed lists the explicit type `List[Union[Path, FsRoot]]`. A `Path` is opened
  when the policy is built; an `FsRoot` contributes
  its retained directory descriptor, so replacing its path or ancestors cannot
  retarget the policy. The ruleset holds that directory even after the handle
  closes. A symlink into an undeclared tree grants no access to its target.
  The ruleset is built in the caller; the
  child sets `no_new_privs`, enters the Landlock domain and marks every
  descriptor above standard error close-on-exec, then executes. Beneath a
  `read` path the command may read, list and execute; beneath a `write` path
  it may also create, write, truncate, rename and remove; all other
  filesystem access is denied, so the command, its loader and its libraries
  must lie beneath a declared path. TCP bind and connect are denied unless
  `tcp` is true. The child cannot signal processes, or connect to abstract
  unix sockets, outside its domain. Standard streams the command plan
  redirects stay usable. Not confined: UDP and other non-TCP sockets,
  connecting to existing pathname unix sockets, file metadata and path
  resolution outside the declared trees, System V IPC, resource use, and
  whatever the declared trees themselves expose (for example `/proc` or
  device nodes beneath them). Static effects stay separate: `without` proves
  nothing about the child, and confinement adds nothing to what `without`
  proves. The `linux` fake does not implement it.
- `unix` entries likewise act on the host when called: `set_hostname`,
  `set_tty_attrs`, `pid1_setup`, process-group spawns and signals, and `exec`
  have no environment gate or dry-run switch. Native tests use
  `test.unix_fake` (§17) instead of the host.
- `unix.wait_pid1_event(timeout:, wake_fd: null)` waits for supervisor child
  exits and handled signals. A readable `wake_fd` returns `kind: "poll"`
  without reading the descriptor. The caller owns draining and closing it;
  a closed descriptor, hangup or descriptor error fails the call. macOS never
  reports hangup for a FIFO, so there a FIFO whose writers closed reads as idle
  (`kind: "timeout"`); pipes and sockets still fail on hangup. The existing
  100 ms child/signal observation bound and timeout behavior are preserved.
  Omitting `wake_fd` keeps the existing one-poll behavior without a timeout.
- Process-control primitives report the kernel's view and never emulate it;
  every failure carries `failure.errno`. `process.signals()` lists the named
  signals in number order, starting with the pseudo-signal `EXIT` (0) and
  ending with `RTMIN` and `RTMAX` where the host has real-time signals;
  `process.signal` also reads `SIGRTMIN+N`, `RTMAX-N`, and the spellings
  `CLD`, `IOT`, and `POLL`, and a number no name covers is its own name.
  `process.group_id`, `session_id`, `parent_pid`, `set_group_id`, and
  `new_session` read and change the process table (a group leader cannot start
  a session); `process.kill_group` signals a whole group and, unlike
  `unix.kill_process_group`, reports a missing group (`process-missing`).
  `process.priority`, `set_priority` (`which` is `process`, `group`, or
  `user`), and `nice(increment)` act on scheduling priority, and
  `process.rlimit`, `rlimits`, and `set_rlimit` on resource limits, where an
  omitted bound is left unchanged and `null` is unlimited; both are inherited
  by children, and a `pid` argument reads or changes another process through
  `prlimit(2)` (0 or omitted is the caller). `process.affinity(pid)` lists the
  CPUs a process may run on in ascending order and `set_affinity(pid, cpus)`
  replaces them, where CPU numbers the kernel does not configure are ignored
  and an empty effective set is `EINVAL`. `process.scheduler(pid)` reports the
  policy (`other`, `fifo`, `rr`, `batch`, `idle`, `deadline`, or `ext`), the
  real-time priority, the reset-on-fork flag, and the nanosecond time slice or
  deadline reservation; `set_scheduler(pid, policy, priority, reset_on_fork,
  runtime_ns, deadline_ns, period_ns)` changes them, and
  `scheduler_priorities(policy)` is the priority range the kernel accepts for
  a policy. `process.io_priority(who, which)` and
  `set_io_priority(who, class, level, which)` read and change the I/O class
  (`none`, `realtime`, `best-effort`, or `idle`) and level of a process, group,
  or user. A `pid` of 0 for these calls names the calling thread, which
  `unix.exec` carries into the new program, and the kernel's answer for a
  negative or missing pid is reported as the error. `process.set_signal_action(signal, "ignore"|"default")`
  changes how the running process treats a signal and survives `unix.exec`
  (which is how `nohup` is built), while a child started with `run` restores
  the defaults itself; replacing `INT` or `TERM` disables the runtime's
  cancellation for that signal. `process.wait_timeout(handles, limit)` is
  `process.wait_any` that returns `null`, consuming nothing, once `limit`
  passes with no child finished.
- `unix.shutdown_process_groups(groups, term_timeout, kill_timeout)` sends TERM,
  reaps available children while waiting up to `term_timeout`, then sends KILL
  to groups that still exist and reaps for up to `kill_timeout`. Each phase
  returns early when all named groups disappear. The timeouts are maximum
  grace periods, not mandatory delays. An unreaped zombie still keeps its
  group present. The result preserves signal counts, every reaped child exit
  and remaining groups. Reaping can consume exits from other owned children,
  so a supervisor must reconcile every returned exit against its child state.
- `unix.redirect_fd` and `unix.dup_fd` replace explicit descriptors. Buffered
  output is flushed before its descriptor is replaced. `unix.redirect_fd`
  with `exact_create_mode: true` applies the requested mode independently of
  umask only to exclusively created files; existing permissions are preserved,
  and a concurrent removal during reopen fails with a host error.
  `unix.duplicate_fd` saves a descriptor in a new caller-owned descriptor that
  shares its offset and closes automatically on exec. `unix.exec` honors
  ordered file and byte-input redirections; replacement preserves descriptor
  and signal state. With no command-plan `cwd` or active `cd` scope,
  `unix.exec` and `unix.exec_env` inherit the kernel's held working directory
  without re-entering its pathname; this also works after its permissions
  change or it is removed. Explicit `cwd` and scoped `cd` still select the
  replacement's directory. Credential transitions validate all supplied IDs before
  applying supplementary groups, GID, then UID; a host failure can leave
  earlier changes applied. Separate UID/GID/group setters change only the
  named credential. `user.groups` uses NSS with an optional selected primary
  GID, without implicitly granting the account's original primary GID.
  `unix.id()` reports `groups` as the sorted membership set with the primary
  GID added and `supplementary` as the kernel's own list in the order
  `getgroups(2)` returns it, which is what a privilege dump must show.
- Terminal primitives in `unix` work on descriptor numbers: `isatty`,
  `ttyname`, `controlling_tty`, `window_size` and `set_window_size`,
  `foreground_group` and `set_foreground_group`, `tty_session`, and
  `tty_attrs` with `set_tty_attrs(attrs, fd, when: "now"|"drain"|"flush")`.
  `unix.tty_table()` is the host's termios vocabulary (flags as field, mask,
  and value, control characters as slot indexes, baud rates) so a script edits
  the words of a `UnixTtyAttrs` by name; `unix.tty_mode(attrs, mode)` applies
  `stty`'s `raw`, `cooked`, `cbreak`, or `sane` to a copy that reaches the
  terminal only through `set_tty_attrs`. On Darwin the table includes `dsusp`
  and `status`, `sane` uses the host disabled value for `eol` and `eol2`,
  and `set_tty_attrs` changes `extproc` through `TIOCEXT`.
  `unix.open_fd` and `close_fd`
  give a bare descriptor for a device path. `unix.fd_info(fd)` returns
  the descriptor's status flags in `flags` and access mode in `access`, plus its device and
  inode from `fstat`. `unix.set_fd_flags(fd, flags)` uses `F_SETFL`;
  the host determines which flags it can change. Flag names follow `open_fd`,
  and access modes are `read`, `write`, and `read_write`. `unix.seek_fd` defaults to an
  absolute position; `whence: "current"` and `whence: "end"` accept signed
  offsets relative to the descriptor's position or file length, with invalid
  resulting positions rejected by the kernel. `unix.open_pty` gives a
  pseudo-terminal pair; descriptors are the script's to close. `unix.poll_fds`
  waits on up to 64 distinct descriptors at once. Both it and `unix.poll_fd`
  end at a signal the evaluator handles: the signal's hook runs, then the
  script stops with the shutdown status as at a `time.sleep` checkpoint
  (`defer` actions run), so a call never returns as if the wait had timed
  out. A signal that needs no handling does not end the wait. The timeout of
  `poll_fds` is a `Duration?`; `null` waits indefinitely, and an idle wait
  makes no periodic wakeups. On macOS a wait that includes a FIFO re-polls
  every 20 ms, because Darwin does not wake a FIFO reader for a write larger
  than the FIFO's buffer, and reports end of file on a FIFO whose last writer
  closed as `hangup`, as Linux does, although Darwin's `poll` omits it.
  `unix.read_utmp`
  decodes a utmp or wtmp file (Linux only; a trailing partial record is
  ignored) and `unix.load_average` reads the system load.
- `unix.connect_stream(path, timeout)` connects a filesystem Unix stream socket
  on Linux and macOS, within a finite `Duration`. It returns a nonblocking,
  close-on-exec descriptor owned by the caller, who closes it with
  `unix.close_fd`. The deadline covers connection establishment; use polling
  and a separate remaining deadline for reads and writes. Shutdown interrupts
  a pending connection and releases its descriptor. A listener whose backlog
  is full keeps a Linux connection waiting until the deadline (`Timeout`);
  macOS refuses it at once (`HostIo`, `ECONNREFUSED`).
- Network primitives in `linux` move bytes between a script and the kernel;
  packet and message layouts stay in the script. `linux.socket` returns a
  close-on-exec descriptor number that `unix.read_fd`, `write_fd`, `poll_fd`,
  and `close_fd` accept; `connect`, `bind`, `listen`, `accept`, `sendto`,
  `recvfrom`, `shutdown`, `getsockname`, `getpeername`, the integer and byte
  `setsockopt`/`getsockopt` forms, and `set_socket_timeout` wrap the system
  calls and fail with the kernel errno. An address is a record
  `{family: "inet"|"inet6"|"unix"|"netlink", address, port, scope_id}` or raw
  `sockaddr` bytes, and a received address carries its `raw` bytes.
  `recvfrom` returns the datagram with its sender, `msg_flags` (`MSG_TRUNC`,
  `MSG_CTRUNC`), and ancillary messages, which is how the `IP_RECVERR` queue,
  TTL, and TOS are read; sends set `MSG_NOSIGNAL`. Its `size` is the real
  datagram length even when `data` was cut at `max_bytes` (on a stream it is
  `data.len()`), so an empty datagram (`size` 0, never end of stream) is
  distinct from a truncated one. Up to 4096 bytes of control data are read.
  `rights: "close"` makes `recvfrom` close every `SCM_RIGHTS` descriptor the
  kernel installed, count them in `rights_closed`, and omit them from
  `control`; the default `"keep"` leaves them to the script. Descriptors the
  kernel could not install (`EMFILE`) are reported only by `MSG_CTRUNC`. `linux.netlink_open`,
  `netlink_request`, and `genl_family_id` send one netlink request and collect
  the multipart reply as header-parsed message records; a negative
  `NLMSG_ERROR` code, or a negative status carried by the closing `NLMSG_DONE`
  of a dump the kernel could not complete (a `sock_diag` dump for a protocol
  without a handler), is the errno. Under `test.linux_fake` with a
  `netlink_fixture` they answer from recorded exchanges (§17).
  `linux.netlink_route_request(message_type, flags, payload, timeout_ms)` sends
  one acknowledged request on a private `NETLINK_ROUTE` socket and returns the
  kernel's `NLMSG_ERROR` as `{errno, request_type, sequence, port_id}`. The
  call builds the header and owns `nlmsg_seq` (fresh for each call) and
  `nlmsg_pid` (the socket's port id), always sets `NLM_F_REQUEST` and
  `NLM_F_ACK`, and lets `flags` add only `NLM_F_REPLACE`, `NLM_F_EXCL`,
  `NLM_F_CREATE`, and `NLM_F_APPEND`. A `message_type` below 16, a request over
  16384 bytes, or a `timeout_ms` outside 1 to 60000 (which bounds the whole
  exchange) is `invalid-argument`. The first reply datagram, at most 16404
  bytes, must hold exactly one `NLMSG_ERROR` whose own header and echoed
  request header carry the call's sequence, port id, and request type. A
  refusal is data: `errno` is zero for an acknowledgement and otherwise the
  positive error number the kernel refused with. Every other outcome is an
  error: the operating-system error (`ETIMEDOUT` at the deadline) under kind
  `linux-netlink-route-request`, or `linux-netlink-wrong-sequence`,
  `linux-netlink-wrong-port`, `linux-netlink-multipart-reply` (a multipart
  flag, `NLMSG_DONE`, or a second message), `linux-netlink-malformed-reply`
  (a truncated or inconsistent header, a positive code, or a data message,
  which is what a get request yields), and `linux-netlink-oversized-reply`.
  Extended acknowledgement is never requested, so a reply carrying it is
  malformed and its attributes are never returned. After an error that is not
  a failure to send, the request may or may not have been applied, and the
  caller observes again before it acts. The socket is closed on every path.
  The call needs the `process` effect like the other dedicated netlink
  operations, and a request that dumps belongs to `linux.network_dump`.
  `linux.ioctl` admits only the fixed-layout
  interface, ARP, and ethtool requests named by `linux.net_constants()`, which
  also names every socket, option, netlink, and ioctl number. Interface
  configuration needs the kernel's usual capability; nothing in the runtime
  grants it.
- Standard descriptors absent when the process starts remain logically closed:
  stdin reads and descriptor operations fail with `EBADF`, and buffered output
  reports `EBADF` when flushed. Empty output does not require an open stream.
  Child commands inherit that absence unless an explicit redirection replaces
  the stream. `unix.redirect_fd` and `unix.dup_fd` can reopen a standard stream.
- `io.flush_stdout()` writes the buffered standard output to the host and
  fails with the write's errno (`EPIPE`, `ENOSPC`); without it, output leaves
  the process at exit and its write errors are not visible. Captured output is
  not buffered for the host, so it succeeds and does nothing there. The runtime
  ignores `SIGPIPE`; `process.set_signal_action("PIPE", "default")` makes a
  closed pipe end the process as it would a shell utility.

### 15.1 `template`

`template.render(source: Str, data: Any) -> Result[Str]` renders a small
subset of Go's text/template. It is pure: a template reads `data` and cannot
call XSH functions, read the environment, or reach the host.

Actions are delimited by `{{"{{"}}` and `{{"}}"}}`:

- `{{"{{"}}.{{"}}"}}` is the current value; `{{"{{"}}.a.b{{"}}"}}` reads fields; `{{"{{"}}${{"}}"}}` is the
  root data and `{{"{{"}}$name.a{{"}}"}}` reads a declared variable.
- `{{"{{"}}if P{{"}}"}}…{{"{{"}}else if P{{"}}"}}…{{"{{"}}else{{"}}"}}…{{"{{"}}end{{"}}"}}`.
- `{{"{{"}}range P{{"}}"}}…{{"{{"}}else{{"}}"}}…{{"{{"}}end{{"}}"}}` rebinds `.` to each item. `{{"{{"}}range $v := P{{"}}"}}`
  and `{{"{{"}}range $i, $v := P{{"}}"}}` also bind the index or key and the item. Lists
  iterate in order; maps and records iterate in sorted key order; null ranges
  as empty; any other value is an error.
- `{{"{{"}}with P{{"}}"}}…{{"{{"}}else{{"}}"}}…{{"{{"}}end{{"}}"}}` rebinds `.` when the value is truthy;
  `{{"{{"}}with $v := P{{"}}"}}` also binds it.
- `{{"{{"}}define "name"{{"}}"}}…{{"{{"}}end{{"}}"}}` (top level only) declares a named template and
  `{{"{{"}}template "name" P{{"}}"}}` renders it with `.` and `$` bound to the value of
  `P`, or null when `P` is omitted. Calls nest at most 64 deep.
- `{{"{{"}}/* comment */{{"}}"}}` renders nothing. `{{"{{"}}- ` trims white space before the
  action and ` -{{"}}"}}` trims it after; the space is required, so `{{"{{"}}-3{{"}}"}}` is the
  number -3.

Operands are fields, variables, `"…"` strings (escapes `\\ \" \n \t \r`),
`` `…` `` raw strings, decimal integers, `true`, `false`, and `null`. A pipeline
passes each stage's value as the last argument of the next, which must be a
function. The functions are fixed: `len`, `upper`, `lower`, `trim`,
`default DEFAULT X` (X when truthy, else DEFAULT), `join SEP LIST`, `quote`
(JSON string of a scalar's text), `json`, `not`, `and A B` / `or A B` (Go
operand-returning semantics), and `eq A B` / `ne A B` (same-type scalars; null
compares with anything and equals only null). Parentheses and `{{"{{"}}$x := …{{"}}"}}`
assignment actions are not supported.

`false`, `null`, `0`, `0.0`, and empty Str, List, Map, and record values are
falsy; every other value is truthy. Only Str, Int, Float, and Bool render
directly; emitting null, a List, or a Map is an error, so use `default`,
`join`, or `json`.

The whole template parses before anything renders, so a syntax error in an
unexecuted branch still fails. Syntax errors (unclosed action or block,
unknown function, wrong argument count, stray `{{"{{"}}end{{"}}"}}`/`{{"{{"}}else{{"}}"}}`, unknown
`{{"{{"}}template{{"}}"}}` name) report kind `template-syntax`; rendering errors (missing
field, field of a non-map, undefined variable, wrong function operand type,
unrenderable value) report `template-render`. A missing field is always an
error, including inside `if`; represent optional data as null. Messages start
with `template:LINE:COLUMN:`, 1-based, with the column counted in characters.

## 16. Runtime errors and traces

For command usage and configuration, see [XSHT](XSHT.md) and the generated
[CLI reference](reference/cli.md).

### Traces and tracebacks

Tracing records the runtime graph. Events have an id, a parent id, a depth, a
kind, a source span when available, a name, and timing. Event kinds cover
script, proc, and pure entry and exit, core and module calls, `run`
start/end, spawn/wait/cancel (with handle ids), cwd and env scopes, stream
stages and parallel jobs, retries, signal receipt, hooks, forwarding and
escalation, result propagation, and runtime errors. Argv, environment
overlays, and statuses are structured fields, never reconstructed shell
strings. Network events carry only ids, timing, status, sizes, and error
kinds, never bodies, headers, queries, or credentials. Trace output is
separate from script stdout and goes to stderr unless `--trace-file` is given.
Without `--raw`, `xsht trace` prints a summary of call counts, duration
percentiles, and the slowest operations.
`--syscalls` adds native syscall totals on Linux x86_64 and aarch64 only; with
it, `--trace-top-syscalls N` sets how many syscall rows are shown (default 8).

A runtime failure or top-level `Err` prints a traceback starting with `err:`.
Process exit failures use a compact summary such as ``err: `tar` exited 1``;
other failures retain their error variant and message. The traceback includes
the failing span, context frames, the cause chain, the user call stack with call
sites, and, for process failures, argv, working directory, and status. The runtime
executable follows the error summary. Internal operation names remain available
in structured traces. Child output keeps its normal streaming and redirection
behavior.

A traceback describes only the failure it reports. An `Err` that each caller
re-propagates directly with `?` keeps the span and call path of the `?` that
first propagated it. Once a caller handles the `Err` instead (matches, binds,
tests, or replaces it with `??`), the next statement, call, or `?` operand
discards that record, and a later failure reports its own span and call path.
A record is kept only for the error it was made for: an `Err` that replaces a
handled one inside the same operand or statement, as in
`(f() ?? Err(other))?`, starts its traceback at the `?` that propagates it,
whether or not the two errors have the same kind and message. Taking the
fallback of `??` and matching an `Err` in a value `match` both handle it.

The failing span is the form that propagates: the `?` with its operand, a
propagating condition, an `as` conversion, a propagating statement, or the
deferred call that failed. It lies in the function that holds the form, and
the call that reached that function is the last frame of the call path. An
error that a function returns with `return Err(...)` or `fail` has propagated
nowhere yet, so its traceback starts at the caller's form.

## 17. Native tests

[Testing](TESTING.md) covers test discovery, filters, and runner options. This
section describes test declarations and the `test` module.

```xsh
{{.spec.native_tests.source}}
```

A test file is shaped like a module. Its top level may contain `use`, `const`,
`let`, `type`, `enum`, `error`, `proc`, `pure`, `stream`, `test`, and `export`
declarations; commands, mutation, and control flow are rejected. Imports and
module bindings are initialized before each test.

`test NAME [effects] { |ctx| ... }` declares a test whose body is checked as a
`Result[Unit]` proc body. The block parameter is an immutable `TestContext`
(with `name`, `file`, and `temp_root` fields); it may be `_` or omitted. Without
an effect clause a test is unrestricted. Test names share the top-level
namespace but are not callable, exportable, or nestable, and importing or
running a file never executes them. A test fails when its body propagates an
`Err`, including a failed `assert`.

Each test runs in a fresh evaluator with its own captured stdout and stderr,
working directory and environment, mock registry, call log, and temporary
root. The `test` module provides skip and fail helpers, temporary paths,
files, and directories, whole-script runners (`test.run_script`,
`test.run_xsh`, `test.run_xsht_trace`, which return status and captured
output), and mocks for `dns.*` and `net.*` operations matched by partial
argument records. When an operation has mocks and none matches, the call
fails with an unmatched-mock error; operations without mocks use the real
host.

`test.expect(ctx, source, status: N, stderr: [...], stdout: [...])` runs a
script as `test.run_script` does, in its own process and with the same
`args`, `env`, `stdin`, and `name` arguments, and states what the run must
look like. `status` is required (`0` for success); `stderr` and `stdout` list
fragments the captured text must contain and default to none. When the status
differs or a fragment is missing, the call is a failed assertion whose message
names every mismatch and then gives the script's status, stdout, and stderr in
full. Otherwise it returns the output record `test.run_script` returns, so
further assertions can follow. The record is discardable (8.1): a call that
needs nothing more is the statement `test.expect(...)?`.

Each test runs under a time limit counted from its start: the runner's
`xsht test --timeout` value unless the test calls `test.timeout(ctx, limit)`,
which replaces it unless the run disabled timeouts. On overrun the test's next
evaluation checkpoint raises a `canceled` error, so its defers and other
cleanup run, and the processes it started are signaled to stop; the test is
reported as a timeout failure.

`test.linux_fake(ctx, settings)` replaces the `linux` module with a fixed
double for the rest of the test and for scripts the test runs through
`test.run_script` and `test.run_xsh` (not `test.run_xsht_trace`). The fake
never touches the host. Supported operations return fixed data and append a
JSON line naming their operation and arguments when `log` is set. The
`linux.mount` logs `source` and a Path query to `linux.modinfo` logs `path` as
arrays of byte values. The three IPC observation functions in §15 return
`linux-ipc-observation` errors without
writing a log entry. The other
settings (`root_device`, `sysctl_value`, `file_attrs_flags`, `file_version`,
`hwclock_epoch_ms`) choose the values some queries report; `storage_fixture`
and `netlink_fixture` name the recorded device and netlink exchanges that
answer the storage transport and netlink functions, and `network_replay`
names an ordered script of network observations (below); unknown settings
fail with `test-linux-fake`. Only the test harness can install the fake: no
environment variable or `xsh` option enables it.

The `storage_fixture` setting names a JSON Lines file of recorded device
exchanges for the `linux` storage transport (§15). Under the fake no storage
function reads its descriptor: each command is matched against the file, which
is re-read on every call, and the first matching line answers it. A command
with no matching line, or any storage call under a fake with no fixture, fails
with `linux-storage-fake`, so a test cannot reach a device by accident; a line
with an unknown field or a binary field that is not base64 text is reported
with its line number. Each line has an `op`:

- `sg_io` (every SCSI and ATA command): request `cdb`, `direction` (`none`,
  `from_device`, or `to_device`; default `none`), and `data_len` or
  `data_out`; response `status`, `host_status`, `driver_status`, `sense`,
  `data`, and `resid`, each defaulting to zero or empty (`resid` to the length
  the data fell short by).
- `nvme_admin`: request `opcode`, `nsid`, `cdw10` through `cdw15` (default
  0), `direction`, and `data_len` or `data_out`; response `status`, `result`,
  and `data`.
- `nvme_namespace_id`: response `nsid`.

`cdb`, `data_out`, `sense`, and `data` are base64 text. A line with `errno`
instead of response fields fails the matching call with that kernel errno, as
a real ioctl would. The call log (`log`) records each storage call by function
name and descriptor number, including calls the function then refused.

The `netlink_fixture` setting names a JSON Lines file of recorded netlink
exchanges, which lets a script that talks to hardware the test host lacks (a
wireless device, for `iw`) run unchanged against the fake. Under it,
`linux.genl_family_id`, `linux.netlink_open`, and `linux.netlink_route_request`
never reach the kernel, and `linux.netlink_request`, `linux.recvfrom`, `linux.setsockopt_int`, and
`linux.set_socket_timeout` are answered from the file for the descriptors
`netlink_open` returned under the fake (each is an anonymous in-memory file,
which `unix.close_fd` releases); any other descriptor takes the real path, and
without the setting every netlink call does. The file is re-read on every
call and the first matching line answers. A call that matches no line fails
with `linux-netlink-fake`, and a line with an unknown field or a `payload`
that is not base64 text is reported with its line number. Each line has an
`op`:

- `genl_family`: request `name`; response `id`, or `errno`.
- `netlink_request`: request `protocol`, `type`, `flags`, `cmd` (the first
  payload byte, the generic-netlink command), and `payload` (the exact request
  bytes), each matched only when present; response `replies`, a list of
  `{type, flags, payload}` data messages (the DONE or acknowledgement framing
  is implied; `seq` is the request's), or `errno` to fail the request as a
  negative `NLMSG_ERROR` would.
- `netlink_route_request`: request `type`, `flags` (as sent, including
  `NLM_F_REQUEST` and `NLM_F_ACK`), and `payload`, each matched only when
  present; response `datagrams`, the base64 reply datagrams of which
  `linux.netlink_route_request` reads the first, or `errno` to fail the call
  with that operating-system error. No socket is opened: the request carries
  sequence 1 and port id 4242, so the reply validates only when it does too,
  and a line without datagrams leaves the call waiting out its deadline
  (`ETIMEDOUT`). The call log records `type`, `flags`, base64 `payload`,
  `sequence`, and `port_id`.
- `netlink_event`: `type`, `flags` (default 0), `payload`, and an optional
  multicast group id `group`. `recvfrom` on a fake socket returns the events in
  file order as whole netlink datagrams, skipping those of groups the socket
  has not joined (with `NETLINK_ADD_MEMBERSHIP` through `setsockopt_int`, or
  the legacy group mask of `netlink_open`; a line with no `group` goes to
  every socket). A line with `errno` instead of `payload` fails the receive
  at that position, and after the last event a receive fails with `EAGAIN`.

`payload` is base64 text. The call log records each netlink call by function
name (`genl_family_id`, `netlink_open`, `netlink_request`,
`netlink_route_request`, `recvfrom`,
`setsockopt`, `set_socket_timeout`) with the request's `type`, `flags`, and
base64 `payload`, so a test asserts exactly which requests a script sent.

The `network_replay` setting names a JSON Lines file that replaces the canned
`linux.network_dump` and the netlink fixture with an ordered, complete script
of observations, one line per call: `network_dump` or `netlink_route_request`.
Calls must arrive in line order, no value defaults, and every other netlink
function (`netlink_open`, `netlink_request`, `genl_family_id`, `recvfrom`, and
the socket options) fails with `linux-netlink-replay` instead of reaching the
kernel. A `network_dump` line gives `links`, `addresses`, `routes`, and `rules`,
each the base64 reply datagrams of that dump (sequence 1 to 4, port id 4242) or
an operating-system error number that fails the dump. The datagrams go through
the same decoder as a live dump, so a reply cut short is `Truncated` or
`Malformed`, a missing terminator times out as `ETIMEDOUT` (`Limited`), and an
error number of 1 or 13 is a permission denial. A dump that the kernel marked
interrupted is reported interrupted, without the live retry. A
`netlink_route_request` line takes the `type`, `flags`, and `payload` checks and
the `datagrams` or `errno` reply of the fixture line of that name. A call that
is not the next line, a request that fails a check, or a call past the last
line fails with `linux-netlink-replay`; a script run under the fake that ends
with lines unconsumed exits non-zero.

`test.unix_fake(ctx, settings)` does the same for `unix`, with the same scope
and harness-only installation. It covers the process-group, PID 1, tty,
identity, hostname, and exec entries; `unix.kill_all` and
`unix.uptime_seconds` still read the host. Faked calls log to `log` (a log
that cannot be written raises `unix-fake-log`), and `tty`, `event_kind`,
`signal`, `pid`, `child_pid`, `status_kind`, `status_code`, and `ready` choose
the values faked entries report; unknown settings fail with `test-unix-fake`.

The `replay` setting names a text file that replaces those fixed values with an
ordered, complete, redacted script, one line per expected faked call:
`OP [KEY=VALUE]... [?KEY=VALUE]...`. Plain pairs are the results that call
reports (any value setting except `log`); `?` pairs must equal the call's
logged field. Calls must arrive in line order, each line must carry the results
its call needs, no value defaults, and the entries the fake does not cover
(`unix.kill_all`, `unix.daemon_start`, `unix.connect_stream`, `unix.poll_fds`,
`unix.signal_setup`, `unix.take_signals`, `unix.uptime_seconds`) fail with `unix-fake-replay` instead
of reaching the host. A call that is not the next line, a mismatched check, or a
call past the last line fails with `unix-fake-replay`; a script run under the
fake that ends with lines unconsumed exits non-zero. Keys and values use
`[A-Za-z0-9_.,-]` and at most 32 bytes, so paths, hostnames, and free text are
refused when the fake is installed, as are a missing file and any other value
setting. Lines starting with `#` are comments.

## 18. Not In XSH

These are deliberately absent:

- shell-string execution, `eval`, implicit word splitting, implicit globbing,
  tilde and brace expansion;
- truthiness and implicit conversions between strings, numbers, and Booleans;
- exceptions and `try`/`catch` (failures are `Result` data);
- futures, `await`, asynchronous callbacks, and event loops. A work list
  (13.5) runs callbacks on a bounded pool for one `for` loop and hands each
  result to its body; nothing runs outside that loop;
- higher-rank callable contracts and expression-level type arguments.
  Inferred rank-1 callables support direct calls and checked values with a
  finite family of actual targets (9.2, 9.4);
- first-class command blocks and script-level job control;
- tagged JSON.

Spellings borrowed from shells and Python that have an XSH equivalent
(`elif`, `function`/`def`, `local x=1`, `x++`, `c ? a : b`, `[ -f x ]`,
`} catch`) are `parse.foreign-syntax` errors that name the XSH form; `'...'`
strings and `$(...)` substitutions are `lex.unexpected-character`.

## Appendix A. Grammar

The grammar is defined once, in `src/syntax/grammar.rs`, and rendered as the
[grammar reference](reference/grammar.md) by `make docs`. The parser reads its
operator, keyword, literal, stage, and run-form tables from that definition,
and the test suite checks the productions against the parser in both
directions (`docs/TESTING.md`).

The normative statement of the grammar is in Lean, in
`formal/Xsh/Syntax/Grammar/`: the productions and operator table generated from
that definition, a derivation relation that defines the sentences, and a
recognizer proved sound against it. `formal/SPEC-PLAN.md` says which other
sections of this reference move into Lean, and in what order.
