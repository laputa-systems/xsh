##! Keeps archive members inside the directory they are extracted into.
use gnu

## Fail when creating or changing `member` below `root` would reach outside it.
## A parent that is a symbolic link is followed only when it resolves inside
## `root`. `leaf` also refuses a link at the member itself, for callers that
## would follow a link of that name.
export proc confine(root: FsRoot, member: Path, leaf: Bool) [fs] -> Result[Unit, Error] {
  let parts = member.normalize().components()
  var reached = p"."
  for index in range(if leaf { parts.len() } else { parts.len() - 1 }) {
    reached = fp"{reached}/{parts[index]}"
    let relative = reached.require(RelPath) ?? { |failure| return Err(failure) }
    match root.stat(relative) {
      Ok(info) => {
        continue when info.kind != "symlink"
        return Err(error.failure(f"{reached.normalize()} is a symbolic link")) when index == parts.len() - 1
        reached = followed(root, reached) ?? { |failure| return Err(failure) }
      }
      Err(failure) => {
        return Ok() when gnu.errno(failure) == 2
        return Err(failure)
      }
    }
  }
  Ok()
}

# Where `link` leads, as a path below `root` that holds no links.
proc followed(root: FsRoot, link: Path) [fs] -> Result[Path, Error] {
  let host = root.host_path() ?? { |failure| return Err(failure) }
  let base = host.resolve() ?? { |failure| return Err(failure) }
  let target = fp"{base}/{link}".resolve() ?? { |failure|
    return Err(error.failure(f"{link.normalize()} is a symbolic link that cannot be resolved: {gnu.strerror(failure)}"))
  }
  return Err(error.failure(f"{link.normalize()} is a symbolic link out of the destination")) unless target.starts_with(base)
  Ok(target.relative_to(base))
}
