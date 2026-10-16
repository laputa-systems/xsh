use typing-capability-import-int as integer
use typing-capability-import-text as text

let integer_value: Int = integer.value
let text_value: Str = text.value
assert integer_value == 42
assert text_value == "demo"
print $integer_value
print $text_value
