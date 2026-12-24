//! Pole tekstowe edytowane wprost na płótnie.

use crate::bitmap::{Rect, Rgb};
use gtk::{cairo, pango, prelude::*};

#[derive(Clone, Debug)]
pub struct TextStyle {
    pub font: pango::FontDescription,
    pub underline: bool,
    pub strike: bool,
    pub align: pango::Alignment,
    /// Czy pod tekstem ma być tło w kolorze 2.
    pub opaque: bool,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            font: pango::FontDescription::from_string("Sans 18"),
            underline: false,
            strike: false,
            align: pango::Alignment::Left,
            opaque: false,
        }
    }
}

/// Odstęp tekstu od krawędzi ramki.
const PAD: i32 = 4;

#[derive(Clone, Debug)]
pub struct TextBox {
    pub r: Rect,
    pub text: String,
    /// Pozycja kursora i drugi koniec zaznaczenia (indeksy bajtów).
    pub cursor: usize,
    pub anchor: usize,
    /// Tekst z metody wprowadzania, jeszcze niezatwierdzony.
    pub preedit: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
    Start,
    End,
}

impl TextBox {
    pub fn new(r: Rect) -> TextBox {
        TextBox { r, text: String::new(), cursor: 0, anchor: 0, preedit: String::new() }
    }

