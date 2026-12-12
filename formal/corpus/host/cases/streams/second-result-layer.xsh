# host-trace {"section": "13.1", "model": {"kind": "source", "source": {"result": {"result": "list"}}}}
let items: Result[Result[List[Int], Error], Error] = Ok(Ok([1]))
let count = items |> count()
