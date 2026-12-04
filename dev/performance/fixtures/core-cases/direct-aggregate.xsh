cli main(input: Path) {
  var count = 0
  var total = 0
  var groups: Map[Int] = {}

  for line in input.lines()? {
    let fields = line.fields()
    let value = fields[1].parse_int()?
    let group_key = fields[2]
    count += 1
    total += value
    groups[group_key] = (groups.get(group_key) ?? 0) + 1
  }

  print f"{count} {total} {groups.get("0") ?? 0} {groups.get("12") ?? 0}"
}
