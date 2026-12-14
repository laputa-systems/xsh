##! The two steps of `inventory.sh` that need more than a shell: resolving a
##! path that may not exist yet, and writing the `[patch]` sections of a
##! manifest as path patches into the scratch manifest. Run it as
##!
##!     xsh dev/performance/corpus/inventory_support.xsh -- resolve PATH
##!     xsh dev/performance/corpus/inventory_support.xsh -- patches COMPILER_SOURCE
##!
##! `resolve` prints PATH as Python's non-strict `Path.resolve` gave it. `patches`
##! prints, for each registry of `COMPILER_SOURCE/Cargo.toml` in declaration
##! order, a `[patch.REGISTRY]` header and one `NAME = { path = "ROOT/PATH" }`
##! line for each patch, and fails on a patch that has no `path`. A refused
##! command line exits 2 and any other failure exits 1.

use pycompat

const USAGE = "usage: inventory_support.xsh resolve PATH | patches COMPILER_SOURCE\n"

# The `[patch.REGISTRY]` sections of the manifest text, with each patch path
# anchored below `root`.
proc patch_sections(root: Str, text: Str) [error] -> Result[List[Str], Error] {
  let document = toml.decode(text)?.require(Map[Any])?
  let lines: List[Str] = collect {
    if "patch" in document.keys() {
      let patches = (document.get("patch") ?? null).require(Map[Map[Map[Any]]])?
      for registry in toml.declared_keys(text, path: ["patch"])? {
        yield @["", f"[patch.{registry}]"]
        let table = patches.get(registry)?
        for name in toml.declared_keys(text, path: ["patch", registry])? {
          let spec = table.get(name)?
          let given = spec.get("path") ?? null
          fail f"patch {registry}.{name} has no path" when given == null
          let path = given.require(Str)?
          yield f"{name} = {{ path = {json.encode(root + "/" + path)?} }}"
        }
      }
    }
  }

  Ok(lines)
}

proc run_support(argv: List[Str]) [fs, error, io] {
  if argv.len() == 2 and argv[0] == "resolve" {
    print pycompat.resolve(fp"{argv[1]}")?.display()
    return
  }

  if argv.len() == 2 and argv[0] == "patches" {
    let text = fp"{argv[1]}/Cargo.toml".read_text()?
    for line in patch_sections(argv[1], text)? {
      print $line
    }

    return
  }

  io.write_stderr(USAGE)
  exit 2
}

exit pycompat.finish(run_support(args))
