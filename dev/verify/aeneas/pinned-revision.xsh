##! Print the single pinned Aeneas revision from a Lake manifest.
##! The shell check compares the actual checkout with this pin before building.

type Manifest = {packages: List[Any]}

cli main(file: Path) [fs, io, error] {
  let manifest = json.decode(file.read_text()?)?.require(Manifest)?
  var aeneas: List[Any] = []
  for package in manifest.packages {
    let name = json.get(package, ["name"])?.require(Str)?
    if name == "aeneas" { aeneas += [package] }
  }

  fail "expected exactly one aeneas package" when aeneas.len() != 1
  let rev = json.get(aeneas[0], ["rev"])?.require(Str)?
  let hex = "0123456789abcdef"
  fail "aeneas revision is not a full lowercase Git SHA-1" when rev.byte_len() != 40 or ! [ch for ch in rev if ch not in hex].is_empty()
  print $rev
}
