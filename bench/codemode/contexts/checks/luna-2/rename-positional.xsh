tempdir dir {
  let src = fp"{dir}/a.txt"
  src.write("x")
  src.rename(fp"{dir}/b.txt")?
}
