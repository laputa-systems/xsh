# Porting shell scripts to XSH

Start with a script that has already caused trouble: one with arrays, parsed
output, cleanup or more than one exit status. Use the
[agent context](agent-context.md) for syntax and `xsht api` for signatures.

## Pick a script

Keep these in shell: a file that another shell sources, such as a profile, a
bootstrap that runs before XSH is installed, and a wrapper of a few lines that
only sets a variable and calls one program.

Before you port, run the script and save its stdout, stderr, exit status and
the files it changed, for one success and for each failure a caller handles.
Those are the contract. Keep the shell script until the port matches them.

Port what the script does, not its text. `grep`, `sed`, `awk`, `cut`,
`find`, `mktemp`, `basename` and `jq` usually become library calls. Keep
`run` for programs that do real work, such as `git`, `tar` or a compiler.
Do not wrap the old text in `run sh -c`: it keeps every quoting defect and
hides the commands from the checker.

## What changes meaning

- **A failed command statement stops the script,** as with `set -e`, and also
  inside a function that a condition calls. Bound to a name it does not:
  `let s = run cmd` gives a status for you to check. A pipeline fails when any
  part fails, as with `pipefail`, except that `cmd | head` may end `cmd`
  early. A line that ended in `|| true` needs an explicit choice: read
  `run.status cmd` when a nonzero exit is an answer, or write
  `let _ = run.status cmd` when it does not matter.
- **Exit status.** An unhandled failure exits 3, and a script that does not
  check exits 2, where shell usually gives 1 or the command's own status. If a
  caller reads the status, end with `exit N`. `fail` and `return` work only
  inside a function.
- **An unset variable is an error,** not an empty string. Give the default
  where you read it.
- **Words are never split.** Text in `$name` is one argument without quotes,
  and each item of a list is one argument. `"*.log"` is an asterisk, not a pattern.
- **`$name` in a `sh -c` or `awk` argument is XSH's variable,** even inside
  quotes. Write that program text as `r"..."`.
- **`cd (dir) { ... }` and `env ({KEY: "v"}) { ... }` end with their block.**
  There is no `cd` for the rest of the script. For `export`, assign
  `e"KEY" = "v"`.

## Translate the idioms

| In shell | In XSH |
| --- | --- |
| `x=$(cmd)` | `let x = (run.text cmd).trim()`. The final newline stays unless you trim it. |
| `if cmd; then` | `if (run.status cmd).ok { ... }` |
| `cmd; rc=$?` | `let s = run.status cmd`, then `s.exit_code()?`. For an exit status that counts as success, `run --accept=[0, 1] diff $a $b`. |
| `cmd >f 2>&1` | `run cmd >> $f 2>> $f` on a new file, or `run.capture --text cmd` for both as values. There is no `2>&1`. |
| `cmd 2>/dev/null` | `run cmd 2> /dev/null`. To handle the failure, use `run.capture` instead of hiding it. |
| `cmd <<EOF`, `printf ... \| cmd` | `let input = bytes.from_text(text)`, then `run cmd < $input`. A `Str` after `<` is a file name. |
| `cat >f <<EOF` | `let text = f"""` … `"""` with the closing quotes alone on their line, then `file.write(text + "\n")`. The indentation of the closing quotes is removed from every line, and so is the last newline. |
| `${X:-default}`, `${X:?}` | `env.get("X") ?? "default"`, `env.get("X")?` |
| `$1`, `getopts`, `while case shift` | `cli main(target: Path, jobs: Int = 4, dry_run = false) { ... }`, or `args` for an interface it cannot express |
| `"$@"`, arrays, `set -- ...` | A `List[Str]`, spliced with `@argv`. Add an optional flag with `if verbose { argv += ["-v"] }`. |
| `for f in *.log` | `for file in g"*.log" { ... }`, or `dir.glob("*.log")?` below another directory. No match gives an empty list. |
| `find DIR -type f` | `fs.walk(dir, gitignore: false, hidden: true)?` with `where .kind == "file"` |
| `while read -r line; do ... done <f` | `for line in file.lines()? { ... }`; `line.fields()` splits on spaces. For standard input, `io.stdin_text()?.lines()`. |
| `grep`, `sed`, `cut`, `awk '{print $2}'` | `"x" in line`, `rx"^v\d+".matches(line)`, `rx"\.gz$".replace(name, with: "")`, `line.split(":")[1]`, `line.fields()[1]` |
| `jq` | `json.decode(text)?.require(Row)?`, then ordinary fields |
| `[ -f f ]`, `[ -d d ]`, `[ -e p ]` | `f.kind(follow_symlinks: true)? == "file"` or `"dir"`, `p.exists()?`. `is_file()` and `is_dir()` do not follow a symlink. |
| `basename`, `dirname`, `$dir/$name` | `path.name()`, `path.parent()`, `dir / name` |
| `mkdir -p`, `rm -rf`, `cp`, `mv -f`, `ln -s`, `chmod` | `dir.mkdir()`, `path.remove()`, `a.copy(to: b)`, `a.rename(to: b, overwrite: true)`, `link.symlink(to: target)`, `file.chmod(0o755)` |
| `command -v tool` | `process.which("tool") is Ok(_)` |
| `mktemp -d` with `trap ... EXIT` | `tempdir dir { ... }` |
| `trap ... EXIT` | `defer { ... }` beside what it cleans up. Each one runs; a later one does not replace an earlier one. |
| `trap ... TERM` | `on SIGTERM [effects] { ... }` at top level. It can record and exit, but not ignore the signal. |
| `cmd & ... wait` | `let job = spawn run cmd?`, then `wait job?`. Check the `.ok` of the status it returns. |
| `xargs -P 4` | `items \|> par-map(jobs: 4) { \|item\| ... }` |
| `sleep 1`, `date +%F` | `time.sleep(1s)`, `time.format(time.now(), "%F")?` |
| `exec cmd "$@"` | `unix.exec(process.command_argv("cmd", ["cmd", @args]))?` |
| `. ./lib.sh` | `use lib`, with `export` on what it offers |

This script archives logs whose names may contain spaces, replaces the archive
only when it is complete, and treats exit status 1 from `grep` as an answer:

```xsh
{{.guide.shell_port.source}}
```

```text
{{.guide.shell_port.output}}
```

## Verify

Run both versions on the saved cases and compare stdout, stderr, exit status
and files. Add the cases shell handled badly: a name with a space, an empty
list, an unset variable, a missing program, a failure in the middle of a
pipeline, and a signal while a child runs. Then change every caller and delete
the shell script.

Add reusable lessons to [the template](templates/shell-porting-guide.md) and
the [checked example](snippets/guide/12-shell-port.xsh), then run `make docs`
and `make docs-check`.
