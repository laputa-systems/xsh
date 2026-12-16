proc rebuild() {
  let status = run.status node scripts/build.mjs
  if !status.ok {
    eprint "build failed, keeping the previous build"
  }
}

var trees: List[Path] = [p"scripts"]
var files = [p"../../Cargo.toml", p"../../Cargo.lock", p"entry.ts", p"orange.jsonc", p"tsconfig.json"]
for crate in fs.children(p"..")? {
  continue unless crate.kind == "dir"
  for name in ["src", "assets"] {
    let dir = fp"{crate.path}/{name}"
    if dir.exists() {
      trees += [dir]
    }
  }
  let manifest = fp"{crate.path}/Cargo.toml"
  if manifest.exists() {
    files += [manifest, fp"{crate.path}/build.rs"]
  }
}

let changes = fs.watch(trees, files, timeout: 150ms)?
rebuild()
var dirty = false
for changed in changes {
  if changed {
    dirty = true
  } else if dirty {
    dirty = false
    rebuild()
  }
}
