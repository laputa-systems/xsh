##! Prints the `[patch]` tables of a compiler checkout's `Cargo.toml` for the scratch manifest
##! that `inventory.sh` builds, with each patched crate's path made absolute.
##!
##!     xsh dev/performance/corpus/cargo_patches.xsh -- COMPILER_SOURCE
##!
##! Each table prints as a blank line, `[patch.REGISTRY]` and one `NAME = { path = "PATH" }`
##! line per crate, the path quoted as a JSON string. Registries and crates print in name
##! order. A patch without a `path` fails with `KeyError: 'path'` after the lines before it.

use pycompat

proc patches(root: Str) [fs, io, error] {
  let manifest = toml.read(fp"{root}/Cargo.toml")?.require(Record)?
  return when "patch" not in manifest.keys()

  let tables = manifest.get("patch")?.require(Record)?
  for registry in tables.keys() {
    print f"\n[patch.{registry}]"
    let crates = tables.get(registry)?.require(Record)?
    for name in crates.keys() {
      let spec = crates.get(name)?.require(Record)?
      return Err(pycompat.ScriptError.Exit("KeyError: 'path'")) when "path" not in spec.keys()
      let quoted = json.encode(f"{root}/{spec.get("path")?.require(Str)?}")?
      print f"{name} = {{ path = {quoted} }}"
    }
  }
}

proc main(...argv: List[Str]) [fs, io, error] {
  guard argv.len() == 1 else {
    io.write_stderr("usage: cargo_patches.xsh COMPILER_SOURCE\n")
    exit 2
  }

  exit pycompat.finish(patches(argv[0]))?
}
