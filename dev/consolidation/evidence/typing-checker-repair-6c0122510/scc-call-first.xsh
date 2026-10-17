let answer: Int = first(1)
pure first(value) -> Int { second(value) }
pure second(value) -> Int { first(value) }
