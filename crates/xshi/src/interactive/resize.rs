//! Where the prompt went when the terminal changed its size.
//!
//! What stands above the prompt belongs to the user, so only the prompt and the
//! line being typed are drawn again. They have to be found first: the cursor is
//! still in them, but how many rows they begin above it depends on the
//! terminal. Some keep every row and cut it at the new width, others wrap the
//! text again. A third kind knows the prompt by its marks, and empties its rows
//! for the shell to draw again: they stay as many as they were. The kinds
//! differ in the column that the cursor ends up in, which the terminal tells
//! when asked.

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
/// and `wraps` what is known of it: whether it wraps the prompt again, or
/// leaves it as many rows as it had. In doubt the smaller distance counts: a row
/// of the old prompt that stays is less harm than a row of output that goes.
pub fn rows_above(
    kept: Place,
    wrapped: Place,
    new_cols: u16,
    column: Option<u16>,
    wraps: &mut Option<bool>,
) -> u16 {
    let last = new_cols.saturating_sub(1);
    let cut = kept.col.min(last);
    // An emptied prompt has the cursor at the start of its row.
    let as_many_rows = |column: u16| column == cut || column == 0;
    let found = column.and_then(|column| wrapped_rows(wrapped, new_cols, column));
    let wrapped_row = found.unwrap_or(wrapped.row);
    if let Some(column) = column {
        let is_wrapped = found.is_some();
        if is_wrapped != as_many_rows(column) {
            *wraps = Some(is_wrapped);
        }
    }
    match wraps {
        Some(true) => wrapped_row,
        Some(false) => kept.row,
        None => kept.row.min(wrapped_row),
    }
}

/// The rows from the beginning of the prompt to a cursor that a terminal which
/// wraps text again shows in `column`, or nothing when it can't be there.
pub fn wrapped_rows(wrapped: Place, cols: u16, column: u16) -> Option<u16> {
    if column == wrapped.col {
        Some(wrapped.row)
    } else if wrapped.col == 0 && wrapped.row > 0 && column == cols.saturating_sub(1) {
        // At the end of a full row the cursor waits in the last column.
        Some(wrapped.row - 1)
    } else {
        None
    }
}

/// Where the prompt is on a screen of tmux, and which of its first rows are
/// above that.
///
/// When tmux wraps the prompt into more rows than fit, the first ones go where
/// only scrolling reaches them, and can't be cleared. A later change of size can
/// bring them back, directly above the prompt.
#[derive(Debug, Default)]
pub struct ScreenPlace {
    /// The columns of each piece above the screen, the oldest first.
    pieces: Vec<u32>,
    /// How many rows are above the screen of the text that still stands as tmux
    /// has wrapped it. They become a piece when the rest is drawn again.
    off: u16,
    /// The row of the screen in which the prompt begins, once known.
    top: Option<u16>,
}

impl ScreenPlace {
    /// Takes over the prompt as tmux has wrapped it, with nothing drawn: `now`
    /// rows, and the cursor `above` rows below the first one and in `row` of the
    /// screen. Returns the region that is on the screen.
    pub fn take_over(&mut self, now: u16, above: u16, cursor: Place) -> RenderedRegion {
        self.off = above.saturating_sub(cursor.row);
        self.top = Some(cursor.row.saturating_sub(above));
        RenderedRegion {
            anchored: true,
            painted_rows: now.saturating_sub(self.off),
            cursor_row: above - self.off,
            cursor_col: cursor.col,
        }
    }

    /// Whether no piece of an earlier drawing is above the screen, which would
    /// have to be cleared when it comes back.
    pub fn is_whole(&self) -> bool {
        self.pieces.is_empty()
    }

    /// Where the cursor is in the whole prompt, when it is there in `region`.
    pub fn whole(&self, region: RenderedRegion) -> Place {
        Place {
            row: region.cursor_row + self.off,
            col: region.cursor_col,
        }
    }

    /// The prompt is drawn again at `cols` columns, from its first row that is
    /// on the screen.
    pub fn drawn_again(&mut self, cols: u16) {
        if self.off > 0 {
            self.add(self.off, cols);
            self.off = 0;
        }
    }

    /// Returns how many rows above the cursor can be cleared, when the prompt
    /// begins `above` rows over it, wrapped at `cols` columns. The cursor
    /// stands `row` rows below the top of the screen.
    pub fn after_resize(&mut self, above: u16, row: u16, cols: u16) -> u16 {
        if above > row {
            self.add(above - row, cols);
            self.top = Some(0);
            return row;
        }
        let cols = u32::from(cols.max(1));
        let mut free = u32::from(row - above);
        let mut back = 0;
        while free > 0 && let Some(piece) = self.pieces.pop() {
            let rows = piece.div_ceil(cols);
            let seen = rows.min(free);
            back += seen;
            free -= seen;
            if seen < rows {
                self.pieces.push((rows - seen) * cols);
            }
        }
        self.top = Some(free as u16);
        above + back as u16
    }

    /// The same when the row of the cursor went off the screen. The prompt had
    /// `before` rows on a screen of `height` rows, and has `now` rows.
    pub fn cursor_went_off(&mut self, before: u16, now: u16, height: u16, cols: u16) {
        // What stood above the prompt went first. Without knowing how much that
        // was, one row is certain.
        let top = self.top.map(|top| top.min(height.saturating_sub(before)));
        let off = top.map_or(1, |top| now.saturating_sub(before).saturating_sub(top).max(1));
        self.add(off, cols);
        self.off = 0;
        self.top = Some(0);
    }

    fn add(&mut self, rows: u16, cols: u16) {
        self.pieces.push(u32::from(rows) * u32::from(cols));
    }
}

