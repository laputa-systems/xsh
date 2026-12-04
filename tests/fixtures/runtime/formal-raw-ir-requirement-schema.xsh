type Row[T] = {value: Int}
type Callbacks = {run: pure(value: List[Row[Int]]) -> Row[Str]}
type Plugin = module { export let callbacks: Callbacks }
let raw: Any = null
let checked = raw.require(Plugin)
pure consume(callback: pure(value: List[Row[Int]]) -> Int) -> Int { callback([]) }
pure count(value: List[Row[Int]]) -> Int { let _ = value; 0 }
let result = consume(count)
