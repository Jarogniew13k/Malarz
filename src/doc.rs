//! Dokument: tło, warstwy i elementy.
//!
//! Warstwa to lista elementów, a element to osobna bitmapa z położeniem.
//! Bitmapy są współdzielone (`Rc`), więc kopia całego dokumentu na potrzeby
//! historii jest tania: kosztują tylko te elementy, które się zmieniły.

use crate::bitmap::{Bitmap, Rect, Rgb};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Niepowtarzalny numer: identyfikator elementu lub wersja jego treści.
pub fn fresh() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
pub struct Element {
    pub id: u64,
    pub name: String,
    /// Nazwa nadana przez program; pierwszy kształt lub tekst może ją zmienić.
    pub auto_name: bool,
    pub x: i32,
    pub y: i32,
    pub bmp: Rc<Bitmap>,
    /// Piksele sprzed skalowania, dzięki czemu kolejne zmiany rozmiaru nie psują obrazu.
    pub orig: Option<Rc<Bitmap>>,
    pub visible: bool,
    /// Krycie w procentach.
    pub opacity: u8,
    /// Zmienia się razem z treścią – po niej panel poznaje nieaktualną miniaturę.
    pub rev: u64,
}

impl Element {
    pub fn new(name: String) -> Element {
        Element {
            id: fresh(),
            name,
            auto_name: true,
            x: 0,
            y: 0,
            bmp: Rc::new(Bitmap::new(1, 1, 0)),
            orig: None,
            visible: true,
            opacity: 100,
            rev: fresh(),
        }
    }

    pub fn with_bitmap(name: String, x: i32, y: i32, bmp: Bitmap) -> Element {
        let mut e = Element { auto_name: false, ..Element::new(name) };
        e.put(x, y, bmp);
        e
    }

    pub fn is_empty(&self) -> bool {
        self.bmp.px.len() == 1 && self.bmp.px[0] == 0
    }

    pub fn rect(&self) -> Rect {
        if self.is_empty() { Rect::default() } else { Rect::new(self.x, self.y, self.bmp.w, self.bmp.h) }
    }

    /// Ustawia nową treść, obcinając puste brzegi.
    pub fn put(&mut self, x: i32, y: i32, bmp: Bitmap) {
        self.orig = None;
        self.rev = fresh();
        match bmp.content() {
            None => {
                self.bmp = Rc::new(Bitmap::new(1, 1, 0));
                (self.x, self.y) = (0, 0);
            }
            Some(r) => {
                (self.x, self.y) = (x + r.x0, y + r.y0);
                self.bmp = Rc::new(if r == bmp.bounds() { bmp } else { bmp.crop(r, 0) });
            }
        }
    }

    /// Fragment treści we współrzędnych obrazu.
    pub fn crop(&self, r: Rect) -> Bitmap {
        self.bmp.crop(r.shift(-self.x, -self.y), 0)
    }

    pub fn scale_to(&mut self, r: Rect, smooth: bool) {
        let src = self.orig.clone().unwrap_or_else(|| self.bmp.clone());
        self.bmp = Rc::new(src.scale(r.w(), r.h(), smooth));
        self.orig = Some(src);
        (self.x, self.y) = (r.x0, r.y0);
        self.rev = fresh();
    }

    /// Przekształca treść w miejscu, zachowując środek elementu.
    pub fn transform(&mut self, f: impl Fn(&Bitmap) -> Bitmap) {
        let (cx, cy) = (2 * self.x + self.bmp.w, 2 * self.y + self.bmp.h);
        self.bmp = Rc::new(f(&self.bmp));
        self.orig = self.orig.as_ref().map(|o| Rc::new(f(o)));
        (self.x, self.y) = ((cx - self.bmp.w) / 2, (cy - self.bmp.h) / 2);
        self.rev = fresh();
    }

    /// Czy w promieniu `radius` od punktu jest coś widocznego.
    fn hit(&self, x: i32, y: i32, radius: i32) -> bool {
        let r = self.rect();
        if r.is_empty() || !r.grow(radius).contains(x, y) {
            return false;
        }
        let near = |d: i32| -d..=d;
        near(radius).any(|dy| {
            near(radius).any(|dx| self.bmp.get(x + dx - r.x0, y + dy - r.y0).is_some_and(|p| p >> 24 > 12))
        })
    }
}

#[derive(Clone)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub opacity: u8,
    /// Od najniższego do najwyższego.
    pub elements: Vec<Element>,
    /// Element, na którym się rysuje.
    pub current: usize,
}

impl Layer {
    pub fn new(name: String) -> Layer {
        Layer { id: fresh(), name, visible: true, locked: false, opacity: 100, elements: Vec::new(), current: 0 }
    }
}

/// Wskazanie warstwy albo elementu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Node {
    Layer(u64),
    Element(u64),
}

#[derive(Clone)]
pub struct Doc {
    pub w: i32,
    pub h: i32,
    pub background: Rgb,
    /// Wyłączone tło oznacza przezroczysty obraz.
    pub show_background: bool,
    /// Od najniższej do najwyższej; zawsze co najmniej jedna.
    pub layers: Vec<Layer>,
    pub active: usize,
}

