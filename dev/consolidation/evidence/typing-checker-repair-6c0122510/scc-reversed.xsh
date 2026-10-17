pure second(value) -> Int { first(value) }
pure first(value) -> Int { second(value) }
let answer: Int = first(1)
