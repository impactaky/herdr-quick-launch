use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub cursor: usize,
}

#[derive(Debug)]
pub struct Glyph<'a> {
    pub text: &'a str,
    pub byte: usize,
    pub x: u16,
    pub y: usize,
}
pub struct Wrapped<'a> {
    pub glyphs: Vec<Glyph<'a>>,
    pub cursor: (u16, usize),
    pub end: (u16, usize),
}
impl Editor {
    pub fn insert(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let text: String = text
            .chars()
            .filter(|c| matches!(*c, '\n' | '\t') || !c.is_control())
            .collect();
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
    }
    fn previous(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn next(&self) -> usize {
        self.cursor
            + self.text[self.cursor..]
                .graphemes(true)
                .next()
                .map_or(0, str::len)
    }
    pub fn key(&mut self, key: KeyEvent, width: u16) {
        match key.code {
            KeyCode::Char('j') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.insert("\n")
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                self.insert(&c.to_string())
            }
            KeyCode::Left => self.cursor = self.previous(),
            KeyCode::Right => self.cursor = self.next(),
            KeyCode::Backspace => {
                let from = self.previous();
                self.text.replace_range(from..self.cursor, "");
                self.cursor = from;
            }
            KeyCode::Delete => {
                self.text.replace_range(self.cursor..self.next(), "");
            }
            KeyCode::Home => {
                self.cursor = self.text[..self.cursor].rfind('\n').map_or(0, |i| i + 1)
            }
            KeyCode::End => {
                self.cursor += self.text[self.cursor..]
                    .find('\n')
                    .unwrap_or(self.text.len() - self.cursor)
            }
            KeyCode::Up | KeyCode::Down => {
                let (x, y) = self.wrap(width).cursor;
                self.click(
                    width,
                    x,
                    if key.code == KeyCode::Up {
                        y.saturating_sub(1)
                    } else {
                        y + 1
                    },
                );
            }
            _ => {}
        }
    }
    pub fn wrap(&self, width: u16) -> Wrapped<'_> {
        let width = width.max(2);
        let (mut x, mut y) = (0u16, 0usize);
        let mut glyphs = Vec::new();
        let mut cursor = (0, 0);
        for (byte, text) in self.text.grapheme_indices(true) {
            let mut w = if text == "\t" {
                (4 - x % 4).min(width)
            } else {
                text.width() as u16
            };
            if text != "\n" && x + w > width {
                x = 0;
                y += 1;
                if text == "\t" {
                    w = 4.min(width);
                }
            }
            if byte == self.cursor {
                cursor = if x == width { (0, y + 1) } else { (x, y) };
            }
            glyphs.push(Glyph { text, byte, x, y });
            if text == "\n" {
                x = 0;
                y += 1;
            } else {
                x += w;
            }
        }
        // Defer the soft wrap: an explicit newline at the right edge advances
        // exactly once, while the insertion cursor still stays inside the view.
        if x == width {
            x = 0;
            y += 1;
        }
        if self.cursor == self.text.len() {
            cursor = (x, y);
        }
        Wrapped {
            glyphs,
            cursor,
            end: (x, y),
        }
    }
    pub fn click(&mut self, width: u16, x: u16, y: usize) {
        let wrapped = self.wrap(width);
        self.cursor = wrapped
            .glyphs
            .iter()
            .map(|g| (g.byte, g.x, g.y))
            .chain(std::iter::once((
                self.text.len(),
                wrapped.end.0,
                wrapped.end.1,
            )))
            .min_by_key(|(_, gx, gy)| (gy.abs_diff(y), gx.abs_diff(x)))
            .map_or(0, |(byte, _, _)| byte);
    }
}
