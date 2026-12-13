# begin example
pure width(field: Str) -> Int {
  # A failed conversion fails the call, as in a proc.
  let columns = field as Int
  columns * 2
}

pure width_or(field: Str, fallback: Int) -> Int {
  field.parse_int() ?? fallback
}
# end example

print f"{width("4")} {width_or("x", 80)}"
