##! Physical line counts for classified source files.

## Counts partition the physical lines of one source or a collection.
export type Lines = {total: Int, code: Int, comment: Int, blank: Int, shebang: Int}

pure blank_line(data: Bytes, start: Int, end: Int) -> Bool {
  for index in range(start, end) {
    return false when (data.byte_at(index) ?? -1) not in [9, 11, 12, 13, 32]
  }
  true
}

## Count a preselected byte-oriented source without comment or shebang syntax,
## such as JSON. Strip a leading UTF-8 BOM and count a final unterminated line.
export pure plain(data: Bytes) -> Lines {
  var start = if data.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 }
  var blank = 0
  var total = 0
  while start < data.len() {
    let end = data.find(b"\n", start:) ?? data.len()
    if blank_line(data, start, end) { blank += 1 }
    total += 1
    start = end + 1
  }
  Lines(total:, code: total - blank, comment: 0, blank:, shebang: 0)
}
