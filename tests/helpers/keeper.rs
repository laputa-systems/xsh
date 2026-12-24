//! What the Linux fixture keepers share: replies to the test that owns them.

use std::io::{self, Write};

/// Turns a -1 return into the message for errno.
pub(crate) fn checked(result: i32, operation: &str) -> Result<i32, String> {
    if result < 0 {
        return Err(format!("{operation}: {}", io::Error::last_os_error()));
    }
    Ok(result)
}

/// Writes one reply line.
pub(crate) fn reply(line: &str) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{line}")
        .and_then(|()| stdout.flush())
        .map_err(|error| format!("write reply: {error}"))
}

pub(crate) fn json_string(text: &str) -> String {
    use std::fmt::Write;
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            control if control < ' ' => {
                let _ = write!(quoted, "\\u{:04x}", u32::from(control));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}
