tempdir dir {
  let out = cd (dir) {
    env ({K: "v"}) {
      run.capture --text ls
    }
  }?
  print out.stdout.trim()
}
