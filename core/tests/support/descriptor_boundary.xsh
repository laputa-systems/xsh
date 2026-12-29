# Runs only in an owned child. The runner keeps its descriptors and cwd.
proc main(...words: List[Bytes]) {
  let mode = words[0] as Str
  match mode {
    "mode" => {
      assert fs.umask()? == 0o600

      unix.redirect_fd(100, p"new", write: true, append: true, mode: 0o600, exact_create_mode: true)
      assert unix.write_fd(100, b"new")? == 3
      unix.close_fd(100)
      unix.redirect_fd(100, p"existing", write: true, append: true, mode: 0o600, exact_create_mode: true)
      assert unix.write_fd(100, b"suffix")? == 6
      unix.close_fd(100)
      unix.redirect_fd(100, p"ordinary", write: true)
      unix.close_fd(100)
    }
    "save" => {
      assert fs.umask()? == 0o022
      let saved = unix.duplicate_fd(2, min_fd: 100)?
      let kept = unix.duplicate_fd(2, min_fd: 100)?
      unix.dup_fd(2, kept)
      assert fp"/proc/self/fd/{saved}".readlink()? == p"/proc/self/fd/2".readlink()?
      assert unix.write_fd(saved, b"saved")? == 5

      let xsh = words[1] as Path
      let fixture = words[2] as Path
      unix.exec(process.command_argv(xsh, [xsh, fixture, p"--", p"observe", fp"{saved}", fp"{kept}"]))
    }
    "observe" => {
      # Check the real kernel fd table after exec, not the evaluator's handles.
      # A second high fd must survive so sweeping all descriptors cannot pass.
      let saved = fp"/proc/self/fd/{words[1] as Str}"
      let kept = fp"/proc/self/fd/{words[2] as Str}"
      assert ! saved.exists(follow_symlinks: false)?
      assert kept.readlink()? == p"/proc/self/fd/2".readlink()?
    }
    "deleted-cwd" => {
      let removed = words[1] as Path
      let actual = p"/proc/self/cwd".readlink()?
      let current = fs.stat(actual)?
      let expected = fs.stat(removed)?
      assert [current.dev, current.ino] == [expected.dev, expected.ino]
      removed.remove()
      assert p"/proc/self/cwd".readlink()? == fp"{actual} (deleted)"
      # No cwd argument: exec must keep the kernel's unlinked directory.
      unix.exec(process.command_argv(words[2] as Path, [word as Path for word in words[3..]]))
    }
    else => { assert false, "unknown descriptor fixture" }
  }
}
