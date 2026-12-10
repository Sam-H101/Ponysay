//! ANSI escape parsing and a styled cell grid.
//!
//! Pony files are text with embedded SGR colour escapes. Instead of juggling
//! raw escape strings (as the original implementation did with its colour
//! stack), everything is parsed into [`Cell`]s that carry their own
//! [`Style`], which makes splicing a balloon into the art trivial and lets
//! the output stage decide how colours are encoded.

use crate::width::char_width;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    #[default]
    Default,
    /// One of the 16 theme-dependent colours.
    Ansi(u8),
    /// xterm 256-colour palette index.
    Indexed(u8),
    Rgb(u8, u8, u8),
}

pub const BOLD: u8 = 1;
pub const DIM: u8 = 1 << 1;
pub const ITALIC: u8 = 1 << 2;
pub const UNDERLINE: u8 = 1 << 3;
pub const BLINK: u8 = 1 << 4;
pub const REVERSE: u8 = 1 << 5;
pub const STRIKE: u8 = 1 << 6;

const ATTR_CODES: [(u8, u8); 7] = [
    (BOLD, 1),
    (DIM, 2),
    (ITALIC, 3),
    (UNDERLINE, 4),
    (BLINK, 5),
    (REVERSE, 7),
    (STRIKE, 9),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub attrs: u8,
}

