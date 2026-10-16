use typing-capability-import-int as integer
use typing-capability-import-text as text

let integer_value: Int = integer.value
let integer_name: Int = integer.name
let text_value: Str = text.value
let text_name: Str = text.name
assert integer_value == 42
assert integer_name == 7
assert text_value == "demo"
assert text_name == "demo"
print $integer_value
print $integer_name
print $text_value
print $text_name
