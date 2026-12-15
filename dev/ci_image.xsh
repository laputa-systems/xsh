##! Validate the checked-in Linux test image lock before using it.

## Return the image only when the checked-in Dockerfile matches its lock.
export proc pinned_image(root: Path) [fs, error] -> Result[Str, Error] {
  let lock = fp"{root}/dev/images.lock".read_lines()?
  let dockerfile = fp"{root}/Dockerfile.test"
  guard dockerfile.exists() else { return Err(error.failure(f"{dockerfile}: No such file or directory")) }
  guard lock.len() == 2 and lock[0] != "" and hash.sha256(dockerfile)?.hex() == lock[1] else {
    return Err(error.failure("stale image lock: run cargo dev image build, publish the layout, and repin dev/images.lock"))
  }
  lock[0]
}

proc main() [fs, error, io] {
  match pinned_image(fs.cwd()?) {
    Ok(image) => print $image
    Err(error) => {
      eprint $error.message
      exit 1
    }
  }
}
