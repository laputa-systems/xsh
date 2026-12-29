##! Prints the pinned asset of a tool in .github/tools.lock.json as `URL SHA256 SIZE`.
##!
##!     xsh .niceforge/tool-asset.xsh forge aarch64-unknown-linux-musl

exit 2 unless args.len() == 2
let product = args[0]
let triple = args[1]
let tool = json.get(json.read(fp".github/tools.lock.json")?, ["tools", product], {})
let asset = json.get(tool, ["assets", triple], {})
let repository = json.get(tool, ["repository"], "").require(Str)?
let tag = json.get(tool, ["tag"], "").require(Str)?
let name = json.get(asset, ["name"], "").require(Str)?
let digest = json.get(asset, ["sha256"], "").require(Str)?
let size = json.get(asset, ["size"], 0).require(Int)?
exit 1 unless repository != "" and tag != "" and name != "" and digest != ""
print f"https://github.com/{repository}/releases/download/{tag}/{name} {digest} {size}"
