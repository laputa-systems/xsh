# Comprehension and literal lists must be read without copying their rows.
#
# Construction finishes before traversal so the Rust allocation harness can
# subtract one pass from seventeen and isolate the cost of each row read.
proc main() [env, error, io] {
  let sections = env.int("XSH_COMPREHENSION_ROW_SECTIONS", 64)?
  let passes = env.int("XSH_COMPREHENSION_ROW_PASSES", 1)?
  let rows = [[index for index in range(sections)] for _ in range(8)]
  let literal = [[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63]]
  var total = 0
  var pass = 0
  while pass < passes {
    for row in range(8) {
      total = total + rows[row][row % sections]
    }
    total = total + literal[0][pass % 64]
    pass = pass + 1
  }
  print f"{sections} {passes} {total}"
}
