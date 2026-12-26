##! A positive closed callable and negative genuine lexical captures.

let captured_base = args[0] as Int

pure captured(n: Int) -> Int { captured_base + n }
pure indirect(n: Int) -> Int { captured(n) + 1 }
pure argument_words() -> List[Str] { args }
pure closed(n: Int) -> Int { n * 2 }

print f"{captured(2)} {indirect(3)} {closed(4)} {argument_words().len()}"
