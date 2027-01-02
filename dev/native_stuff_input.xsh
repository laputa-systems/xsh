##! Exact real consumer checkout identity shared by native gates.
use performance.measure

## Exact Stuff revision used by both qualification paths.
export const REVISION = "47be2c7c87abc2903bcb57471e8f65206eb3ee23"

## Run a read-only identity command and require clean, successful output.
export proc output(argv: List[Str], root: Path, scratch: Path) [fs, process, env, time, error] -> Result[Str, Error] {
  let result = measure.launch(argv, root, {LC_ALL: "C"}, [], 30s, scratch)?
  guard result.status == 0 and result.stderr.is_empty() else { fail f"{argv[0]} identity check failed: {result.stderr.utf8() ?? "<bytes>"}" }
  (result.stdout as Str).trim()
}

## Require a clean canonical checkout and exact pinned file identities.
export proc verify(stuff: Path, root: Path, scratch: Path) [fs, process, env, time, error] {
  let git = ["git", "-c", f"safe.directory={stuff}", "-C", stuff.display()]
  guard fs.stat(stuff, follow_symlinks: false)?.kind == "dir" and
    stuff.resolve()? == stuff and
    output([@git, "rev-parse", "--show-toplevel"], root, scratch)? == stuff.display() and
    output([@git, "rev-parse", "HEAD"], root, scratch)? == REVISION and
    output([@git, "status", "--porcelain=v1", "--untracked-files=all", "--ignored"], root, scratch)? == "" else {
    fail "real Stuff qualification requires an exact clean pinned checkout"
  }
  for row in [
    {path: "xsh/ci/path_filter.xsh", blob: "f372e11d784dd3c83f1b70132b493702dbf42ad5", size: "20740", sha: "1c3ccefb776bc1cfdf48624a7e849b1351028c0083f41f90e5a9eccbb72a401f"},
    {path: "xsht-config.ini", blob: "19817f05405b6091616ffb233c646dbde7a2f230", size: "9527", sha: "3b75a493f8a704636d167436289fa250a284815f6624820aaf73f28f96df2d2c"},
    {path: ".github/ci-changed-paths.txt", blob: "0f2e19cf77d344c20f18f1889641383a6f1219e5", size: "2646", sha: "8cb3f89231df299c59e6f7dd6ca671956fd534f39ca6344ca574a7bec18f83eb"},
  ] {
    let file = fp"{stuff}/{row.path}"
    guard fs.stat(file, follow_symlinks: false)?.kind == "file" and file.resolve()? == file and
      output([@git, "rev-parse", f"{REVISION}:{row.path}"], root, scratch)? == row.blob and
      output([@git, "cat-file", "-s", row.blob], root, scratch)? == row.size and
      measure.sha256_file(file)? == row.sha else { fail f"real Stuff pin differs: {row.path}" }
  }
}