impl Style {
    /// Apply the parameters of an SGR sequence (the part between `ESC[` and `m`).
    pub fn apply_sgr(&mut self, params: &str) {
        let nums: Vec<u32> = params
            .split([';', ':'])
            .map(|p| p.parse().unwrap_or(0))
            .collect();
        let mut i = 0;
        while i < nums.len() {
            let n = nums[i];
            i += 1;
            match n {
                0 => *self = Style::default(),
                1 => self.attrs |= BOLD,
                2 => self.attrs |= DIM,
                3 => self.attrs |= ITALIC,
                4 => self.attrs |= UNDERLINE,
                5 | 6 => self.attrs |= BLINK,
                7 => self.attrs |= REVERSE,
                9 => self.attrs |= STRIKE,
                21 | 22 => self.attrs &= !(BOLD | DIM),
                23 => self.attrs &= !ITALIC,
                24 => self.attrs &= !UNDERLINE,
                25 => self.attrs &= !BLINK,
                27 => self.attrs &= !REVERSE,
                29 => self.attrs &= !STRIKE,
                30..=37 => self.fg = Color::Ansi((n - 30) as u8),
                39 => self.fg = Color::Default,
                40..=47 => self.bg = Color::Ansi((n - 40) as u8),
                49 => self.bg = Color::Default,
                90..=97 => self.fg = Color::Ansi((n - 90 + 8) as u8),
                100..=107 => self.bg = Color::Ansi((n - 100 + 8) as u8),
                38 | 48 => {
                    let color = match nums.get(i) {
                        Some(5) => {
                            let c = nums.get(i + 1).map(|&v| Color::Indexed(v as u8));
                            i += 2;
                            c
                        }
                        Some(2) => {
                            let c = (nums.len() >= i + 4).then(|| {
                                Color::Rgb(nums[i + 1] as u8, nums[i + 2] as u8, nums[i + 3] as u8)
                            });
                            i += 4;
                            c
                        }
                        _ => None,
                    };
                    if let Some(c) = color {
                        if n == 38 { self.fg = c } else { self.bg = c }
                    }
                }
                _ => {}
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub style: Style,
}

impl Cell {
    pub fn plain(ch: char) -> Self {
        Cell { ch, style: Style::default() }
    }
    pub fn width(&self) -> usize {
        char_width(self.ch)
    }
}

pub type Row = Vec<Cell>;

pub fn row_width(row: &[Cell]) -> usize {
    row.iter().map(Cell::width).sum()
}

pub fn plain_row(s: &str) -> Row {
    s.chars().map(Cell::plain).collect()
}

/// Result of scanning one escape sequence.
pub struct Escape {
    /// Index just past the sequence.
    pub end: usize,
    /// SGR parameters if the sequence was `ESC [ ... m`.
    pub sgr: Option<String>,
}

/// Scan the escape sequence starting at `chars[start]` (which must be ESC).
/// Non-SGR sequences are recognised only so they can be skipped.
pub fn scan_escape(chars: &[char], start: usize) -> Escape {
    let n = chars.len();
    let mut i = start + 1;
    if i >= n {
        return Escape { end: n, sgr: None };
    }
    match chars[i] {
        '[' => {
            i += 1;
            let begin = i;
            while i < n {
                let c = chars[i];
                i += 1;
                if ('\u{40}'..='\u{7e}').contains(&c) {
                    let sgr = (c == 'm').then(|| chars[begin..i - 1].iter().collect());
                    return Escape { end: i, sgr };
                }
            }
            Escape { end: n, sgr: None }
        }
        ']' => {
            i += 1;
            // Linux VT palette sequence: ESC ] P nrrggbb (no terminator).
            if i < n && chars[i] == 'P' {
                return Escape { end: (i + 8).min(n), sgr: None };
            }
            while i < n {
                match chars[i] {
                    '\u{7}' => return Escape { end: i + 1, sgr: None },
                    '\u{1b}' => return Escape { end: (i + 2).min(n), sgr: None },
                    _ => i += 1,
                }
            }
            Escape { end: n, sgr: None }
        }
        _ => Escape { end: i + 1, sgr: None },
    }
}

/// Parse text (possibly containing SGR escapes and tabs) into rows of cells.
/// `style` carries over between calls so colours can span lines.
pub fn parse_text(text: &str, style: &mut Style) -> Vec<Row> {
    let chars: Vec<char> = text.chars().collect();
    let mut rows = vec![Row::new()];
    let mut col = 0;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\u{1b}' => {
                let esc = scan_escape(&chars, i);
                if let Some(p) = esc.sgr {
                    style.apply_sgr(&p);
                }
                i = esc.end;
                continue;
            }
            '\n' => {
                rows.push(Row::new());
                col = 0;
            }
            '\t' => {
                let n = 8 - (col & 7);
                let row = rows.last_mut().unwrap();
                row.extend(std::iter::repeat_n(Cell { ch: ' ', style: *style }, n));
                col += n;
            }
            '\r' => {}
            _ => {
                rows.last_mut().unwrap().push(Cell { ch: c, style: *style });
                col += char_width(c);
            }
        }
        i += 1;
    }
    rows
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    /// No escape sequences at all.
    None,
    /// Emit the palette indices the art was drawn with.
    Indexed,
    /// Emit 24-bit colour; palette indices 16–255 are resolved to fixed RGB.
    TrueColor,
}

/// RGB value of an xterm palette index in the fixed (16–255) range.
pub fn xterm_rgb(n: u8) -> (u8, u8, u8) {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    if n >= 232 {
        let v = 8 + 10 * (n - 232);
        (v, v, v)
    } else {
        let n = n.saturating_sub(16);
        (LEVELS[(n / 36) as usize], LEVELS[(n / 6 % 6) as usize], LEVELS[(n % 6) as usize])
    }
}

/// Nearest xterm palette index (16–255) for an RGB colour.
fn nearest_indexed(r: u8, g: u8, b: u8) -> u8 {
    let dist = |n: u8| {
        let (x, y, z) = xterm_rgb(n);
        let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
        d(r, x) + d(g, y) + d(b, z)
    };
    (16..=255u8).min_by_key(|&n| dist(n)).unwrap()
}