    pub fn selection(&self) -> std::ops::Range<usize> {
        self.cursor.min(self.anchor)..self.cursor.max(self.anchor)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    pub fn insert(&mut self, s: &str) {
        let r = self.selection();
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        self.text.replace_range(r.clone(), &s);
        self.cursor = r.start + s.len();
        self.anchor = self.cursor;
    }

    pub fn delete(&mut self, m: Move, style: &TextStyle) {
        if self.selection().is_empty() {
            self.move_cursor(m, true, style);
        }
        self.insert("");
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.text.len();
    }

    pub fn move_cursor(&mut self, m: Move, extend: bool, style: &TextStyle) {
        let t = &self.text;
        let c = self.cursor;
        let prev = |i: usize| t[..i].char_indices().next_back().map_or(0, |(j, _)| j);
        let next = |i: usize| t[i..].chars().next().map_or(i, |ch| i + ch.len_utf8());
        let word = |i: usize| t[i..].chars().next().is_some_and(char::is_alphanumeric);
        let sel = self.selection();
        self.cursor = match m {
            Move::Left if !extend && !sel.is_empty() => sel.start,
            Move::Right if !extend && !sel.is_empty() => sel.end,
            Move::Left => prev(c),
            Move::Right => next(c),
            Move::WordLeft => {
                let mut i = prev(c);
                while i > 0 && !word(i) {
                    i = prev(i);
                }
                while i > 0 && word(prev(i)) {
                    i = prev(i);
                }
                i
            }
            Move::WordRight => {
                let mut i = c;
                while i < t.len() && !word(i) {
                    i = next(i);
                }
                while i < t.len() && word(i) {
                    i = next(i);
                }
                i
            }
            Move::Start => 0,
            Move::End => t.len(),
            Move::Up | Move::Down | Move::LineStart | Move::LineEnd => {
                let l = self.layout(style);
                let pos = l.cursor_pos(c as i32).0;
                let mid = pos.y() + pos.height() / 2;
                let (x, y) = match m {
                    Move::Up => (pos.x(), mid - pos.height()),
                    Move::Down => (pos.x(), mid + pos.height()),
                    Move::LineStart => (0, mid),
                    _ => (i32::MAX / 2, mid),
                };
                if y < 0 {
                    0
                } else if y >= l.size().1 {
                    t.len()
                } else {
                    byte_at(&l, x, y).min(t.len())
                }
            }
        };
        if !extend {
            self.anchor = self.cursor;
        }
    }

    /// Ustawia kursor w punkcie obrazu.
    pub fn click(&mut self, x: f64, y: f64, extend: bool, style: &TextStyle) {
        let l = self.layout(style);
        let r = self.r.norm();
        let to = |v: f64, o: i32| ((v - (o + PAD) as f64) * pango::SCALE as f64) as i32;
        self.cursor = byte_at(&l, to(x, r.x0), to(y, r.y0)).min(self.text.len());
        if !extend {
            self.anchor = self.cursor;
        }
    }

    fn layout_with(&self, style: &TextStyle, preedit: bool) -> pango::Layout {
        let ctx = pangocairo::FontMap::default().create_context();
        if let Ok(mut fo) = cairo::FontOptions::new() {
            // Bez subpikseli: zapisany obraz nie może mieć kolorowych obwódek.
            fo.set_antialias(cairo::Antialias::Gray);
            pangocairo::functions::context_set_font_options(&ctx, Some(&fo));
        }
        let l = pango::Layout::new(&ctx);
        l.set_font_description(Some(&style.font));
        if preedit && !self.preedit.is_empty() {
            let mut t = self.text.clone();
            t.insert_str(self.cursor, &self.preedit);
            l.set_text(&t);
        } else {
            l.set_text(&self.text);
        }
        l.set_wrap(pango::WrapMode::WordChar);
        l.set_width((self.r.w() - 2 * PAD).max(1) * pango::SCALE);
        l.set_alignment(style.align);
        let attrs = pango::AttrList::new();
        if style.underline {
            attrs.insert(pango::AttrInt::new_underline(pango::Underline::Single));
        }
        if style.strike {
            attrs.insert(pango::AttrInt::new_strikethrough(true));
        }
        l.set_attributes(Some(&attrs));
        l
    }

    fn layout(&self, style: &TextStyle) -> pango::Layout {
        self.layout_with(style, false)
    }

    /// Wydłuża ramkę, gdy tekst się w niej nie mieści.
    pub fn fit(&mut self, style: &TextStyle) {
        let need = self.layout_with(style, true).pixel_size().1 + 2 * PAD;
        self.r = self.r.norm();
        self.r.y1 = self.r.y1.max(self.r.y0 + need);
    }

    pub fn draw(&self, cr: &cairo::Context, style: &TextStyle, fg: Rgb, bg: Rgb) {
        let r = self.r.norm();
        cr.save().ok();
        cr.rectangle(r.x0 as f64, r.y0 as f64, r.w() as f64, r.h() as f64);
        cr.clip();
        if style.opaque {
            let (a, b, c) = bg.unit();
            cr.set_source_rgb(a, b, c);
            cr.paint().ok();
        }
        let (a, b, c) = fg.unit();
        cr.set_source_rgb(a, b, c);
        cr.move_to((r.x0 + PAD) as f64, (r.y0 + PAD) as f64);
        pangocairo::functions::show_layout(cr, &self.layout_with(style, true));
        cr.restore().ok();
    }

    /// Kursor jako (x, y, wysokość) we współrzędnych obrazu.
    pub fn caret(&self, style: &TextStyle) -> (f64, f64, f64) {
        let at = self.cursor + self.preedit.len();
        let p = self.layout_with(style, true).cursor_pos(at as i32).0;
        let (r, k) = (self.r.norm(), pango::SCALE as f64);
        ((r.x0 + PAD) as f64 + p.x() as f64 / k, (r.y0 + PAD) as f64 + p.y() as f64 / k, p.height() as f64 / k)
    }

    /// Prostokąty (x, y, szer., wys.) podświetlające zaznaczony tekst.
    pub fn highlight(&self, style: &TextStyle) -> Vec<(f64, f64, f64, f64)> {
        let sel = self.selection();
        let mut out = Vec::new();
        if sel.is_empty() {
            return out;
        }
        let l = self.layout(style);
        let (r, k) = (self.r.norm(), pango::SCALE as f64);
        let mut it = l.iter();
        loop {
            // Pango podświetla też resztę wierszy, których zaznaczenie w ogóle nie dotyka.
            let touches = |l: &pango::LayoutLine| {
                let start = l.start_index() as usize;
                sel.end > start && sel.start <= start + l.length() as usize
            };
            if let Some(line) = it.line_readonly().filter(touches) {
                let ext = it.line_extents().1;
                let ranges = line.x_ranges(sel.start as i32, sel.end as i32);
                for p in ranges.chunks_exact(2) {
                    out.push((
                        (r.x0 + PAD) as f64 + p[0] as f64 / k,
                        (r.y0 + PAD) as f64 + ext.y() as f64 / k,
                        (p[1] - p[0]) as f64 / k,
                        ext.height() as f64 / k,
                    ));
                }
            }
            if !it.next_line() {
                return out;
            }
        }
    }
}

fn byte_at(l: &pango::Layout, x: i32, y: i32) -> usize {
    let (_, i, trailing) = l.xy_to_index(x, y);
    let t = l.text();
    // `trailing` liczy znaki, a nie bajty.
    let i = i.max(0) as usize;
    i + t[i..].chars().take(trailing.max(0) as usize).map(char::len_utf8).sum::<usize>()
}
