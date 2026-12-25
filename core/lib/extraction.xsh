##! Keeps archive members inside the directory they are extracted into.
use gnu

## Fail when creating or changing `member` below `root` would go through a
## symbolic link. Parent directories must not be links; `leaf` also covers the
## member itself, for callers that would follow a link of that name.
export proc confine(root: FsRoot, member: Path, leaf: Bool) [fs] -> Result[Unit, Error] {
  let parts = member.normalize().components()
  var reached = p"."
  for index in range(if leaf { parts.len() } else { parts.len() - 1 }) {
    reached = fp"{reached}/{parts[index]}"
    let relative = reached.require(RelPath) ?? { |failure| return Err(failure) }
    match root.stat(relative) {
      Ok(info) => {
        return Err(error.failure(f"{reached.normalize()} is a symbolic link")) when info.kind == "symlink"
      }
      Err(failure) => {
        return Ok() when gnu.errno(failure) == 2
        return Err(failure)
      }
    }
  }
  Ok()
}
