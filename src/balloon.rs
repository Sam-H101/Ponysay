//! Speech balloon styles.
//!
//! The on-disk format is the original ponysay `.say` / `.think` format:
//! `key:value` lines, where a line starting with `:` adds another row to the
//! previous key. Keys are compass points (`nw`, `n`, `nne`, …) plus the three
//! link characters `\`, `/` and `X`.

use std::collections::HashMap;

use crate::ansi::{Cell, Row, plain_row, row_width};
use crate::width::str_width;

const ROUNDED: &str = "\\:╲\n/:╱\nX:╳\nn:─\ns:─\nw:│ \ne: │\nww:│ \nee: │\n\
nw:╭\nne:╮\nsw:╰\nse:╯\nnnw:─\nnne:─\nssw:─\nsse:─\nnww:│ \nnee: │\nsww:│ \nsee: │\n";

const ROUNDED_THINK: &str = "\\:•\n/:•\nX:•\nn:┄\ns:┄\nw:┊ \ne: ┊\nww:┊ \nee: ┊\n\
nw:╭\nne:╮\nsw:╰\nse:╯\nnnw:┄\nnne:┄\nssw:┄\nsse:┄\nnww:┊ \nnee: ┊\nsww:┊ \nsee: ┊\n";

const ASCII: &str = "\\:\\\n/:/\nX:X\nn:_\ns:-\nw:| \ne: |\nww:< \nee: >\n\
nw: _\nne:_ \nsw: -\nse:- \nnnw:_\nnne:_\nssw:-\nsse:-\nnww:/ \nnee: \\\nsww:\\ \nsee: /\n";

const ASCII_THINK: &str = "\\:o\n/:o\nX:o\nn:_\ns:-\nw:( \ne: )\nww:( \nee: )\n\
nw: _\nne:_ \nsw: -\nse:- \nnnw:_\nnne:_\nssw:-\nsse:-\nnww:( \nnee: )\nsww:( \nsee: )\n";

/// Names of the styles compiled into the binary.
pub const BUILTIN: [&str; 2] = ["rounded", "ascii"];

#[derive(Debug, Clone)]
pub struct Balloon {
    pub link: String,
    pub link_mirror: String,
    pub link_cross: String,
    ww: String,
    ee: String,
    nw: Vec<String>,
    nnw: Vec<String>,
    n: Vec<String>,
    nne: Vec<String>,
    ne: Vec<String>,
    nee: String,
    e: String,
    see: String,
    se: Vec<String>,
    sse: Vec<String>,
    s: Vec<String>,
    ssw: Vec<String>,
    sw: Vec<String>,
    sww: String,
    w: String,
    nww: String,
    /// Columns consumed by the left and right borders together.
    pub min_width: usize,
}

fn at(v: &[String], j: usize) -> &str {
    v.get(j).map_or("", String::as_str)
}

impl Balloon {
    pub fn builtin(name: &str, think: bool) -> Option<Balloon> {
        let src = match (name, think) {
            ("rounded", false) => ROUNDED,
            ("rounded", true) => ROUNDED_THINK,
            ("ascii", false) => ASCII,
            ("ascii", true) => ASCII_THINK,
            _ => return None,
        };
        Some(Balloon::parse(src).expect("built-in balloon is valid"))
    }

