/// Quote a shell word using the stable ASCII safe set below. Every non-ASCII
/// byte requires quotes; character iteration preserves the original UTF-8
/// while escaping apostrophes inside those quotes.
pub(crate) fn quote(value: &str) -> String {
    quote_word(value, false)
}

fn quote_word(value: &str, command_position_safe: bool) -> String {
    if value.is_empty() {
        return "''".to_string();
    }
    if value
        .bytes()
        .all(|byte| is_safe_shell_word_byte(byte) && !(command_position_safe && byte == b'='))
    {
        return value.to_string();
    }

    let mut output = String::from("'");
    for ch in value.chars() {
        if ch == '\'' {
            output.push_str("'\\''");
        } else {
            output.push(ch);
        }
    }
    output.push('\'');
    output
}

pub(crate) fn join(argv: &[String]) -> String {
    argv.iter()
        .map(|word| quote_word(word, true))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Split text like Python's default POSIX-mode shlex.split: quotes and escapes,
/// but no comments, expansion, operator recognition, or command execution.
pub(crate) fn split(text: &str) -> Result<Vec<String>, &'static str> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = None;
    let mut active = false;
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        match (quoted, ch) {
            (Some(mark), ch) if mark == ch => quoted = None,
            (Some('"'), '\\') => {
                let following = chars.next().ok_or("trailing escape")?;
                if !matches!(following, '"' | '\\') {
                    word.push('\\');
                }
                word.push(following);
            }
            (Some(_), ch) => word.push(ch),
            (None, '\'' | '"') => {
                quoted = Some(ch);
                active = true;
            }
            (None, '\\') => {
                word.push(chars.next().ok_or("trailing escape")?);
                active = true;
            }
            (None, ' ' | '\t' | '\r' | '\n') => {
                if active {
                    words.push(std::mem::take(&mut word));
                    active = false;
                }
            }
            (None, ch) => {
                word.push(ch);
                active = true;
            }
        }
    }
    if quoted.is_some() {
        return Err("unterminated quote");
    }
    if active {
        words.push(word);
    }
    Ok(words)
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
