use svc

type Local = {name: Str, size: Int, digest: Str}

type Failure = {name: Str, kind: Str}

pure kind_of(error: Error) -> Str {
  match error {
    svc.ServiceError.Timeout {..} => "Timeout"
    svc.ServiceError.Unavailable {..} => "Unavailable"
    svc.ServiceError.RateLimited {..} => "RateLimited"
    svc.ServiceError.NotFound {..} => "NotFound"
    svc.ServiceError.PermissionDenied {..} => "PermissionDenied"
    svc.ServiceError.Invalid {..} => "Invalid"
    svc.ServiceError.Conflict {..} => "Conflict"
    else => "Failed"
  }
}

let release = args[0]

var ex_size: Map[Int] = {}
var ex_digest: Map[Str] = {}
for asset in svc.assets_list(release)? {
  ex_size = ex_size.set(asset.name, asset.size)
  ex_digest = ex_digest.set(asset.name, asset.sha256)
}

var locals: List[Local] = []
for entry in fs.children(p"/work/assets")? {
  if entry.kind == "file" {
    let data = entry.path.read_bytes()?
    locals += [Local(name: entry.name, size: data.len(), digest: data.sha256().hex())]
  }
}

var uploaded: List[Str] = []
var skipped: List[Str] = []
var failed: List[Failure] = []
for asset in locals |> sort-by { |item| item.name } {
  let known = asset.name in ex_size.keys()
  let same_size = (ex_size.get(asset.name) ?? -1) == asset.size
  let same_digest = (ex_digest.get(asset.name) ?? "") == asset.digest
  if known and same_size and same_digest {
    skipped += [asset.name]
    continue
  }

  match svc.assets_upload(release, asset.name, asset.size, asset.digest) {
    Ok(_) => {
      uploaded += [asset.name]
    }
    Err(error) => {
      failed += [Failure(name: asset.name, kind: kind_of(error))]
      break
    }
  }
}

var published = false
if failed.is_empty() {
  let _ = svc.releases_publish(release)?
  published = true
}

let text = json.encode({uploaded: uploaded, skipped: skipped, failed: failed, published: published})?
print $text
if ! failed.is_empty() {
  exit 4
}
