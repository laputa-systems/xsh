use core.lib.columns

test test_columns_are_as_wide_as_their_widest_cell {
  let rows = [["NAME", "SIZE", "WHERE"], ["disk", "9", "/"], ["é", "10240", "/a\n/b"], ["", "1", ""]]
  assert columns.aligned(rows, [0, 2]) == ["NAME  SIZE WHERE", "disk     9 /", "é    10240 /a\n           /b", "         1"]
  assert columns.aligned([["A", "B"], ["1", "10"]], []) == ["A  B", "1 10"]
  assert columns.aligned([], []) == []
}
