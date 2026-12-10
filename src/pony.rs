//! Pony file parsing and rendering.
//!
//! A `.pony` file is an optional metadata block delimited by `$$$` lines,
//! followed by the art. Inside the art, `$…$` tokens are directives:
//!
//! * `$$` – a literal dollar sign
//! * `$\$`, `$/$`, `$X$` – the link drawn between balloon and pony
//! * `$balloonW,H$` – where the balloon goes (`W` may carry a justification
//!   such as `5l40`); everything else on that spot is pushed aside
//! * `$name=value$` / `$name$` – define and expand a variable

use std::collections::HashMap;

use crate::ansi::{Cell, Row, Style, parse_text, plain_row, row_width, scan_escape};
use crate::balloon::Balloon;
use crate::width::char_width;
use crate::wrap::wrap;

pub struct Pony {
    /// `KEY: value` pairs from the metadata block, in file order.
    pub meta: Vec<(String, String)>,
    /// Free-form comment lines from the metadata block.
    pub comment: Vec<String>,
    body: String,
}

pub struct Speech<'a> {
    pub balloon: &'a Balloon,
    pub message: &'a str,
    /// Column at which the balloon must end; `None` disables wrapping.
    pub wrap_at: Option<usize>,
}

struct Overlay {
    row: usize,
    col: usize,
    lines: Vec<Row>,
}

impl Pony {
    pub fn parse(text: &str) -> Pony {
        // Checkouts with autocrlf (the Windows default) give CRLF files.
        let text = &text.replace("\r\n", "\n");
        let mut meta = Vec::new();
        let mut comment = Vec::new();
        let mut body = text.as_str();
        if let Some(rest) = text.strip_prefix("$$$\n") {
            let (info, after) = if let Some(after) = rest.strip_prefix("$$$\n") {
                ("", after)
            } else if let Some(end) = rest.find("\n$$$\n") {
                (&rest[..end], &rest[end + 5..])
            } else {
                ("", rest)
            };
            body = after;
            for line in info.lines() {
                match line.split_once(':') {
                    Some((key, value))
                        if !key.trim().is_empty()
                            && key.chars().all(|c| c.is_ascii_uppercase() || c == ' ') =>
                    {
                        meta.push((key.trim().to_string(), value.trim().to_string()));
                    }
                    _ => comment.push(line.to_string()),
                }
            }
        }
        Pony { meta, comment, body: body.to_string() }
    }

