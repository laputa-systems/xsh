##! Reports that people read in a terminal, with every column as wide as its widest cell.

pure spaces(count: Int) -> Str {
  [" " for _ in range(count)].join("")
}

## ROWS as lines with one space between columns. The columns in LEFT start at
## the left, and all others end at the right, as numbers do. Further lines of a
## cell in the last column stand below its first.
export pure aligned(rows: List[List[Str]], left: List[Int]) -> List[Str] {
  return [] when rows.is_empty()
  let last = rows[0].len() - 1
  let widths = collect {
    for index in range(last + 1) {
      let sizes = [row[index].count_chars() for row in rows] |> sort
      yield sizes[-1]
    }
  }
  var indent = 0
  for index in range(last) { indent += widths[index] + 1 }
  collect {
    for row in rows {
      let cells = collect {
        for index in range(last + 1) {
          let text = row[index]
          let gap = spaces(widths[index] - text.count_chars())
          yield if index in left { f"{text}{gap}" } else { f"{gap}{text}" }
        }
      }
      yield cells.join(" ").trim_end().replace("\n", with: f"\n{spaces(indent)}")
    }
  }
}
