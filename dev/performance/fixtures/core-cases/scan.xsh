type Read = {problems: List[Str], size: Int}

const SEARCHED_PATHS = 400
const EXCLUDED = rx"(^|/)([^/]*[-_.]?tests?([-_.][^/]*)?|(test|cert)data|[^/]*fixtures|corpus|vendor)/"
const JSON_NAME = rx"[^/]\.(?i:geojson|ipynb|json|jsonld)$|(^|/)\.(babelrc|jshintrc)$"
const TOML_NAME = rx"[^/]\.(?i:toml)$|(^|/)(Cargo|poetry|uv)\.lock$"
const YAML_NAME = rx"[^/]\.(?i:yaml|yml)$|(^|/)\.(clang-format|yamllint)$"
const BINARY_NAME = rx"[^/]\.(?i:avif|bmp|bz2|gif|gz|ico|jar|jpeg|jpg|pdf|png|tar|ttf|wasm|webp|woff|zip)$"
const HEADER = rx"BEGIN ((RSA|DSA|EC|OPENSSH|ENCRYPTED) )?PRIVATE KEY|BEGIN PGP PRIVATE KEY BLOCK|PuTTY-User-Key-File-2"

pure with_parents(names: List[Str]) -> List[Str] {
  var directories: Set[Str] = set.empty()
  var last = ""
  for name in names {
    continue when name.starts_with(last) and name.find("/", start: last.byte_len()) == null
    var end = 0
    var slash = name.find("/")
    while slash != null {
      directories = directories.add(name.byte_slice(0, slash))
      end = slash + 1
      slash = name.find("/", start: end)
    }
    last = name.byte_slice(0, end)
  }
  names + directories.to_list()
}

pure occurrences(listing: Str, path: Str) -> Int {
  listing.split(f"\0{path}/").len() + listing.split(f"\0{path}\0").len()
}

proc case_conflicts(root: Path, selected: List[Str]) -> Result[List[Str], Error] {
  let listed = (root / "names").read_bytes()?.decode_lossy()
  if selected.len() < SEARCHED_PATHS {
    let exact = "\0" + listed.replace("\0", with: "\0\0")
    let folded = exact.lower()
    return Ok([]) when with_parents(selected) |> all { |path| occurrences(folded, path.lower()) == occurrences(exact, path) }
  }
  let paths = with_parents([name for name in listed.split("\0") if name != ""])
  let folded = paths.join(separator: "\0").lower().split("\0")
  return Ok([]) when folded.to_set().len() == paths.len()
  var spellings: Map[Int] = {}
  for key in folded { spellings[key] = (spellings.get(key) ?? 0) + 1 }
  let ours = [path.lower() for path in with_parents(selected)].to_set()
  Ok([f"{path}: case conflict" for path in paths |> sort() if path.lower() in ours and (spellings.get(path.lower()) ?? 0) > 1])
}

pure is_malformed(name: Str, text: Str) -> Bool {
  if JSON_NAME.matches(name) {
    json.decode(text) is Err(_)
  } else if TOML_NAME.matches(name) {
    toml.decode(text) is Err(_)
  } else {
    YAML_NAME.matches(name) and yaml.decode(text) is Err(_)
  }
}

proc read_file(root: Path, name: Str) -> Result[Read, Error] {
  return Ok(Read([], 0)) when BINARY_NAME.matches(name)
  let text = (root / "tree" / name).read_bytes()?.decode_lossy()
  var problems = []
  problems += [f"{name}: private key"] when HEADER.matches(text)
  problems += [f"{name}: malformed"] when is_malformed(name, text)
  Ok(Read(problems:, size: text.byte_len()))
}

cli main(root: Path) {
  let selected = [name for name in (root / "selected").read_bytes()?.decode_lossy().split("\0") if name != "" and !EXCLUDED.matches(name)]
  let files = selected |> par-map(jobs: 8) { |name| read_file(root, name)? } |> collect()
  let problems = [line for file in files for line in file.problems] + case_conflicts(root, selected)?
  for line in problems { print $line }
  print f"{selected.len()} files, {files |> map .size |> sum()} bytes, {problems.len()} problems"
}
