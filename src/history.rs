//! Cofanie i ponawianie.
//!
//! Zwykłe pociągnięcie zmienia fragment jednego elementu – wtedy wpis przechowuje
//! tylko ten prostokąt. Pozostałe zmiany zapamiętują cały stan dokumentu, ale
//! niezmienione elementy są współdzielone, więc nie zajmują dodatkowej pamięci.
//! Cofnięcie zamienia wpis miejscami z dokumentem, dzięki czemu służy on też do ponowienia.

use crate::bitmap::{Bitmap, Rect};
use crate::doc::{Doc, Element, fresh};
use std::rc::Rc;

/// Ile pamięci mogą zająć wpisy, zanim zaczną znikać najstarsze.
const BUDGET: usize = 512 << 20;

/// Rodzaj drobnej zmiany i jej cel: kolejne takie same (ruch suwaka,
/// przesuwanie strzałkami) łączą się w jeden krok.
pub type Tag = (&'static str, u64);

enum Change {
    Pixels { element: u64, x: i32, y: i32, tile: Bitmap },
    State(Box<Doc>),
}

struct Entry {
    change: Change,
    before: u64,
    after: u64,
    bytes: usize,
    tag: Option<Tag>,
}

impl Entry {
    fn swap(&mut self, doc: &mut Doc) {
        match &mut self.change {
            Change::State(d) => std::mem::swap(&mut **d, doc),
            Change::Pixels { element, x, y, tile } => {
                let Some((l, e)) = doc.find_element(*element) else { return };
                doc.select(l, e);
                let e = &mut doc.layers[l].elements[e];
                let bmp = Rc::make_mut(&mut e.bmp);
                for ty in 0..tile.h {
                    let w = tile.w;
                    bmp.row_mut(*y + ty, *x, *x + w).swap_with_slice(tile.row_mut(ty, 0, w));
                }
                e.rev = fresh();
            }
        }
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    state: u64,
    next: u64,
    saved: u64,
}

impl History {
    /// Zapisuje przejście `before` → `after`. Zwraca fałsz, gdy nic się nie zmieniło.
    pub fn push(&mut self, before: Doc, after: &Doc, tag: Option<Tag>) -> bool {
        let Some((change, bytes)) = compare(before, after) else { return false };
        self.redo.clear();
        self.next += 1;
        if let Some(last) = self.undo.last_mut().filter(|e| tag.is_some() && e.tag == tag) {
            // Wpis pamięta już stan sprzed całej serii.
            last.after = self.next;
            self.state = self.next;
            return true;
        }
        self.undo.push(Entry { change, before: self.state, after: self.next, bytes, tag });
        self.state = self.next;
        let mut total: usize = self.undo.iter().map(|e| e.bytes).sum();
        while total > BUDGET && self.undo.len() > 1 {
            total -= self.undo.remove(0).bytes;
        }
        true
    }

    pub fn undo(&mut self, doc: &mut Doc) -> bool {
        let Some(mut e) = self.undo.pop() else { return false };
        e.swap(doc);
        self.state = e.before;
        self.redo.push(e);
        true
    }

    pub fn redo(&mut self, doc: &mut Doc) -> bool {
        let Some(mut e) = self.redo.pop() else { return false };
        e.swap(doc);
        self.state = e.after;
        self.undo.push(e);
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.state;
    }

    pub fn is_modified(&self) -> bool {
        self.saved != self.state
    }
}

/// Czy elementy różnią się co najwyżej pikselami.
fn same_shape(a: &Element, b: &Element) -> bool {
    let key = |e: &Element| (e.id, e.x, e.y, e.visible, e.opacity, e.bmp.w, e.bmp.h, e.orig.as_ref().map(Rc::as_ptr));
    key(a) == key(b) && a.name == b.name
}

/// Wybór elementu nie jest zmianą obrazu, więc się tu nie liczy.
fn same_layout(a: &Doc, b: &Doc) -> bool {
    let head = |d: &Doc| (d.w, d.h, d.background, d.show_background, d.layers.len());
    head(a) == head(b)
        && a.layers.iter().zip(&b.layers).all(|(p, q)| {
            (p.id, p.visible, p.locked, p.opacity, p.elements.len()) == (q.id, q.visible, q.locked, q.opacity, q.elements.len())
                && p.name == q.name
                && p.elements.iter().zip(&q.elements).all(|(e, f)| same_shape(e, f))
        })
}

fn compare(before: Doc, after: &Doc) -> Option<(Change, usize)> {
    if same_layout(&before, after) {
        let changed: Vec<_> = before
            .elements()
            .zip(after.elements())
            .filter(|(a, b)| !Rc::ptr_eq(&a.bmp, &b.bmp))
            .filter_map(|(a, b)| Some((a, diff(&a.bmp, &b.bmp)?)))
            .collect();
        match changed[..] {
            [] => return None,
            [(e, r)] => {
                let tile = e.bmp.crop(r, 0);
                let bytes = tile.px.len() * 4;
                return Some((Change::Pixels { element: e.id, x: r.x0, y: r.y0, tile }, bytes));
            }
            _ => {}
        }
    }
    let kept = |b: &Rc<Bitmap>| after.elements().any(|e| Rc::ptr_eq(&e.bmp, b));
    let bytes = before.elements().filter(|e| !kept(&e.bmp)).map(|e| e.bmp.px.len() * 4).sum();
    Some((Change::State(Box::new(before)), bytes))
}

/// Najmniejszy prostokąt obejmujący wszystkie różnice.
fn diff(a: &Bitmap, b: &Bitmap) -> Option<Rect> {
    let same = |y: i32| a.row(y, 0, a.w) == b.row(y, 0, b.w);
    let y0 = (0..a.h).find(|&y| !same(y))?;
    let y1 = (0..a.h).rev().find(|&y| !same(y))? + 1;
    let (mut x0, mut x1) = (a.w, 0);
    for y in y0..y1 {
        let (ra, rb) = (a.row(y, 0, a.w), b.row(y, 0, b.w));
        if let Some(l) = ra.iter().zip(rb).position(|(p, q)| p != q) {
            let r = ra.iter().zip(rb).rposition(|(p, q)| p != q).unwrap_or(l);
            x0 = x0.min(l as i32);
            x1 = x1.max(r as i32 + 1);
        }
    }
    Some(Rect { x0, y0, x1, y1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitmap::Rgb;

    fn photo() -> Doc {
        Doc::from_bitmap(Bitmap::new(8, 8, Rgb::WHITE.px()), "foto")
    }

    fn dot(d: &mut Doc, x: i32, y: i32) {
        let e = d.element_mut().unwrap();
        let mut b = (*e.bmp).clone();
        b.set(x, y, Rgb::BLACK.px());
        e.put(0, 0, b);
    }

    #[test]
    fn cofnij_ponow_i_znacznik_zapisu() {
        let mut doc = photo();
        let mut h = History::default();
        assert!(!h.push(doc.clone(), &doc, None), "brak zmian nie tworzy wpisu");

        let before = doc.clone();
        dot(&mut doc, 3, 4);
        assert!(h.push(before, &doc, None));
        assert!(matches!(&h.undo[0].change, Change::Pixels { tile, .. } if tile.px.len() == 1));
        assert!(h.is_modified());
        h.mark_saved();

        let before = doc.clone();
        doc.insert(Element::new("drugi".into()));
        h.push(before, &doc, None);
        assert!(h.is_modified());

        h.undo(&mut doc);
        assert!(!h.is_modified(), "powrót do zapisanego stanu");
        assert_eq!(doc.elements().count(), 1);
        h.undo(&mut doc);
        assert_eq!(doc.element().unwrap().bmp.get(3, 4), Some(Rgb::WHITE.px()));
        assert!(!h.undo(&mut doc));
        assert!(h.redo(&mut doc) && h.redo(&mut doc));
        assert_eq!(doc.elements().count(), 2);
        assert_eq!(doc.layers[0].elements[0].bmp.get(3, 4), Some(Rgb::BLACK.px()));
    }

    #[test]
    fn seria_tych_samych_zmian_to_jeden_krok() {
        let mut doc = photo();
        let mut h = History::default();
        for o in [90, 70, 40] {
            let before = doc.clone();
            doc.element_mut().unwrap().opacity = o;
            h.push(before, &doc, Some(("krycie", 1)));
        }
        h.undo(&mut doc);
        assert_eq!(doc.element().unwrap().opacity, 100);
        assert!(!h.can_undo());
        h.redo(&mut doc);
        assert_eq!(doc.element().unwrap().opacity, 40);
    }
}
