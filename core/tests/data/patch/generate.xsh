##! Regenerates the patch applet's expected results from GNU patch.
##!
##! Run from the repository root with a container runtime available:
##!   xsh core/tests/data/patch/generate.xsh -- [CASE...]
##! Every case in cases.xsh runs once in the reference container (dev/reference/oracle.sh) inside a copy of its `in/`
##! tree. Standard output, standard error, the exit status, and the final tree are stored under `<case>/out/`, so the
##! native test runs the XSH applet only and never needs the container. The image has no `ed`, so `ed.awk` stands in
##! for the editor commands GNU patch feeds it. With CASE names, only those cases run.
##!
##! Case layout written to disk:
##!   args       one argument per line
##!   stdin      standard input (optional)
##!   setup      `chmod OCT PATH` and `touch SECONDS PATH` lines (optional)
##!   mtimes     paths whose modification time is part of the result (optional)
##!   env        `NAME=VALUE` lines, sorted by name (optional)
##!   in/        the starting tree
##!   out/stdout out/stderr out/status out/manifest out/tree/
##!              out/tree holds only the files that differ from in/
use cases
use tree

const hex_digits = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "A", "B", "C", "D", "E", "F"]

const safe_name_characters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789._-/"

const shell_safe_characters = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_@%+=:,./-"

# The prelude runs as root in the container: it installs the `ed` stand-in and then runs run.sh as user 1000.
const prelude_parts = [
  "umask 022; install -m 755 /dev/null /bin/ed; ",
  r"""printf '#!/bin/sh\nexec gawk -f /fixture/ed.awk "$@"\n' > /bin/ed; """,
  "exec setpriv --reuid=1000 --regid=1000 --clear-groups sh /fixture/run.sh \"$@\"",
]

# A file name as stored in the repository: characters outside a small safe set become %XX for each of their UTF-8
# bytes, so the repository never holds names that need quoting.
pure encoded(name: Str) -> Str {
  let out: List[Str] = collect {
    for character in name {
      if character in safe_name_characters {
        yield character
      } else {
        yield @[f"%{hex_digits[code / 16]}{hex_digits[code % 16]}" for code in bytes.from_text(character)]
      }
    }
  }
  out.join("")
}

# A word quoted for sh the way Python's shlex.quote quotes it.
pure shell_quoted(word: Str) -> Str {
  return "''" when word.is_empty()
  var plain = true
  for character in word {
    if character not in shell_safe_characters {
      plain = false
    }
  }

  if plain { word } else { f"'{word.replace("'", with: "'\"'\"'")}'" }
}

pure line_list(items: List[Str]) -> Str {
  [f"{item}\n" for item in items].join("")
}

pure sorted_environment(item: cases.Case) -> List[cases.Variable] {
  item.environment |> sort-by .name
}

# Writes the case's description and its `in/` tree under `out`.
proc write_case(item: cases.Case, out: Path) [fs, error] {
  if out.exists() {
    out.remove()
  }

  fp"{out}/in".mkdir()
  fp"{out}/out/tree".mkdir()
  fp"{out}/args".write(line_list(item.args))
  if let stdin = item.stdin {
    fp"{out}/stdin".write(stdin)
  }

  let setup = [
    @[f"chmod {mode} {file}" for {mode, path: file} in item.chmod],
    @[f"touch {seconds} {file}" for {seconds, path: file} in item.touch],
  ]
  if ! setup.is_empty() {
    fp"{out}/setup".write(line_list(setup))
  }

  if ! item.mtimes.is_empty() {
    fp"{out}/mtimes".write(line_list(item.mtimes))
  }

  if ! item.environment.is_empty() {
    fp"{out}/env".write(line_list([f"{name}={value}" for {name, value} in sorted_environment(item)]))
  }

  write_stored_tree(item, fp"{out}/in")
}

# Writes the stored starting tree of `item` under `root`: names are percent-encoded, and the links are listed in
# `root.links.tsv` (see core/tests/support/fixture_links.xsh) instead of being created.
proc write_stored_tree(item: cases.Case, root: Path) [fs, error] {
  write_entries(item, root, encode: true)
  if ! item.links.is_empty() {
    fp"{root}.links.tsv".write(line_list([f"{encoded(link)}\t{target}" for {path: link, target} in item.links]))
  }
}

