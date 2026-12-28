/// Quote a shell word using the stable ASCII safe set below. Every non-ASCII
/// byte requires quotes; copying slices preserves the original UTF-8.
pub(crate) fn quote(value: &str) -> String {
    if is_safe_shell_word(value, false) {
        return value.to_owned();
    }
    let mut output = String::with_capacity(value.len() + 2);
    push_quoted_word(&mut output, value);
    output
}

fn is_safe_shell_word(value: &str, quote_equals: bool) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|byte| is_safe_shell_word_byte(byte) && !(quote_equals && byte == b'='))
}

fn push_quoted_word(output: &mut String, value: &str) {
    output.push('\'');
    for (index, part) in value.split('\'').enumerate() {
        if index != 0 {
            output.push_str("'\\''");
        }
        output.push_str(part);
    }
    output.push('\'');
}

pub(crate) fn join<'a, T, E>(
    argv: &'a [T],
    text: impl Fn(&'a T) -> Result<&'a str, E>,
) -> Result<String, E> {
    let mut capacity = argv.len().saturating_sub(1);
    for word in argv {
        capacity += text(word)?.len();
    }
    let mut output = String::with_capacity(capacity);
    for (index, word) in argv.iter().enumerate() {
        let word = text(word)?;
        if index != 0 {
            output.push(' ');
        }
        if is_safe_shell_word(word, true) {
            output.push_str(word);
        } else {
            push_quoted_word(&mut output, word);
        }
    }
    Ok(output)
}

fn is_safe_shell_word_byte(byte: u8) -> bool {
    matches!(
        byte,
        b'a'..=b'z'
            | b'A'..=b'Z'
            | b'0'..=b'9'
            | b'_'
            | b'@'
            | b'%'
            | b'+'
            | b'='
            | b':'
            | b','
            | b'.'
            | b'/'
            | b'-'
    )
}
