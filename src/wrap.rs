//! Word wrapping on styled cells, so colours in the message survive wrapping.

use crate::ansi::{Cell, Row, row_width};

fn is_space(c: &Cell) -> bool {
    c.ch == ' '
}

/// Wrap each row to at most `width` columns. Breaks at spaces where possible,
/// hard-breaks words that are longer than a line, and keeps the indentation
/// of an indented line on its continuation lines.
pub fn wrap(rows: Vec<Row>, width: usize) -> Vec<Row> {
    let width = width.max(1);
    let mut out = Vec::new();
    for row in rows {
        if row_width(&row) <= width {
            out.push(row);
            continue;
        }
        let mut indent = row.iter().take_while(|c| is_space(c)).count();
        if indent * 2 > width {
            indent = 0;
        }
        let mut rest: &[Cell] = &row[row.iter().take_while(|c| is_space(c)).count()..];
        let avail = width - indent;
        while !rest.is_empty() {
            // Largest prefix that fits.
            let (mut fit, mut w) = (0, 0);
            while fit < rest.len() && w + rest[fit].width() <= avail {
                w += rest[fit].width();
                fit += 1;
            }
            let cut = if fit == rest.len() || is_space(&rest[fit]) {
                fit
            } else {
                match rest[..fit].iter().rposition(is_space) {
                    Some(p) if p > 0 => p,
                    _ => fit.max(1),
                }
            };
            let mut line: Row = std::iter::repeat_n(Cell::plain(' '), indent).collect();
            let mut end = cut;
            while end > 0 && is_space(&rest[end - 1]) {
                end -= 1;
            }
            line.extend_from_slice(&rest[..end]);
            out.push(line);
            rest = &rest[cut..];
            let skip = rest.iter().take_while(|c| is_space(c)).count();
            rest = &rest[skip..];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansi::{ColorMode, emit, plain_row};

    fn w(s: &str, n: usize) -> String {
        emit(&wrap(vec![plain_row(s)], n), ColorMode::None, None)
    }

    #[test]
    fn wraps_at_spaces() {
        assert_eq!(w("the quick brown fox", 10), "the quick\nbrown fox\n");
    }

    #[test]
    fn hard_breaks_long_words() {
        assert_eq!(w("abcdefghij", 4), "abcd\nefgh\nij\n");
    }

    #[test]
    fn keeps_indent() {
        assert_eq!(w("  one two three", 9), "  one two\n  three\n");
    }

    #[test]
    fn wide_chars_count_double() {
        assert_eq!(w("日本語日本語", 6), "日本語\n日本語\n");
    }
}
