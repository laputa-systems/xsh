# host-trace {"section": "10.1", "model": {"head": "other", "next": "pipe"}}
proc show(items: List[Int]) [error] {
  items |> each { |item| print $item }
}

show([1, 2])
