# Building a scalar list literal or comprehension must use dense storage.
#
# mode 0 builds a List[Int] comprehension; mode 1 builds a List[Int?]
# comprehension with every third item null; mode 2 builds a table of rows x
# 40 List[Int?] cells; mode 3 builds a List[Bool] comprehension. The Rust
# allocation harness compares peak memory with the 32-byte-per-element
# LoweredValue vector that plain lists need.
proc main() [env, error, io] {
  let size = env.int("XSH_DENSE_LIST_SIZE", 1000)?
  let mode = env.int("XSH_DENSE_LIST_MODE", 0)?
  if mode == 0 {
    let xs = [index % 7 for index in range(size)]
    print f"{xs.len()}"
  } else if mode == 1 {
    let xs: List[Int?] = [if index % 3 == 0 { null } else { index } for index in range(size)]
    print f"{xs.len()}"
  } else if mode == 2 {
    let width = 40
    let rows: List[List[Int?]] = [[if (row + column) % 3 == 0 { null } else { column } for column in range(width)] for row in range(size)]
    print f"{rows.len() * width}"
  } else if mode == 3 {
    let xs = [index % 2 == 0 for index in range(size)]
    print f"{xs.len()}"
  }
}