# Writes the starting tree of `item` under `root` with real names and real links, as patch sees it.
proc write_real_tree(item: cases.Case, root: Path) [fs, error] {
  write_entries(item, root, encode: false)
  for {path: link, target} in item.links {
    let full = fp"{root}/{link}"
    full.parent().mkdir()
    full.symlink(to: fp"{target}")
  }
}

proc write_entries(item: cases.Case, root: Path, encode: Bool) [fs, error] {
  for {path: file, data} in item.files {
    let full = fp"{root}/{stored(file, encode)}"
    full.parent().mkdir()
    full.write(data)
  }

  for directory in item.dirs {
    fp"{root}/{stored(directory, encode)}".mkdir()
  }
}

pure stored(name: Str, encode: Bool) -> Str {
  if encode { encoded(name) } else { name }
}

pure run_script(item: cases.Case) -> Str {
  let lines = [
    "cd /fixture/w",
    @[f"export {name}={shell_quoted(value)}" for {name, value} in sorted_environment(item)],
    @[f"chmod {mode} {shell_quoted(file)}" for {mode, path: file} in item.chmod],
    @[f"touch -d @{seconds} {shell_quoted(file)}" for {seconds, path: file} in item.touch],
    "patch \"$@\" < ../stdin > ../stdout 2> ../stderr",
    "echo $? > ../status",
  ]
  lines.join("\n") + "\n"
}

# Runs `item` under GNU patch and stores the results under `out/out`. A file of the final tree goes to out/tree
# unless the starting tree held the same bytes at its path, after following links.
proc run_case(item: cases.Case, here: Path, out: Path) [fs, process, error] {
  tempdir start {
    write_real_tree(item, start)
    run_in(item, here, out, start)?
  }
}

proc run_in(item: cases.Case, here: Path, out: Path, start: Path) [fs, process, error] {
  tempdir work {
    let wroot = fp"{work}/w"
    wroot.mkdir()
    write_real_tree(item, wroot)
    fp"{work}/stdin".write(item.stdin ?? "")
    fp"{here}/ed.awk".copy(to: fp"{work}/ed.awk")
    fp"{work}/run.sh".write(run_script(item))
    run chmod -R a+rwX $work
    let oracle = fp"{fs.cwd()?}/dev/reference/oracle.sh"
    let prelude = prelude_parts.join("")
    let args = item.args
    let _ = run.status $oracle --mount $work --rw --root -- sh -c $prelude sh @args > /dev/null 2> /dev/null
    for name in ["stdout", "stderr", "status"] {
      fp"{out}/out/{name}".write(fp"{work}/{name}".read_bytes()?)
    }
    # Describe the tree with the permissions patch left, then make everything readable for the copy.
    fp"{out}/out/manifest".write(line_list(tree.describe(wroot, item.mtimes)?))
    let _ = run.status chmod -R u+rwX $wroot 2> /dev/null
    for entry in fs.walk(wroot, gitignore: false, stat: false, hidden: true)? {
      let rel = f"{entry.path.relative_to(wroot)}"
      let full = entry.path
      continue unless fs.stat(full, follow_symlinks: false)?.kind == "file"
      let original = fp"{start}/{rel}"
      let regular = original.exists(follow_symlinks: true)? and fs.stat(original, follow_symlinks: true)?.kind == "file"
      let same = regular and original.read_bytes()? == full.read_bytes()?
      if ! same {
        let target = fp"{out}/out/tree/{encoded(rel)}"
        target.parent().mkdir()
        full.copy(to: target)
        # Keep the permission bits, as Git records the executable bit.
        target.chmod(fs.stat(full)?.mode % 4096)
      }
    }
    let _ = run.status chmod -R u+rwX $work 2> /dev/null
  }
}

proc main(...names: List[Str]) {
  let here = fp"{fs.cwd()?}/core/tests/data/patch"
  for item in cases.all() {
    continue when ! names.is_empty() and item.name not in names
    print f"case {item.name}"
    let out = fp"{here}/{item.name}"
    write_case(item, out)
    run_case(item, here, out)
  }
}