    pub fn meta(&self, key: &str) -> Option<&str> {
        self.meta.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    fn meta_num(&self, key: &str) -> usize {
        self.meta(key).and_then(|v| v.parse().ok()).unwrap_or(0)
    }

    /// Render the pony, with a balloon if `speech` is given, else the bare art.
    pub fn render(&self, speech: Option<&Speech>) -> Vec<Row> {
        let mut chars: Vec<char> = self.body.chars().collect();
        let mut vars: HashMap<String, String> = HashMap::new();
        let mut rows: Vec<Row> = vec![Row::new()];
        let mut overlays: Vec<Overlay> = Vec::new();
        let mut style = Style::default();
        let mut col = 0usize;
        let mut line_index = 0usize;
        let mut expansions = 0usize;
        let mut i = 0;

        while i < chars.len() {
            let c = chars[i];
            i += 1;
            match c {
                '$' => {
                    let Some(len) = chars[i..].iter().position(|&c| c == '$') else {
                        break; // unterminated directive: ignore the tail
                    };
                    let token: String = chars[i..i + len].iter().filter(|&&c| c != '\u{1b}').collect();
                    i += len + 1;

                    if token.is_empty() {
                        rows.last_mut().unwrap().push(Cell { ch: '$', style });
                        col += 1;
                    } else if let Some((name, value)) = token.split_once('=') {
                        vars.insert(name.to_string(), value.to_string());
                    } else if let Some(props) = token.strip_prefix("balloon") {
                        let Some(speech) = speech else { continue };
                        let lines = balloon_at(speech, props, col);
                        let mut lines = lines.into_iter();
                        let Some(first) = lines.next() else { continue };
                        let start = col;
                        col += row_width(&first);
                        rows.last_mut().unwrap().extend(first);
                        if line_index == 0 {
                            // Balloon above the pony: it gets rows of its own.
                            for line in lines {
                                let mut row: Row = std::iter::repeat_n(Cell::plain(' '), start).collect();
                                col = start + row_width(&line);
                                row.extend(line);
                                rows.push(row);
                            }
                        } else {
                            // Balloon beside the pony: painted over the art afterwards.
                            overlays.push(Overlay { row: rows.len(), col: start, lines: lines.collect() });
                        }
                    } else if let Some(value) = vars.get(&token) {
                        // User-defined variable (may itself override a link).
                        expansions += 1;
                        if expansions < 10_000 {
                            let value: Vec<char> = value.chars().collect();
                            chars.splice(i..i, value);
                        }
                    } else if matches!(token.as_str(), "\\" | "/" | "X") {
                        let link = match (speech, token.as_str()) {
                            (None, _) => " ",
                            (Some(s), "\\") => &s.balloon.link,
                            (Some(s), "/") => &s.balloon.link_mirror,
                            (Some(s), _) => &s.balloon.link_cross,
                        };
                        col += link.chars().map(char_width).sum::<usize>();
                        rows.last_mut().unwrap().extend(plain_row(link));
                    }
                }
                '\u{1b}' => {
                    let esc = scan_escape(&chars, i - 1);
                    if let Some(p) = esc.sgr {
                        style.apply_sgr(&p);
                    }
                    i = esc.end;
                }
                '\n' => {
                    rows.push(Row::new());
                    col = 0;
                    line_index += 1;
                }
                '\t' => {
                    let n = 8 - (col & 7);
                    rows.last_mut().unwrap().extend(std::iter::repeat_n(Cell { ch: ' ', style }, n));
                    col += n;
                }
                '\r' => {}
                _ => {
                    rows.last_mut().unwrap().push(Cell { ch: c, style });
                    col += char_width(c);
                }
            }
        }

        for overlay in overlays {
            for (k, line) in overlay.lines.into_iter().enumerate() {
                let r = overlay.row + k;
                if rows.len() <= r {
                    rows.resize(r + 1, Row::new());
                }
                paint(&mut rows[r], overlay.col, line);
            }
        }

        if speech.is_none() {
            // Drop the rows that only exist to make room for the balloon.
            let top = self.meta_num("BALLOON TOP").min(rows.len());
            rows.drain(..top);
            let bottom = self.meta_num("BALLOON BOTTOM").min(rows.len());
            rows.truncate(rows.len() - bottom);
        }
        while rows.last().is_some_and(|r| r.iter().all(|c| c.ch == ' ' && c.style == Style::default())) {
            rows.pop();
        }
        rows
    }
}

/// Replace the cells of `row` from column `col` onward with `line`.
fn paint(row: &mut Row, col: usize, line: Row) {
    let width = row_width(&line);
    let (mut start, mut x) = (0, 0);
    while start < row.len() && x < col {
        x += row[start].width();
        start += 1;
    }
    let mut prefix: Row = row[..start].to_vec();
    prefix.extend(std::iter::repeat_n(Cell::plain(' '), col.saturating_sub(x)));
    let (mut end, mut covered) = (start, x.saturating_sub(col));
    while end < row.len() && covered < width {
        covered += row[end].width();
        end += 1;
    }
    let tail = row[end..].to_vec();
    prefix.extend(line);
    prefix.extend(tail);
    *row = prefix;
}

/// Build the balloon for a `$balloon…$` directive found at column `left`.
fn balloon_at(speech: &Speech, props: &str, left: usize) -> Vec<Row> {
    // props: "" | "W" | "W,H" | ",H" where W is a number or "<x><l|c|r><w>".
    let w_spec = props.split(',').next().unwrap_or("");
    let num = |s: &str| s.trim().parse::<usize>().unwrap_or(0);
    let (inner_left, min_width, justify) = match w_spec.find(['l', 'c', 'r']) {
        Some(p) => {
            let x = num(&w_spec[..p]);
            (x, num(&w_spec[p + 1..]).saturating_sub(x), w_spec[p..].chars().next())
        }
        None => (0, num(w_spec), None),
    };

    let wrap_at = speech
        .wrap_at
        .map(|w| w.saturating_sub(left).max(speech.balloon.min_width + 8));
    let mut style = Style::default();
    let mut text = parse_text(speech.message, &mut style);
    if let Some(w) = wrap_at {
        text = wrap(text, w - speech.balloon.min_width);
    }

    let mut extra_left = 0;
    if let Some(j) = justify {
        let msg_width = text.iter().map(|l| row_width(l)).max().unwrap_or(0) + speech.balloon.min_width;
        extra_left = inner_left as isize;
        if msg_width > min_width {
            let over = (msg_width - min_width) as isize;
            match (j, wrap_at) {
                ('l', Some(w)) if inner_left + msg_width > w => extra_left -= (msg_width - w.min(msg_width)) as isize,
                ('r', _) => extra_left -= over,
                ('c', _) => {
                    extra_left = (extra_left - over / 2).max(0);
                    if let Some(w) = wrap_at {
                        if extra_left as usize + msg_width > w {
                            extra_left -= (msg_width - w.min(msg_width)) as isize;
                        }
                    }
                }
                _ => {}
            }
        }
    }

    let mut rows = speech.balloon.render(min_width, &text);
    if extra_left > 0 {
        for row in &mut rows {
            row.splice(0..0, std::iter::repeat_n(Cell::plain(' '), extra_left as usize));
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ansi::{ColorMode, emit};

    const SAMPLE: &str = "$$$\nNAME: Test\nBALLOON TOP: 2\nBALLOON BOTTOM: 0\nfree comment\n\n$$$\n$balloon5$\n  $\\$\n   $\\$\n    \x1b[38;5;196m▄▄\x1b[0m $$\n";

    #[test]
    fn metadata() {
        let p = Pony::parse(SAMPLE);
        assert_eq!(p.meta("NAME"), Some("Test"));
        assert_eq!(p.comment, vec!["free comment"]);
    }

    #[test]
    fn says() {
        let p = Pony::parse(SAMPLE);
        let b = Balloon::builtin("rounded", false).unwrap();
        let rows = p.render(Some(&Speech { balloon: &b, message: "hi", wrap_at: Some(40) }));
        assert_eq!(emit(&rows, ColorMode::None, None), "╭────╮\n│ hi │\n╰────╯\n  ╲\n   ╲\n    ▄▄ $\n");
    }

    #[test]
    fn pony_only_drops_balloon_rows() {
        let p = Pony::parse(SAMPLE);
        assert_eq!(emit(&p.render(None), ColorMode::None, None), "\n    ▄▄ $\n");
    }

    #[test]
    fn side_balloon_overlays() {
        let p = Pony::parse("ab\ncd$balloon$\nefXXXXXXgh\nij\n");
        let b = Balloon::builtin("ascii", false).unwrap();
        let rows = p.render(Some(&Speech { balloon: &b, message: "yo", wrap_at: None }));
        assert_eq!(emit(&rows, ColorMode::None, None), "ab\ncd ____\nef< yo >gh\nij ----\n");
    }
}