/// Whether a terminal wraps the prompt again, as far as that is known before its
/// size has changed once. Only for a cursor that ends up in the same column
/// either way does this decide.
pub fn known_to_wrap(var: impl Fn(&str) -> Option<String>) -> Option<bool> {
    let term = var("TERM").unwrap_or_default();
    if var("TMUX").is_some() {
        return Some(true);
    }
    // GNU screen, the console of Linux and xterm keep their rows.
    if term.starts_with("screen") || term == "linux" || var("XTERM_VERSION").is_some() {
        return Some(false);
    }
    // Ghostty and kitty wrap text again, but empty a prompt that has marks.
    if term.starts_with("xterm-ghostty")
        || term.starts_with("xterm-kitty")
        || var("KITTY_WINDOW_ID").is_some()
        || var("TERM_PROGRAM").is_some_and(|name| name == "ghostty")
    {
        return Some(false);
    }
    let names = [
        "alacritty",
        "foot",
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
    fn rows_that_went_off_the_screen_are_cleared_when_they_come_back() {
        // 75 characters in the first row of a screen of 100 columns.
        let mut screen = ScreenPlace::default();
        // 40 columns: one of the two rows has no room.
        assert_eq!(screen.after_resize(1, 0, 40), 0);
        // 20 columns: two more of the four.
        assert_eq!(screen.after_resize(3, 1, 20), 1);
        assert_eq!(screen.pieces, [40, 40]);
        // 30 columns: one row of the newest piece is seen again.
        assert_eq!(screen.after_resize(2, 3, 30), 3);
        assert_eq!(screen.pieces, [40, 30]);
        // 100 columns: both are, below three rows of output.
        assert_eq!(screen.after_resize(0, 5, 100), 2);
        assert!(screen.pieces.is_empty());
        assert_eq!(screen.top, Some(3));
        // What stands above the prompt otherwise isn't touched.
        assert_eq!(screen.after_resize(1, 6, 40), 1);
        assert!(screen.pieces.is_empty());
    }

    #[test]
    fn a_prompt_that_tmux_wrapped_is_taken_over_as_it_stands() {
        // Four rows, the cursor in the last one, and room for three of them.
        let mut screen = ScreenPlace::default();
        let region = screen.take_over(4, 3, place(2, 15));
        assert_eq!((region.painted_rows, region.cursor_row, region.cursor_col), (3, 2, 15));
        assert_eq!(screen.whole(region), place(3, 15));
        // A wider screen shows all of it, below five rows of output.
        let region = screen.take_over(1, 0, place(5, 75));
        assert_eq!((region.painted_rows, region.cursor_row, screen.top), (1, 0, Some(5)));
        assert!(screen.pieces.is_empty());
        // Drawn again while a row is above the screen, that row is a piece.
        let _ = screen.take_over(4, 3, place(2, 15));
        screen.drawn_again(20);
        assert_eq!(screen.pieces, [20]);
        assert_eq!(screen.after_resize(0, 6, 100), 1);
    }

    #[test]
    fn rows_of_output_are_never_counted_as_the_prompts() {
        // The cursor is at the start of two rows, which became nine. How many
        // rows of output went before them isn't known.
        let mut screen = ScreenPlace::default();
        screen.cursor_went_off(2, 9, 20, 21);
        assert_eq!(screen.pieces, [21]);
        // The screen shows output again as well: only the one row is cleared.
        assert_eq!(screen.after_resize(0, 6, 77), 1);
        assert_eq!(screen.top, Some(5));
        // Five of the next seven rows were output.
        screen.cursor_went_off(2, 9, 20, 21);
        assert_eq!(screen.pieces, [42]);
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
        assert_eq!(wraps, Some(false));
    }

    #[test]
    fn the_first_column_can_mean_an_emptied_prompt_or_a_wrapped_one() {
        // Character 96 begins a row in 32 columns, and one in 48.
        for (kept, old, new) in [(place(1, 16), 80, 32), (place(3, 0), 32, 48), (place(2, 0), 48, 160)] {
            let wrapped = rewrapped(kept, old, new);
            for (known, rows) in [
                (Some(false), kept.row),
                (Some(true), wrapped.row),
                (None, kept.row.min(wrapped.row)),
            ] {
                let mut wraps = known;
                if wrapped.col == 0 {
                    assert_eq!(rows_above(kept, wrapped, new, Some(0), &mut wraps), rows, "{kept:?} {known:?}");
                    assert_eq!(wraps, known);
                } else {
                    assert_eq!(rows_above(kept, wrapped, new, Some(0), &mut wraps), kept.row);
                    assert_eq!(wraps, Some(false));
                }
            }
        }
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
        assert_eq!(known(&[("TERM", "xterm-ghostty")]), Some(false));
        assert_eq!(
            known(&[("TERM", "xterm-256color"), ("TERM_PROGRAM", "ghostty")]),
            Some(false)
        );
        assert_eq!(known(&[("TERM", "xterm-kitty")]), Some(false));
        assert_eq!(
            known(&[("TERM", "xterm-kitty"), ("TMUX", "/tmp/tmux-0/default,1,0")]),
            Some(true)
        );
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
        let mut known = Some(true);
        assert_eq!(rows_above(kept, wrapped, 40, Some(0), &mut known), 2);
        assert_eq!(rows_above(kept, wrapped, 40, Some(39), &mut known), 1);
        let kept = place(1, 20);
        let wrapped = rewrapped(kept, 60, 40);
        assert_eq!(wrapped, place(2, 0));
        assert_eq!(rows_above(kept, wrapped, 40, Some(39), &mut wraps), 1);
    }
}
