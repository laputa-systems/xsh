use typing-capability-import-text as text
use typing-capability-import-int as integer

let text_value: Str = text.value
let text_name: Str = text.name
let integer_value: Int = integer.value
let integer_name: Int = integer.name
assert text_value == "demo"
assert text_name == "demo"
assert integer_value == 42
assert integer_name == 7
print $text_value
print $text_name
print $integer_value
print $integer_name
