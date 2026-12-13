type Row = {id: Int, name: Str}
let rows = [Row(id: 1, name: "a"), Row(id: 2, name: "b")]
print (csv.encode(rows, headers: true, columns: ["name", "id"])?.trim())
tempdir dir {
  let src = fp"{dir}/a.txt"
  src.write("x")
  src.rename(to: fp"{dir}/b.txt")?
  print (fp"{dir}/b.txt".exists()?)
}
