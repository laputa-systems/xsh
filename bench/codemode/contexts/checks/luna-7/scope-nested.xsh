tempdir dir {
  fp"{dir}/a".write("1")
  let out = cd (dir) {
    env ({K: "v"}) {
      run.capture --text ls
    }?
  }?
  print out.stdout.trim()
}
