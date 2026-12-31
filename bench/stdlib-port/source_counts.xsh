use stdlib.git
use stdlib.source_count as counts

# The JSON slice of Stuff's dashboard at 10cd2622b. The independent totals
# come from loc 3f27e2ae revisions --no-config --output json-compact TREE.
let root = env.path("STUFF_ROOT")?
let tree = git.tree(root, "286afc1ee18f71ad597df6da1e6c67f16386f648")?
assert tree.undecodable.is_empty()
let ids = collect {
  for item in tree.entries {
    continue unless item.kind == .Blob and item.path.ends_with(".json")
    let parts = item.path.split("/")
    continue when parts |> any .starts_with(".")
    continue when parts[-1] in ["package-lock.json", "packages.lock.json", "shrinkwrap.json"]
    yield item.object_id
  }
}
let sizes = git.blob_sizes(root, ids)?
var batch: List[Str] = []
var size = 0
var code = 0
var blank = 0
var bytes_total = 0
for index, id in ids {
  batch += [id]
  size += sizes.get(id)?
  continue when size < 6000000 and index + 1 < ids.len()
  let data = git.read_blobs(root, batch)?
  for key in batch {
    let file = data.get(key)?
    let lines = counts.plain(file)
    code += lines.code
    blank += lines.blank
    bytes_total += file.len()
  }
  size = 0
  batch = []
}
assert ids.len() == 718
assert bytes_total == 56662701
assert code == 1918555
assert blank == 0
print (json.encode({file_count: ids.len(), bytes: bytes_total, code: code, blank: blank})?)