impl Doc {
    /// Pusty obraz z jedną warstwą i czekającym na rysowanie elementem.
    pub fn new(w: i32, h: i32, background: Option<Rgb>) -> Doc {
        let mut l = Layer::new("Warstwa 1".into());
        l.elements.push(Element::new("Element 1".into()));
        Doc {
            w: w.max(1),
            h: h.max(1),
            background: background.unwrap_or(Rgb::WHITE),
            show_background: background.is_some(),
            layers: vec![l],
            active: 0,
        }
    }

    /// Dokument z otwartego obrazu. Tło jest włączone tylko pod obrazem bez przezroczystości.
    pub fn from_bitmap(b: Bitmap, name: &str) -> Doc {
        let mut d = Doc::new(b.w, b.h, b.is_opaque().then_some(Rgb::WHITE));
        d.layers[0].elements[0] = Element::with_bitmap(name.into(), 0, 0, b);
        d
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        self.bounds().contains(x, y)
    }

    pub fn layer(&self) -> &Layer {
        &self.layers[self.active]
    }

    pub fn layer_mut(&mut self) -> &mut Layer {
        &mut self.layers[self.active]
    }

    pub fn element(&self) -> Option<&Element> {
        let l = self.layer();
        l.elements.get(l.current)
    }

    pub fn element_mut(&mut self) -> Option<&mut Element> {
        let l = self.layer_mut();
        l.elements.get_mut(l.current)
    }

    pub fn elements(&self) -> impl Iterator<Item = &Element> {
        self.layers.iter().flat_map(|l| &l.elements)
    }

    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Element> {
        self.layers.iter_mut().flat_map(|l| &mut l.elements)
    }

    pub fn find_layer(&self, id: u64) -> Option<usize> {
        self.layers.iter().position(|l| l.id == id)
    }

    /// Położenie elementu: numer warstwy i miejsce na niej.
    pub fn find_element(&self, id: u64) -> Option<(usize, usize)> {
        self.layers
            .iter()
            .enumerate()
            .find_map(|(l, layer)| layer.elements.iter().position(|e| e.id == id).map(|e| (l, e)))
    }

    pub fn select(&mut self, layer: usize, element: usize) {
        self.active = layer.min(self.layers.len() - 1);
        let l = self.layer_mut();
        l.current = element.min(l.elements.len().saturating_sub(1));
    }

    /// Wstawia element nad bieżącym i go wybiera.
    pub fn insert(&mut self, e: Element) {
        let l = self.layer_mut();
        let at = if l.elements.is_empty() { 0 } else { l.current + 1 };
        l.elements.insert(at, e);
        l.current = at;
    }

    /// Pierwsza wolna nazwa w rodzaju „Element 3”.
    pub fn free_name(&self, word: &str) -> String {
        let names = self.layers.iter().map(|l| &l.name).chain(self.elements().map(|e| &e.name));
        let last = names.filter_map(|n| n.strip_prefix(word)?.trim().parse::<u32>().ok()).max();
        format!("{word} {}", last.unwrap_or(0) + 1)
    }

    /// Najwyższy widoczny i niezablokowany element pod punktem.
    pub fn hit(&self, x: i32, y: i32, radius: i32) -> Option<(usize, usize)> {
        // Najpierw dokładnie, potem z tolerancją – inaczej cienkiej linii nie dałoby się chwycić.
        [0, radius].into_iter().find_map(|r| {
            self.layers.iter().enumerate().rev().filter(|(_, l)| l.visible && !l.locked).find_map(|(li, l)| {
                l.elements.iter().enumerate().rev().find(|(_, e)| e.visible && e.hit(x, y, r)).map(|(ei, _)| (li, ei))
            })
        })
    }

    /// Czy obraz ma więcej niż jeden kawałek, który przepadłby po spłaszczeniu.
    pub fn has_structure(&self) -> bool {
        self.layers.len() > 1 || self.elements().filter(|e| !e.is_empty()).count() > 1
    }

    /// Łączy wybrane elementy (od dołu) w jeden, z uwzględnieniem ich krycia.
    pub fn merged(list: &[Element], name: String, opacity: u8) -> Element {
        let shown = || list.iter().filter(|e| e.visible);
        let r = shown().fold(Rect::default(), |r, e| r.union(e.rect()));
        if r.is_empty() {
            return Element { auto_name: false, ..Element::new(name) };
        }
        let mut b = Bitmap::new(r.w(), r.h(), 0);
        for e in shown() {
            b.blit(&e.bmp, e.x - r.x0, e.y - r.y0, None, e.opacity);
        }
        if opacity < 100 {
            let src = std::mem::replace(&mut b, Bitmap::new(r.w(), r.h(), 0));
            b.blit(&src, 0, 0, None, opacity);
        }
        Element::with_bitmap(name, r.x0, r.y0, b)
    }
}
