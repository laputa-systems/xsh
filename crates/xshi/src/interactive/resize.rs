//! Where the prompt went when the terminal changed its size.
//!
//! What stands above the prompt belongs to the user, so only the prompt and the
//! line being typed are drawn again. They have to be found first: the cursor is
//! still in them, but how many rows they begin above it depends on the
//! terminal. Some keep every row and cut it at the new width, others wrap the
//! text again. The two differ in the column that the cursor ends up in, which
//! the terminal tells when asked.

use super::render::RenderedRegion;

/// A cursor inside the prompt region: rows below its first one, and the column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub row: u16,
    pub col: u16,
}

impl From<RenderedRegion> for Place {
    fn from(region: RenderedRegion) -> Self {
        Self {
            row: region.cursor_row,
            col: region.cursor_col,
        }
    }
}

/// Where `old` is after a text of rows `old_cols` wide is wrapped again.
pub fn rewrapped(old: Place, old_cols: u16, new_cols: u16) -> Place {
    let offset = u32::from(old.row) * u32::from(old_cols) + u32::from(old.col);
    let cols = u32::from(new_cols.max(1));
    Place {
        row: (offset / cols) as u16,
        col: (offset % cols) as u16,
    }
}

/// How far above the cursor the region begins now.
///
/// `kept` is the cursor as it was drawn and `wrapped` where a terminal that
/// wraps the text again has moved it. `column` is what the terminal reports,
/// and `wraps` what earlier size changes have shown of it. In doubt the smaller
/// distance counts: a row of the old prompt that stays is less harm than a row
/// of output that goes.
pub fn rows_above(
    kept: Place,
    wrapped: Place,
    new_cols: u16,
    column: Option<u16>,
    wraps: &mut Option<bool>,
) -> u16 {
    let last = new_cols.saturating_sub(1);
    let cut = kept.col.min(last);
    if let Some(column) = column {
        // At the end of a full row the cursor waits in the last column.
        let waits = wrapped.col == 0 && wrapped.row > 0 && column == last;
        let is_wrapped = column == wrapped.col || waits;
        if is_wrapped != (column == cut) {
            *wraps = Some(is_wrapped);
            return if waits && is_wrapped {
                wrapped.row - 1
            } else if is_wrapped {
                wrapped.row
            } else {
                kept.row
            };
        }
        // A terminal that knows the prompt by its marks wipes it for the shell
        // to draw again, and leaves the cursor at the start of its row.
        if column == 0 && !is_wrapped {
            return kept.row;
        }
    }
    match wraps {
        Some(true) => wrapped.row,
        Some(false) => kept.row,
        None => kept.row.min(wrapped.row),
    }
}

/// What is known of a terminal before its size has changed once. Only for a
/// cursor that ends up in the same column either way does this decide.
pub fn known_to_wrap(var: impl Fn(&str) -> Option<String>) -> Option<bool> {
    let term = var("TERM").unwrap_or_default();
    if var("TMUX").is_some() {
        return Some(true);
    }
    // GNU screen, the console of Linux and xterm keep their rows.
    if term.starts_with("screen") || term == "linux" || var("XTERM_VERSION").is_some() {
        return Some(false);
    }
    let names = [
        "alacritty",
        "foot",
        "xterm-ghostty",
        "xterm-kitty",
        "wezterm",
        "contour",
    ];
    let marks = [
        "VTE_VERSION",
        "KONSOLE_VERSION",
        "TERM_PROGRAM",
        "WT_SESSION",
    ];
    let wraps = names.iter().any(|name| term.starts_with(name))
        || marks.iter().any(|name| var(name).is_some());
    wraps.then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(row: u16, col: u16) -> Place {
        Place { row, col }
    }

    #[test]
    fn text_is_wrapped_at_the_new_width() {
        assert_eq!(rewrapped(place(0, 99), 160, 80), place(1, 19));
        assert_eq!(rewrapped(place(1, 20), 80, 160), place(0, 100));
        assert_eq!(rewrapped(place(2, 0), 40, 80), place(1, 0));
        assert_eq!(rewrapped(place(0, 5), 80, 0), place(5, 0));
    }

    #[test]
    fn the_column_tells_what_the_terminal_did() {
        let mut wraps = None;
        let kept = place(0, 99);
        let wrapped = rewrapped(kept, 160, 80);
        assert_eq!(rows_above(kept, wrapped, 80, Some(19), &mut wraps), 1);
        assert_eq!(wraps, Some(true));
        assert_eq!(rows_above(kept, wrapped, 80, Some(79), &mut wraps), 0);
        assert_eq!(wraps, Some(false));
    }

    #[test]
    fn the_same_column_is_settled_by_what_was_seen_before() {
        // 170 characters in 160 columns end in column 10 of both widths.
        let kept = place(1, 10);
        let wrapped = rewrapped(kept, 160, 80);
        assert_eq!(wrapped, place(2, 10));
        for (seen, rows) in [(None, 1), (Some(true), 2), (Some(false), 1)] {
            let mut wraps = seen;
            assert_eq!(rows_above(kept, wrapped, 80, Some(10), &mut wraps), rows);
            assert_eq!(rows_above(kept, wrapped, 80, None, &mut wraps), rows);
            assert_eq!(wraps, seen);
        }
    }

    #[test]
    fn a_prompt_that_the_terminal_wiped_is_as_many_rows_long_as_before() {
        let kept = place(2, 13);
        let wrapped = rewrapped(kept, 30, 90);
        assert_eq!(wrapped, place(0, 73));
        let mut wraps = Some(true);
        assert_eq!(rows_above(kept, wrapped, 90, Some(0), &mut wraps), 2);
        assert_eq!(wraps, Some(true));
    }

    #[test]
    fn known_terminals_are_told_by_their_environment() {
        let known = |vars: &[(&str, &str)]| {
            known_to_wrap(|name| {
                vars.iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            })
        };
        assert_eq!(known(&[("TERM", "xterm-ghostty")]), Some(true));
        assert_eq!(known(&[("TERM", "foot-extra")]), Some(true));
        assert_eq!(
            known(&[("TERM", "xterm-256color"), ("VTE_VERSION", "7600")]),
            Some(true)
        );
        assert_eq!(
            known(&[
                ("TERM", "screen-256color"),
                ("TMUX", "/tmp/tmux-0/default,1,0")
            ]),
            Some(true)
        );
        assert_eq!(
            known(&[("TERM", "screen"), ("VTE_VERSION", "7600")]),
            Some(false)
        );
        assert_eq!(known(&[("TERM", "linux")]), Some(false));
        assert_eq!(known(&[("TERM", "xterm-256color")]), None);
        assert_eq!(known(&[]), None);
    }

    #[test]
    fn a_cursor_behind_a_full_row_waits_in_its_last_column() {
        let mut wraps = None;
        let kept = place(0, 80);
        let wrapped = rewrapped(kept, 100, 40);
        assert_eq!(wrapped, place(2, 0));
        // Column 39 is also where a cut row leaves the cursor, so nothing is settled.
        assert_eq!(rows_above(kept, wrapped, 40, Some(39), &mut wraps), 0);
        assert_eq!(rows_above(kept, wrapped, 40, Some(0), &mut wraps), 2);
        let kept = place(1, 20);
        let wrapped = rewrapped(kept, 60, 40);
        assert_eq!(wrapped, place(2, 0));
        assert_eq!(rows_above(kept, wrapped, 40, Some(39), &mut wraps), 1);
    }
}