fn push_color(codes: &mut Vec<String>, color: Color, background: bool, mode: ColorMode) {
    let (base, bright, ext) = if background { (40, 100, 48) } else { (30, 90, 38) };
    match color {
        Color::Default => codes.push((base + 9).to_string()),
        Color::Ansi(n) if n < 8 => codes.push((base + n as u32).to_string()),
        Color::Ansi(n) => codes.push((bright + (n as u32 & 7)).to_string()),
        Color::Indexed(n) if mode == ColorMode::TrueColor && n >= 16 => {
            let (r, g, b) = xterm_rgb(n);
            codes.push(format!("{ext};2;{r};{g};{b}"));
        }
        Color::Indexed(n) => codes.push(format!("{ext};5;{n}")),
        Color::Rgb(r, g, b) if mode == ColorMode::TrueColor => {
            codes.push(format!("{ext};2;{r};{g};{b}"));
        }
        Color::Rgb(r, g, b) => codes.push(format!("{ext};5;{}", nearest_indexed(r, g, b))),
    }
}

/// Append the shortest SGR sequence that moves the terminal from `from` to `to`.
fn transition(out: &mut String, mut from: Style, to: Style, mode: ColorMode) {
    if from == to {
        return;
    }
    if to == Style::default() {
        out.push_str("\x1b[0m");
        return;
    }
    let mut codes = Vec::new();
    if from.attrs & !to.attrs != 0 {
        codes.push("0".to_string());
        from = Style::default();
    }
    for (bit, code) in ATTR_CODES {
        if to.attrs & bit != 0 && from.attrs & bit == 0 {
            codes.push(code.to_string());
        }
    }
    if from.fg != to.fg {
        push_color(&mut codes, to.fg, false, mode);
    }
    if from.bg != to.bg {
        push_color(&mut codes, to.bg, true, mode);
    }
    out.push_str("\x1b[");
    out.push_str(&codes.join(";"));
    out.push('m');
}

/// Serialise rows to a string, optionally truncating each to `max_width` columns.
pub fn emit(rows: &[Row], mode: ColorMode, max_width: Option<usize>) -> String {
    let mut out = String::new();
    for row in rows {
        // Trailing unstyled blanks carry no information.
        let end = row
            .iter()
            .rposition(|c| !(c.ch == ' ' && c.style.bg == Color::Default && c.style.attrs & (REVERSE | UNDERLINE | STRIKE) == 0))
            .map_or(0, |p| p + 1);
        let mut current = Style::default();
        let mut col = 0;
        for cell in &row[..end] {
            let w = cell.width();
            if max_width.is_some_and(|m| col + w > m) {
                break;
            }
            if mode != ColorMode::None {
                transition(&mut out, current, cell.style, mode);
                current = cell.style;
            }
            out.push(cell.ch);
            col += w;
        }
        if current != Style::default() {
            out.push_str("\x1b[0m");
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sgr_roundtrip() {
        let mut s = Style::default();
        let rows = parse_text("\x1b[48;5;137;38;5;179m▄\x1b[49m▄\x1b[0m x", &mut s);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0].style.bg, Color::Indexed(137));
        assert_eq!(rows[0][0].style.fg, Color::Indexed(179));
        assert_eq!(rows[0][1].style.bg, Color::Default);
        assert_eq!(rows[0][3].style, Style::default());
        let out = emit(&rows, ColorMode::Indexed, None);
        assert_eq!(out, "\x1b[38;5;179;48;5;137m▄\x1b[49m▄\x1b[0m x\n");
    }

    #[test]
    fn truecolor_and_plain() {
        let mut s = Style::default();
        let rows = parse_text("\x1b[38;5;196mA", &mut s);
        assert_eq!(emit(&rows, ColorMode::TrueColor, None), "\x1b[38;2;255;0;0mA\x1b[0m\n");
        assert_eq!(emit(&rows, ColorMode::None, None), "A\n");
    }

    #[test]
    fn truncates_and_skips_foreign_escapes() {
        let mut s = Style::default();
        let rows = parse_text("\x1b]P0000000\x1b[2Jabcdef", &mut s);
        assert_eq!(emit(&rows, ColorMode::Indexed, Some(3)), "abc\n");
    }

    #[test]
    fn tabs_expand() {
        let mut s = Style::default();
        let rows = parse_text("ab\tc", &mut s);
        assert_eq!(row_width(&rows[0]), 9);
    }
}