    pub fn parse(src: &str) -> Result<Balloon, String> {
        let mut map: HashMap<String, Vec<String>> = HashMap::new();
        let mut last: Option<String> = None;
        for line in src.lines() {
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix(':') {
                let key = last.as_ref().ok_or("continuation line before any key")?;
                map.get_mut(key).unwrap().push(rest.to_string());
            } else {
                let (key, value) = line
                    .split_once(':')
                    .ok_or_else(|| format!("malformed balloon line: {line:?}"))?;
                map.entry(key.to_string()).or_default().push(value.to_string());
                last = Some(key.to_string());
            }
        }
        let mut many = |k: &str| map.remove(k).ok_or_else(|| format!("balloon is missing part {k:?}"));
        let (link, link_mirror, link_cross) = (many("\\")?, many("/")?, many("X")?);
        let (ww, ee) = (many("ww")?, many("ee")?);
        let (nw, nnw, n, nne, ne) = (many("nw")?, many("nnw")?, many("n")?, many("nne")?, many("ne")?);
        let (nee, e, see) = (many("nee")?, many("e")?, many("see")?);
        let (se, sse, s, ssw, sw) = (many("se")?, many("sse")?, many("s")?, many("ssw")?, many("sw")?);
        let (sww, w, nww) = (many("sww")?, many("w")?, many("nww")?);
        let one = |mut v: Vec<String>| v.swap_remove(0);
        let widest = |parts: &[&String]| parts.iter().map(|p| str_width(p)).max().unwrap_or(0);

        let (ww, ee, nee, e, see, sww, w, nww) =
            (one(ww), one(ee), one(nee), one(e), one(see), one(sww), one(w), one(nww));
        let east = widest(&[&nee, &e, &see, &ee]).max(widest(&ne.iter().chain(&se).collect::<Vec<_>>()));
        let west = widest(&[&nww, &w, &sww, &ww]).max(widest(&nw.iter().chain(&sw).collect::<Vec<_>>()));

        Ok(Balloon {
            link: one(link),
            link_mirror: one(link_mirror),
            link_cross: one(link_cross),
            ww, ee, nw, nnw, n, nne, ne, nee, e, see, se, sse, s, ssw, sw, sww, w, nww,
            min_width: east + west,
        })
    }

    fn edge(&self, width: usize, outer_l: &str, inner_l: &str, fill: &str, inner_r: &str, outer_r: &str) -> Row {
        let outer = str_width(outer_l) + str_width(outer_r);
        let inner = str_width(inner_l) + str_width(inner_r);
        let fill_w = str_width(fill).max(1);
        let mut s = String::from(outer_l);
        if outer + inner <= width {
            s.push_str(inner_l);
            s.push_str(&fill.repeat((width - outer - inner) / fill_w));
            s.push_str(inner_r);
        } else {
            s.push_str(&fill.repeat(width.saturating_sub(outer) / fill_w));
        }
        s.push_str(outer_r);
        plain_row(&s)
    }

    /// Draw the balloon around `lines`, at least `min_width` columns wide.
    pub fn render(&self, min_width: usize, lines: &[Row]) -> Vec<Row> {
        let text_w = lines.iter().map(|l| row_width(l)).max().unwrap_or(0);
        let width = (self.min_width + text_w).max(min_width);
        let inner = width - str_width(&self.w) - str_width(&self.e);
        let mut out = Vec::new();

        for j in 0..self.n.len() {
            out.push(self.edge(width, at(&self.nw, j), at(&self.nnw, j), &self.n[j], at(&self.nne, j), at(&self.ne, j)));
        }
        let last = lines.len().saturating_sub(1);
        for (j, line) in lines.iter().enumerate() {
            let (l, r) = match j {
                _ if lines.len() == 1 => (&self.ww, &self.ee),
                0 => (&self.nww, &self.nee),
                _ if j == last => (&self.sww, &self.see),
                _ => (&self.w, &self.e),
            };
            let mut row = plain_row(l);
            row.extend_from_slice(line);
            let pad = inner.saturating_sub(row_width(line));
            row.extend(std::iter::repeat_n(Cell::plain(' '), pad));
            row.extend(plain_row(r));
            out.push(row);
        }
        for j in 0..self.s.len() {
            out.push(self.edge(width, at(&self.sw, j), at(&self.ssw, j), &self.s[j], at(&self.sse, j), at(&self.se, j)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansi::{ColorMode, emit};

    fn draw(name: &str, think: bool, lines: &[&str]) -> String {
        let b = Balloon::builtin(name, think).unwrap();
        let rows: Vec<Row> = lines.iter().map(|l| plain_row(l)).collect();
        emit(&b.render(0, &rows), ColorMode::None, None)
    }

    #[test]
    fn rounded() {
        assert_eq!(draw("rounded", false, &["hi", "there"]), "╭───────╮\n│ hi    │\n│ there │\n╰───────╯\n");
    }

    #[test]
    fn ascii_matches_cowsay_shape() {
        assert_eq!(draw("ascii", false, &["moo"]), " _____\n< moo >\n -----\n");
        assert_eq!(draw("ascii", false, &["a", "b", "c"]), " ___\n/ a \\\n| b |\n\\ c /\n ---\n");
    }

    #[test]
    fn min_width_is_honoured() {
        let b = Balloon::builtin("rounded", false).unwrap();
        let rows = b.render(15, &[plain_row("x")]);
        assert!(rows.iter().all(|r| row_width(r) == 15));
    }
}
