##! Native floor: the bounded path hasher over the same regular files.

cli main(...files: List[Path]) {
  for file in files {
    let digest = hash.sha256(file)?.hex()
    print $digest
  }
}
