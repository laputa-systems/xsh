# host-trace {"section": "13.1", "model": {"kind": "source", "source": {"result": "list"}}}
let items: Result[List[Int], Error] = Ok([1, 2])
print f"{json.encode(items |> map { |x| x + 1 })?}"
