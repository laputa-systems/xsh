cli main(jobs: Int, ...files: List[Path]) {
  let sums = files |> par-map(jobs: jobs) { |file| hash.sha256(file)?.hex() } |> collect()
  for digest in sums { print $digest }
}
