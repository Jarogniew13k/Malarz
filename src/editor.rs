//! Stan edytora i obsługa narzędzi. Moduł nie zna żadnych widżetów:
//! dostaje zdarzenia wskaźnika we współrzędnych obrazu, dzięki czemu
//! wszystkie narzędzia dają się testować bez okna.

use crate::bitmap::{Bitmap, MAX_SIDE, Rect, Rgb};
use crate::brush::{BrushKind, Stroke, StrokeKind, stamp_line};
use crate::doc::{Doc, Element, Layer};
use crate::history::{History, Tag};
use crate::shapes::{self, Style};
use crate::text::{Move, TextBox, TextStyle};
use crate::tools::Tool;
use gtk::cairo;

mod layers;
use layers::duplicate_current;

pub type Pt = (f64, f64);

/// Zdarzenie wskaźnika we współrzędnych obrazu.
#[derive(Clone, Copy, Debug)]
pub struct Ptr {
    pub x: f64,
    pub y: f64,
    /// Prawy przycisk zamienia rolami kolory 1 i 2.
    pub right: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub double: bool,
    /// Skala widoku – od niej zależy wielkość uchwytów.
    pub zoom: f64,
}

impl Ptr {
    fn px(&self) -> (i32, i32) {
        (self.x.floor() as i32, self.y.floor() as i32)
    }

    /// Środek piksela pod wskaźnikiem.
    fn mid(&self) -> Pt {
        (self.x.floor() + 0.5, self.y.floor() + 0.5)
    }

    fn near(&self, p: Pt, radius: f64) -> bool {
        let r = radius / self.zoom;
        (self.x - p.0).abs() <= r && (self.y - p.1).abs() <= r
    }
}

pub struct Settings {
    pub color1: Rgb,
    pub color2: Rgb,
    pub brush: BrushKind,
    pub pencil_size: i32,
    pub brush_size: i32,
    pub eraser_size: i32,
    pub spray_size: i32,
    pub line_size: i32,
    pub outline: bool,
    pub fill: bool,
    pub smooth: bool,
    /// Tolerancja wypełniania w procentach.
    pub tolerance: i32,
    /// Czy granice wypełniania wyznacza cały widoczny obraz, a nie sam bieżący element.
    pub fill_all: bool,
    /// Wypełnianie przezroczystością zamiast koloru.
    pub fill_erase: bool,
    /// Każdy kształt i tekst staje się osobnym elementem.
    pub separate: bool,
    /// Czy kolor 2 w zaznaczeniu ma być przezroczysty.
    pub transparent: bool,
    pub text: TextStyle,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            color1: Rgb::BLACK,
            color2: Rgb::WHITE,
            brush: BrushKind::Round,
            pencil_size: 1,
            brush_size: 8,
            eraser_size: 16,
            spray_size: 36,
            line_size: 3,
            outline: true,
            fill: false,
            smooth: true,
            tolerance: 10,
            fill_all: true,
            fill_erase: false,
            separate: false,
            transparent: false,
            text: TextStyle::default(),
        }
    }
}

/// Uchwyt ramki: który bok lub róg jest ciągnięty (-1, 0, 1 w każdej osi).
pub type Handle = (i32, i32);

pub const HANDLES: [Handle; 8] =
    [(-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0)];

pub struct Selection {
    pub r: Rect,
    /// Piksele podniesione z obrazu; `None`, dopóki zaznaczenie tylko wskazuje obszar.
    src: Option<Bitmap>,
    /// `src` przeskalowane do bieżącej ramki.
    view: Option<Bitmap>,
    /// Obrys odręczny w układzie 0..1 względem ramki.
    outline: Option<Vec<Pt>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathKind {
    Line,
    Curve,
    Polygon,
}

/// Obiekt unoszący się nad obrazem do czasu zatwierdzenia.
pub enum Float {
    None,
    Pixels(Selection),
    Shape { kind: shapes::ShapeKind, r: Rect, swap: bool },
    /// Krzywa ma punkty: początek, koniec i 0–2 punkty wygięcia.
    Path { kind: PathKind, pts: Vec<Pt>, swap: bool },
    Text(TextBox),
}

enum Drag {
    None,
    Stroke { stroke: Stroke, from: Pt, axis: Option<bool> },
    Rubber { from: (i32, i32) },
    Lasso(Vec<Pt>),
    NewShape { from: (i32, i32) },
    NewText { from: (i32, i32) },
    /// `hold` to różnica między wskaźnikiem a rogiem obiektu.
    Move { last: (i32, i32), copy: bool, trail: bool, moved: bool },
    Resize { h: Handle, orig: Rect },
    /// Element ciągnięty narzędziem przesuwania; `home` to jego położenie na początku.
    Element { from: (i32, i32), home: (i32, i32), copy: bool },
    ElementSize { h: Handle, orig: Rect },
    PathPoint(usize),
    Bend,
    TextSelect,
    Pick { right: bool },
    Canvas { h: Handle, size: (i32, i32) },
}

/// Co widok ma dorysować nad obrazem (współrzędne obrazu).
#[derive(Default)]
pub struct Overlay {
    pub frames: Vec<Vec<Pt>>,
    pub handles: Vec<Pt>,
    pub lasso: Vec<Pt>,
    pub caret: Option<(f64, f64, f64)>,
    pub highlight: Vec<(f64, f64, f64, f64)>,
    pub canvas_preview: Option<(i32, i32)>,
    /// Ramka elementu pod wskaźnikiem, zanim zostanie kliknięty.
    pub hover: Option<Rect>,
}

/// Rozpakowany element: bitmapa na tyle duża, by dało się rysować po całym obrazie.
struct Work {
    x: i32,
    y: i32,
    bmp: Bitmap,
}

/// Obrót lub odbicie.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    Rotate(u8),
    FlipH,
    FlipV,
}

impl Turn {
    fn apply(self, b: &Bitmap) -> Bitmap {
        match self {
            Turn::Rotate(q) => b.rotate(q),
            Turn::FlipH => b.flip_h(),
            Turn::FlipV => b.flip_v(),
        }
    }

    /// Dokąd trafia punkt układu 0..1.
    fn point(self, (x, y): Pt) -> Pt {
        match self {
            Turn::Rotate(q) => match q % 4 {
                1 => (1.0 - y, x),
                2 => (1.0 - x, 1.0 - y),
                3 => (y, 1.0 - x),
                _ => (x, y),
            },
            Turn::FlipH => (1.0 - x, y),
            Turn::FlipV => (x, 1.0 - y),
        }
    }

    /// Nowy róg prostokąta leżącego na obrazie o wymiarach `w` × `h`.
    fn place(self, r: Rect, w: i32, h: i32) -> (i32, i32) {
        match self {
            Turn::Rotate(q) => match q % 4 {
                1 => (h - r.y1, r.x0),
                2 => (w - r.x1, h - r.y1),
                3 => (r.y0, w - r.x1),
                _ => (r.x0, r.y0),
            },
            Turn::FlipH => (w - r.x1, r.y0),
            Turn::FlipV => (r.x0, h - r.y1),
        }
    }

    fn swaps_sides(self) -> bool {
        matches!(self, Turn::Rotate(q) if q % 2 == 1)
    }
}

/// Na co działają polecenia z menu „Obraz”.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Selection,
    Element,
    Image,
}

pub struct Editor {
    pub doc: Doc,
    pub s: Settings,
    pub float: Float,
    history: History,
    tool: Tool,
    prev_tool: Tool,
    drag: Drag,
    /// Dokument sprzed trwającej operacji; stąd bierze się wpis do historii.
    pending: Option<Doc>,
    /// Element, po którym właśnie przesuwa się pędzel, i jego stan sprzed pociągnięcia.
    work: Option<Work>,
    base: Option<Bitmap>,
    /// Komunikat dla użytkownika, np. że warstwa jest zablokowana.
    notice: Option<String>,
    hover: Option<Rect>,
    seed: u32,
}

const GRAB: f64 = 7.0;
/// Odległość uchwytów płótna od jego krawędzi, w pikselach ekranu.
pub const CANVAS_KNOB: f64 = 10.0;

impl Editor {
    pub fn new(doc: Doc) -> Editor {
        Editor {
            doc,
            s: Settings::default(),
            float: Float::None,
            history: History::default(),
            tool: Tool::Pencil,
            prev_tool: Tool::Pencil,
            drag: Drag::None,
            pending: None,
            work: None,
            base: None,
            notice: None,
            hover: None,
            seed: 0x1234_5677,
        }
    }

    /// Podmienia dokument (nowy lub otwarty plik) i czyści historię.
    pub fn load(&mut self, doc: Doc) {
        self.drag = Drag::None;
        self.float = Float::None;
        self.pending = None;
        self.work = None;
        self.base = None;
        self.hover = None;
        self.history = History::default();
        self.doc = doc;
    }

    // ---- Narzędzia i ustawienia -----------------------------------------

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn set_tool(&mut self, t: Tool) {
        if t != self.tool {
            self.commit();
            if !matches!(self.tool, Tool::Picker | Tool::Zoom) {
                self.prev_tool = self.tool;
            }
            self.tool = t;
            self.hover = None;
        }
    }

    /// Odbiera komunikat czekający na pokazanie.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    fn say(&mut self, s: impl Into<String>) {
        self.notice = Some(s.into());
    }

    /// Sprawdza, czy bieżący element wolno zmieniać; jeśli nie, mówi dlaczego.
    fn guard(&mut self) -> bool {
        let l = self.doc.layer();
        let why = if l.locked {
            format!("„{}” jest zablokowana.", l.name)
        } else if !l.visible {
            format!("„{}” jest ukryta.", l.name)
        } else {
            match self.doc.element().filter(|e| !e.visible) {
                Some(e) => format!("„{}” jest ukryty.", e.name),
                None => return true,
            }
        };
        self.say(why);
        false
    }

    /// Bieżąca grubość i jej zakres, o ile narzędzie ją ma.
    pub fn size(&mut self) -> Option<(&mut i32, i32, i32)> {
        let s = &mut self.s;
        Some(match self.tool {
            Tool::Pencil => (&mut s.pencil_size, 1, 32),
            Tool::Brush => (&mut s.brush_size, 1, 120),
            Tool::Eraser => (&mut s.eraser_size, 1, 150),
            Tool::Spray => (&mut s.spray_size, 4, 200),
            Tool::Line | Tool::Curve | Tool::Polygon | Tool::Shape(_) => (&mut s.line_size, 1, 60),
            _ => return None,
        })
    }

    pub fn swap_colors(&mut self) {
        std::mem::swap(&mut self.s.color1, &mut self.s.color2);
        self.refresh_text();
    }

    fn colors(&self, swap: bool) -> (Rgb, Rgb) {
        if swap { (self.s.color2, self.s.color1) } else { (self.s.color1, self.s.color2) }
    }

    fn style(&self, swap: bool) -> Style {
        let (a, b) = self.colors(swap);
        // Kształt bez obrysu i wypełnienia byłby niewidoczny.
        let outline = self.s.outline || !self.s.fill;
        Style {
            outline: outline.then_some(a),
            fill: self.s.fill.then_some(if outline { b } else { a }),
            width: self.s.line_size as f64,
            smooth: self.s.smooth,
        }
    }

    fn key(&self) -> Option<u32> {
        self.s.transparent.then(|| self.s.color2.px())
    }

    // ---- Historia --------------------------------------------------------

    fn begin(&mut self) {
        if self.pending.is_none() {
            self.pending = Some(self.doc.clone());
        }
    }

    fn end(&mut self) {
        self.end_as(None);
    }

    fn end_as(&mut self, tag: Option<Tag>) {
        if let Some(b) = self.pending.take() {
            self.history.push(b, &self.doc, tag);
        }
    }

    /// Wykonuje zmianę dokumentu jako jeden krok historii.
    fn edit(&mut self, f: impl FnOnce(&mut Doc)) {
        self.edit_as(None, f);
    }

    fn edit_as(&mut self, tag: Option<Tag>, f: impl FnOnce(&mut Doc)) {
        self.commit();
        self.begin();
        f(&mut self.doc);
        self.end_as(tag);
    }

    /// Pusta warstwa dostaje element, gdy trzeba mieć na czym rysować.
    fn ensure_element(&mut self) {
        if self.doc.element().is_none() {
            let name = self.doc.free_name("Element");
            self.doc.insert(Element::new(name));
        }
    }

    /// Rozpakowuje bieżący element tak, by objął cały obraz i obszar `extra`.
    fn open(&mut self, extra: Rect) -> Work {
        self.ensure_element();
        let canvas = self.doc.bounds();
        let Some(e) = self.doc.element() else {
            return Work { x: 0, y: 0, bmp: Bitmap::new(canvas.x1, canvas.y1, 0) };
        };
        let r = canvas.union(extra).union(e.rect());
        Work { x: r.x0, y: r.y0, bmp: if e.is_empty() { Bitmap::new(r.w(), r.h(), 0) } else { e.crop(r) } }
    }

    fn close(&mut self, w: Work) {
        if let Some(e) = self.doc.element_mut() {
            e.put(w.x, w.y, w.bmp);
        }
    }

    /// Czy unosi się coś, co zmieniłoby obraz po zatwierdzeniu.
    fn has_uncommitted(&self) -> bool {
        match &self.float {
            Float::None => false,
            Float::Pixels(s) => s.src.is_some(),
            Float::Text(t) => !t.text.is_empty(),
            Float::Shape { .. } | Float::Path { .. } => true,
        }
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo() || self.has_uncommitted()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        // Niedokończony obiekt staje się wpisem, żeby dało się go też ponowić.
        self.commit();
        self.history.undo(&mut self.doc);
    }

    pub fn redo(&mut self) {
        self.commit();
        self.history.redo(&mut self.doc);
    }

    pub fn is_modified(&self) -> bool {
        self.history.is_modified() || self.has_uncommitted()
    }

    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// Wtapia unoszący się obiekt w bieżący element.
    pub fn commit(&mut self) {
        self.finish_drag();
        let real = self.has_uncommitted();
        let float = std::mem::replace(&mut self.float, Float::None);
        if real {
            self.begin();
            if self.goes_separately(&float) {
                let name = self.doc.free_name("Element");
                self.doc.insert(Element::new(name));
            }
            let mut w = self.open(float_area(&float, self.s.line_size));
            let fresh = self.doc.element().is_some_and(|e| e.is_empty() && e.auto_name);
            self.draw_float(&float, &mut w.bmp, w.x, w.y);
            self.close(w);
            // „Trójkąt” mówi na liście więcej niż „Element 4”.
            if let (true, Some(name), Some(e)) = (fresh, float_name(&float), self.doc.element_mut()) {
                e.name = name;
                e.auto_name = false;
            }
        }
        self.end();
    }

    /// Czy kształt lub tekst ma trafić na własny element.
    fn goes_separately(&self, f: &Float) -> bool {
        self.s.separate
            && matches!(f, Float::Shape { .. } | Float::Path { .. } | Float::Text(_))
            && self.doc.element().is_some_and(|e| !e.is_empty())
    }

    /// Kończy trwające przeciąganie tak, jakby zwolniono przycisk.
    fn finish_drag(&mut self) {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Stroke { .. } => self.finish_stroke(),
            Drag::Element { .. } | Drag::ElementSize { .. } => self.end(),
            Drag::Rubber { .. } | Drag::NewText { .. } => self.float = Float::None,
            _ => {}
        }
    }

    fn finish_stroke(&mut self) {
        self.base = None;
        if let Some(w) = self.work.take() {
            self.close(w);
        }
        self.end();
    }

    /// Klawisz Esc: porzuca bieżącą operację. Zwraca fałsz, gdy nie było czego.
    pub fn cancel(&mut self) -> bool {
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Stroke { .. } | Drag::Element { .. } | Drag::ElementSize { .. } => {
                self.work = None;
                self.base = None;
                if let Some(d) = self.pending.take() {
                    self.doc = d;
                }
                return true;
            }
            Drag::Rubber { .. } | Drag::NewShape { .. } | Drag::NewText { .. } => {
                self.float = Float::None;
                return true;
            }
            Drag::Lasso(_) | Drag::Canvas { .. } => return true,
            Drag::Resize { orig, .. } => {
                self.set_float_rect(orig);
                return true;
            }
            _ => {}
        }
        match self.float {
            Float::None => false,
            Float::Shape { .. } | Float::Path { .. } => {
                self.float = Float::None;
                true
            }
            Float::Pixels(_) | Float::Text(_) => {
                self.commit();
                true
            }
        }
    }

    // ---- Rysowanie podglądu ----------------------------------------------

    /// Fragment obrazu złożony ze wszystkich warstw, razem z tym, co się unosi.
    /// Bez tła puste miejsca są przezroczyste.
    pub fn compose(&self, r: Rect) -> Bitmap {
        let d = &self.doc;
        let mut out = Bitmap::new(r.w(), r.h(), if d.show_background { d.background.px() } else { 0 });
        for (i, l) in d.layers.iter().enumerate().filter(|(_, l)| l.visible) {
            if l.opacity >= 100 {
                self.compose_layer(l, i == d.active, r, &mut out);
            } else {
                let mut group = Bitmap::new(r.w(), r.h(), 0);
                self.compose_layer(l, i == d.active, r, &mut group);
                out.blit(&group, 0, 0, None, l.opacity);
            }
        }
        out
    }

    fn compose_layer(&self, l: &Layer, active: bool, r: Rect, out: &mut Bitmap) {
        let floating = active && !matches!(self.float, Float::None);
        for (i, e) in l.elements.iter().enumerate().filter(|(_, e)| e.visible) {
            if !(active && i == l.current && (floating || self.work.is_some())) {
                out.blit(&e.bmp, e.x - r.x0, e.y - r.y0, None, e.opacity);
                continue;
            }
            let mut b = match &self.work {
                Some(w) => w.bmp.crop(r.shift(-w.x, -w.y), 0),
                None => e.crop(r),
            };
            if self.goes_separately(&self.float) {
                out.blit(&b, 0, 0, None, e.opacity);
                self.draw_float(&self.float, out, r.x0, r.y0);
            } else {
                self.draw_float(&self.float, &mut b, r.x0, r.y0);
                out.blit(&b, 0, 0, None, e.opacity);
            }
        }
        if floating && l.elements.is_empty() {
            self.draw_float(&self.float, out, r.x0, r.y0);
        }
    }

    /// Cały obraz spłaszczony do jednej bitmapy.
    pub fn flatten(&self) -> Bitmap {
        self.compose(self.doc.bounds())
    }

    fn draw_float(&self, float: &Float, out: &mut Bitmap, ox: i32, oy: i32) {
        match float {
            Float::None => {}
            Float::Pixels(s) => {
                if let Some(v) = &s.view {
                    out.blit(v, s.r.x0 - ox, s.r.y0 - oy, self.key(), 100);
                }
            }
            Float::Shape { kind, r, swap } => {
                let r = r.shift(-ox, -oy);
                let st = self.style(*swap);
                out.draw(r.norm().grow(2), |cr| shapes::draw(cr, *kind, r, &st));
            }
            Float::Path { kind, pts, swap } => {
                let pts: Vec<Pt> = pts.iter().map(|p| (p.0 - ox as f64, p.1 - oy as f64)).collect();
                self.draw_path(*kind, &pts, *swap, out);
            }
            Float::Text(t) => {
                let mut t = t.clone();
                t.r = t.r.norm().shift(-ox, -oy);
                let (fg, bg) = self.colors(false);
                out.draw(t.r, |cr| t.draw(cr, &self.s.text, fg, bg));
            }
        }
    }

    fn draw_path(&self, kind: PathKind, pts: &[Pt], swap: bool, out: &mut Bitmap) {
        let mut st = self.style(swap);
        if kind == PathKind::Line && !st.smooth {
            stamp_line(out, pts[0], pts[1], self.s.line_size, true, self.colors(swap).0.px(), None);
            return;
        }
        if kind != PathKind::Polygon {
            st.outline = Some(self.colors(swap).0);
            st.fill = None;
        }
        let m = self.s.line_size + 2;
        let area = bounds(pts).grow(m);
        out.draw(area, |cr| {
            cr.set_line_join(cairo::LineJoin::Round);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.move_to(pts[0].0, pts[0].1);
            match kind {
                PathKind::Line => cr.line_to(pts[1].0, pts[1].1),
                PathKind::Curve => {
                    let a = *pts.get(2).unwrap_or(&pts[0]);
                    let b = *pts.get(3).or(pts.get(2)).unwrap_or(&pts[1]);
                    cr.curve_to(a.0, a.1, b.0, b.1, pts[1].0, pts[1].1);
                }
                PathKind::Polygon => {
                    for p in &pts[1..] {
                        cr.line_to(p.0, p.1);
                    }
                    if pts.len() > 2 {
                        cr.close_path();
                    }
                }
            }
            st.paint(cr);
        });
    }

    pub fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        let frame = |r: Rect| {
            let r = r.norm();
            let (a, b, c, d) = (r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64);
            vec![(a, b), (c, b), (c, d), (a, d)]
        };
        o.hover = self.hover.filter(|_| !self.is_dragging());
        if let Some(r) = self.element_rect() {
            o.frames.push(frame(r));
        }
        let busy = matches!(self.drag, Drag::Rubber { .. } | Drag::NewShape { .. } | Drag::NewText { .. });
        match &self.float {
            Float::None => {}
            Float::Pixels(s) => {
                if let Some(pts) = &s.outline {
                    let at = |p: &Pt| (s.r.x0 as f64 + p.0 * s.r.w() as f64, s.r.y0 as f64 + p.1 * s.r.h() as f64);
                    o.frames.push(pts.iter().map(at).collect());
                }
                o.frames.push(frame(s.r));
            }
            Float::Shape { r, .. } if !busy => o.frames.push(frame(*r)),
            Float::Shape { .. } => {}
            Float::Path { kind: PathKind::Line, pts, .. } => o.handles.extend(pts),
            Float::Path { kind: PathKind::Polygon, pts, .. } => o.handles.push(pts[0]),
            Float::Path { .. } => {}
            Float::Text(t) => {
                o.frames.push(frame(t.r));
                if !busy {
                    o.caret = Some(t.caret(&self.s.text));
                    o.highlight = t.highlight(&self.s.text);
                }
            }
        }
        if !busy {
            if let Some(r) = self.float_rect() {
                o.handles.extend(HANDLES.map(|h| handle_pos(r, h)));
            }
        }
        match &self.drag {
            Drag::Lasso(p) => o.lasso = p.clone(),
            Drag::Canvas { size, .. } => o.canvas_preview = Some(*size),
            _ => {}
        }
        o
    }

    /// Ramka obiektu, który ma osiem uchwytów.
    pub fn float_rect(&self) -> Option<Rect> {
        match &self.float {
            Float::Pixels(s) => Some(s.r),
            Float::Shape { r, .. } => Some(*r),
            Float::Text(t) => Some(t.r),
            _ => self.element_rect(),
        }
    }

    /// Ramka bieżącego elementu, gdy wybrane jest narzędzie przesuwania.
    fn element_rect(&self) -> Option<Rect> {
        let l = self.doc.layer();
        let e = self.doc.element().filter(|e| e.visible && !e.is_empty())?;
        (self.tool == Tool::Move && l.visible && !l.locked).then(|| e.rect())
    }

    pub fn canvas_preview(&self) -> Option<(i32, i32)> {
        match self.drag {
            Drag::Canvas { size, .. } => Some(size),
            _ => None,
        }
    }

    fn set_float_rect(&mut self, r: Rect) {
        let smooth = self.s.smooth;
        match &mut self.float {
            Float::Pixels(s) => {
                s.r = r;
                s.view = s.src.as_ref().map(|b| b.scale(r.w(), r.h(), smooth));
            }
            Float::Shape { r: q, .. } => *q = r,
            Float::Text(t) => {
                t.r = r;
                t.fit(&self.s.text);
            }
            _ => {}
        }
    }

    // ---- Wskaźnik ----------------------------------------------------------

    fn canvas_handle(&self, p: &Ptr) -> Option<Handle> {
        let (w, h) = (self.doc.w as f64, self.doc.h as f64);
        if p.x < w && p.y < h {
            return None;
        }
        // Uchwyty leżą tuż za krawędzią; boczne są podłużne, więc chwyta się je łatwiej.
        let d = CANVAS_KNOB / p.zoom;
        let hit = |c: Pt, rx: f64, ry: f64| {
            (p.x - c.0).abs() * p.zoom <= rx && (p.y - c.1).abs() * p.zoom <= ry
        };
        if hit((w + d, h + d), 9.0, 9.0) {
            Some((1, 1))
        } else if hit((w + d, h / 2.0), 8.0, 22.0) {
            Some((1, 0))
        } else if hit((w / 2.0, h + d), 22.0, 8.0) {
            Some((0, 1))
        } else {
            None
        }
    }

    fn float_handle(&self, p: &Ptr) -> Option<Handle> {
        let r = self.float_rect()?;
        HANDLES.into_iter().find(|&h| p.near(handle_pos(r, h), GRAB))
    }

    /// Nazwa kursora (CSS) dla położenia wskaźnika.
    pub fn cursor(&self, p: &Ptr) -> &'static str {
        let h = match &self.drag {
            Drag::Resize { h, .. } | Drag::Canvas { h, .. } => Some(*h),
            Drag::Move { .. } | Drag::Element { .. } => return "grabbing",
            Drag::ElementSize { h, .. } => Some(*h),
            Drag::None => self.float_handle(p).or_else(|| self.canvas_handle(p)),
            _ => None,
        };
        if let Some((x, y)) = h {
            return match x * y {
                1 => "nwse-resize",
                -1 => "nesw-resize",
                _ if x == 0 => "ns-resize",
                _ => "ew-resize",
            };
        }
        if let Some(r) = self.float_rect() {
            let n = r.norm();
            let inside = !Rect::new(p.px().0, p.px().1, 1, 1).intersect(n).is_empty();
            match self.float {
                Float::Text(_) if inside => return "text",
                Float::Text(_) if self.on_border(n, p) => return "move",
                _ if inside => return "move",
                _ => {}
            }
        }
        match self.tool {
            Tool::Move if self.hover.is_some() => "move",
            Tool::Move => "default",
            Tool::Text => "text",
            Tool::Zoom => "zoom-in",
            Tool::Eraser => "none",
            _ => "crosshair",
        }
    }

    fn on_border(&self, r: Rect, p: &Ptr) -> bool {
        let m = 9.0 / p.zoom;
        p.x >= r.x0 as f64 - m && p.x < r.x1 as f64 + m && p.y >= r.y0 as f64 - m && p.y < r.y1 as f64 + m
    }

    pub fn is_dragging(&self) -> bool {
        !matches!(self.drag, Drag::None)
    }

    pub fn is_spraying(&self) -> bool {
        matches!(&self.drag, Drag::Stroke { stroke, .. } if stroke.is_spray())
    }

    /// Czy narzędzie potrzebuje wszystkich punktów pośrednich ruchu.
    pub fn is_freehand(&self) -> bool {
        matches!(self.drag, Drag::Stroke { .. } | Drag::Lasso(_))
    }

    pub fn press(&mut self, p: Ptr) {
        if self.is_dragging() {
            return;
        }
        if self.tool == Tool::Move {
            self.press_element(&p);
            return;
        }
        if self.press_float(&p) {
            return;
        }
        if let Some(h) = self.canvas_handle(&p) {
            self.commit();
            self.drag = Drag::Canvas { h, size: (self.doc.w, self.doc.h) };
            return;
        }
        self.commit();
        let harmless = matches!(self.tool, Tool::Select | Tool::Lasso | Tool::Picker | Tool::Zoom);
        if !harmless && !self.guard() {
            return;
        }
        match self.tool {
            Tool::Move | Tool::Zoom => {}
            Tool::Select => {
                self.drag = Drag::Rubber { from: p.px() };
            }
            Tool::Lasso => self.drag = Drag::Lasso(vec![(p.x, p.y)]),
            Tool::Pencil | Tool::Brush | Tool::Spray | Tool::Eraser => self.start_stroke(&p),
            Tool::Fill => self.fill(&p),
            Tool::Picker => {
                self.drag = Drag::Pick { right: p.right };
                self.pick(&p);
            }
            Tool::Text => {
                self.drag = Drag::NewText { from: p.px() };
                self.float = Float::Text(TextBox::new(Rect::from_pixels(p.px(), p.px())));
            }
            Tool::Line | Tool::Curve | Tool::Polygon => {
                let kind = match self.tool {
                    Tool::Line => PathKind::Line,
                    Tool::Curve => PathKind::Curve,
                    _ => PathKind::Polygon,
                };
                self.float = Float::Path { kind, pts: vec![p.mid(); 2], swap: p.right };
                self.drag = Drag::PathPoint(1);
            }
            Tool::Shape(_) => self.drag = Drag::NewShape { from: p.px() },
        }
    }

    fn fill(&mut self, p: &Ptr) {
        let (x, y) = p.px();
        if !self.doc.contains(x, y) {
            return;
        }
        let area = self.doc.bounds();
        let seen = match self.doc.element().filter(|_| !self.s.fill_all) {
            Some(e) => e.crop(area),
            None => self.compose(area),
        };
        let mask = seen.flood_mask(x, y, (self.s.tolerance * 255 / 100) as u8);
        let paint = if self.s.fill_erase { 0 } else { self.colors(p.right).0.px() };
        self.begin();
        let mut w = self.open(Rect::default());
        for y in 0..area.y1 {
            let line = &mask[y as usize * area.x1 as usize..][..area.x1 as usize];
            let row = w.bmp.row_mut(y - w.y, -w.x, area.x1 - w.x);
            for (px, _) in row.iter_mut().zip(line).filter(|(_, m)| **m) {
                *px = paint;
            }
        }
        self.close(w);
        self.end();
    }

    /// Narzędzie przesuwania: uchwyt, element pod wskaźnikiem albo wnętrze bieżącego.
    fn press_element(&mut self, p: &Ptr) {
        if let (Some(h), Some(orig)) = (self.float_handle(p), self.element_rect()) {
            self.begin();
            self.drag = Drag::ElementSize { h, orig };
            return;
        }
        if let Some(h) = self.canvas_handle(p) {
            self.drag = Drag::Canvas { h, size: (self.doc.w, self.doc.h) };
            return;
        }
        let (x, y) = p.px();
        match self.doc.hit(x, y, reach(p)) {
            Some((l, e)) => self.doc.select(l, e),
            // Klik w pusty środek bieżącego elementu też go chwyta.
            None if self.element_rect().is_some_and(|r| r.contains(x, y)) => {}
            None => return,
        }
        if let Some(e) = self.doc.element() {
            self.drag = Drag::Element { from: (x, y), home: (e.x, e.y), copy: p.ctrl };
            self.begin();
        }
        self.hover = None;
    }

    /// Naciśnięcie, które dotyczy obiektu już unoszącego się nad obrazem.
    fn press_float(&mut self, p: &Ptr) -> bool {
        if let (Some(h), Some(orig)) = (self.float_handle(p), self.float_rect()) {
            self.drag = Drag::Resize { h, orig };
            return true;
        }
        // Zablokowanego elementu nie wolno ruszyć także przez zaznaczenie.
        if self.has_selection() && self.float_rect().is_some_and(|r| r.contains(p.px().0, p.px().1)) && !self.guard() {
            return true;
        }
        let px = p.px();
        let on_border = self.float_rect().is_some_and(|r| self.on_border(r.norm(), p));
        let grab = Drag::Move { last: px, copy: p.ctrl, trail: p.shift, moved: false };
        match &mut self.float {
            Float::Pixels(Selection { r, .. }) | Float::Shape { r, .. } => {
                let n = r.norm();
                if px.0 < n.x0 || px.1 < n.y0 || px.0 >= n.x1 || px.1 >= n.y1 {
                    return false;
                }
                self.drag = grab;
                true
            }
            Float::Text(t) => {
                let n = t.r.norm();
                if px.0 >= n.x0 && px.1 >= n.y0 && px.0 < n.x1 && px.1 < n.y1 {
                    if p.double {
                        t.click(p.x, p.y, false, &self.s.text);
                        t.move_cursor(Move::WordLeft, false, &self.s.text);
                        t.move_cursor(Move::WordRight, true, &self.s.text);
                    } else {
                        t.click(p.x, p.y, p.shift, &self.s.text);
                        self.drag = Drag::TextSelect;
                    }
                    return true;
                }
                if on_border {
                    self.drag = grab;
                }
                on_border
            }
            Float::Path { kind: PathKind::Line, pts, .. } => {
                if let Some(i) = pts.iter().position(|&q| p.near(q, GRAB)) {
                    self.drag = Drag::PathPoint(i);
                    return true;
                }
                if segment_distance((p.x, p.y), pts[0], pts[1]) <= GRAB / p.zoom {
                    self.drag = grab;
                    return true;
                }
                false
            }
            Float::Path { kind: PathKind::Curve, pts, .. } => {
                pts.push((p.x, p.y));
                self.drag = Drag::Bend;
                true
            }
            Float::Path { kind: PathKind::Polygon, pts, .. } => {
                if pts.len() > 2 && (p.double || p.near(pts[0], GRAB)) {
                    self.commit();
                } else {
                    pts.push(p.mid());
                    self.drag = Drag::PathPoint(pts.len() - 1);
                }
                true
            }
            Float::None => false,
        }
    }

    fn start_stroke(&mut self, p: &Ptr) {
        let (c1, c2) = self.colors(p.right);
        let (kind, color) = match self.tool {
            Tool::Pencil => (StrokeKind::Pencil, c1),
            Tool::Brush => (StrokeKind::Brush(self.s.brush), c1),
            Tool::Spray => (StrokeKind::Spray, c1),
            _ if p.right => (StrokeKind::Eraser(Some(c2)), c1),
            _ => (StrokeKind::Eraser(None), c1),
        };
        let size = self.size().map_or(1, |s| *s.0);
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.begin();
        let mut w = self.open(Rect::default());
        let base = w.bmp.clone();
        let at = (p.x - w.x as f64, p.y - w.y as f64);
        let stroke = Stroke::start(kind, color, size, self.s.smooth, self.seed, at, &base, &mut w.bmp);
        self.drag = Drag::Stroke { stroke, from: (p.x, p.y), axis: None };
        self.work = Some(w);
        self.base = Some(base);
    }

    pub fn motion(&mut self, p: Ptr) {
        let px = p.px();
        match &mut self.drag {
            Drag::None => {
                self.hover = None;
                if self.tool == Tool::Move && self.float_handle(&p).is_none() {
                    let hit = self.doc.hit(px.0, px.1, reach(&p));
                    let current = (self.doc.active, self.doc.layer().current);
                    self.hover = hit.filter(|h| *h != current).map(|(l, e)| self.doc.layers[l].elements[e].rect());
                }
            }
            Drag::Element { from, home, copy } => {
                let (mut dx, mut dy) = (px.0 - from.0, px.1 - from.1);
                if (dx, dy) == (0, 0) && !*copy {
                    if let Some(e) = self.doc.element_mut() {
                        (e.x, e.y) = *home;
                    }
                    return;
                }
                if p.shift {
                    if dx.abs() >= dy.abs() { dy = 0 } else { dx = 0 }
                }
                let to = (home.0 + dx, home.1 + dy);
                // Kopia powstaje dopiero, gdy wskaźnik naprawdę ruszy.
                if *copy && (dx, dy) != (0, 0) {
                    *copy = false;
                    duplicate_current(&mut self.doc);
                }
                if let Some(e) = self.doc.element_mut() {
                    (e.x, e.y) = to;
                }
            }
            Drag::ElementSize { h, orig } => {
                let r = resize_rect(*orig, *h, (p.x, p.y), p.shift, false);
                self.scale_element(r, false);
            }
            Drag::Stroke { stroke, from, axis } => {
                let (mut x, mut y) = (p.x, p.y);
                if p.shift {
                    // Kierunek ustala się po pierwszych kilku pikselach ruchu.
                    let (dx, dy) = ((x - from.0).abs(), (y - from.1).abs());
                    if axis.is_none() && dx.max(dy) >= 3.0 {
                        *axis = Some(dx >= dy);
                    }
                    match axis {
                        Some(true) => y = from.1,
                        Some(false) => x = from.0,
                        None => return,
                    }
                } else {
                    *axis = None;
                }
                if let (Some(base), Some(w)) = (&self.base, &mut self.work) {
                    stroke.line_to((x - w.x as f64, y - w.y as f64), base, &mut w.bmp);
                }
            }
            Drag::Rubber { from } => {
                let to = if p.shift { square(*from, px) } else { px };
                let r = Rect::from_pixels(*from, to).norm().intersect(self.doc.bounds());
                self.float = if r.is_empty() || to == *from {
                    Float::None
                } else {
                    Float::Pixels(Selection { r, src: None, view: None, outline: None })
                };
            }
            Drag::Lasso(pts) => pts.push((p.x, p.y)),
            Drag::NewShape { from } => {
                let to = if p.shift { square(*from, px) } else { px };
                if let Tool::Shape(kind) = self.tool {
                    self.float = Float::Shape { kind, r: Rect::from_pixels(*from, to), swap: p.right };
                }
            }
            Drag::NewText { from } => {
                let r = Rect::from_pixels(*from, px);
                self.float = Float::Text(TextBox::new(r));
            }
            Drag::Move { last, copy, trail, moved } => {
                let (dx, dy) = (px.0 - last.0, px.1 - last.1);
                if (dx, dy) == (0, 0) {
                    return;
                }
                let stamp = *trail || (*copy && !*moved);
                let first = !*moved;
                *last = px;
                *moved = true;
                self.shift_float(dx, dy, first, stamp);
            }
            Drag::Resize { h, orig } => {
                let (h, orig) = (*h, *orig);
                let flip = matches!(self.float, Float::Shape { .. });
                let r = resize_rect(orig, h, (p.x, p.y), p.shift, flip);
                self.lift(false);
                self.set_float_rect(r);
            }
            Drag::PathPoint(i) => {
                let i = *i;
                if let Float::Path { pts, .. } = &mut self.float {
                    let other = if i == 0 { pts[1] } else { pts[i - 1] };
                    pts[i] = if p.shift { snap45(other, p.mid()) } else { p.mid() };
                }
            }
            Drag::Bend => {
                if let Float::Path { pts, .. } = &mut self.float {
                    if let Some(l) = pts.last_mut() {
                        *l = (p.x, p.y);
                    }
                }
            }
            Drag::TextSelect => {
                if let Float::Text(t) = &mut self.float {
                    t.click(p.x, p.y, true, &self.s.text);
                }
            }
            Drag::Pick { .. } => self.pick(&p),
            Drag::Canvas { h, size } => {
                if h.0 != 0 {
                    size.0 = (p.x.round() as i32).clamp(1, MAX_SIDE);
                }
                if h.1 != 0 {
                    size.1 = (p.y.round() as i32).clamp(1, MAX_SIDE);
                }
            }
        }
    }

    pub fn release(&mut self, p: Ptr) {
        self.motion(p);
        match std::mem::replace(&mut self.drag, Drag::None) {
            Drag::Stroke { .. } => self.finish_stroke(),
            Drag::Element { .. } => self.end(),
            Drag::ElementSize { orig, .. } => {
                // Podczas ciągnięcia liczyła się szybkość, na koniec liczy się jakość.
                if let Some(r) = self.element_rect().filter(|r| *r != orig) {
                    self.scale_element(r, true);
                }
                self.end();
            }
            Drag::Lasso(pts) => self.finish_lasso(&pts),
            Drag::NewShape { .. } => {
                if matches!(&self.float, Float::Shape { r, .. } if r.w() <= 1 && r.h() <= 1) {
                    self.float = Float::None;
                }
            }
            Drag::NewText { .. } => {
                if let Float::Text(t) = &mut self.float {
                    // Samo kliknięcie też wystarcza, by zacząć pisać.
                    t.r = t.r.norm();
                    if t.r.w() < 12 {
                        let room = self.doc.w - t.r.x0;
                        t.r.x1 = t.r.x0 + room.clamp(60, 320);
                    }
                    t.fit(&self.s.text);
                }
            }
            Drag::PathPoint(_) => {
                if let Float::Path { kind, pts, .. } = &self.float {
                    if *kind != PathKind::Polygon && pts[0] == pts[1] {
                        self.float = Float::None;
                    }
                }
            }
            Drag::Bend => {
                if matches!(&self.float, Float::Path { pts, .. } if pts.len() >= 4) {
                    self.commit();
                }
            }
            Drag::Pick { .. } => self.set_tool(self.prev_tool),
            Drag::Canvas { size, .. } => self.set_canvas_size(size.0, size.1),
            _ => {}
        }
    }

    /// Cykliczne wywołanie dla aerografu.
    pub fn tick(&mut self) {
        if let (Drag::Stroke { stroke, .. }, Some(w)) = (&mut self.drag, &mut self.work) {
            stroke.tick(&mut w.bmp);
        }
    }

    fn pick(&mut self, p: &Ptr) {
        let (x, y) = p.px();
        if !self.doc.contains(x, y) {
            return;
        }
        let seen = self.compose(Rect::new(x, y, 1, 1)).px[0];
        // Półprzezroczysty piksel oddaje swój właściwy kolor, przezroczysty – żadnego.
        let a = seen >> 24;
        if a > 0 {
            let ch = |sh: u32| (((seen >> sh) & 0xFF) * 255 / a).min(255) as u8;
            let c = Rgb(ch(16), ch(8), ch(0));
            match self.drag {
                Drag::Pick { right: true } => self.s.color2 = c,
                _ => self.s.color1 = c,
            }
        }
    }

    // ---- Zaznaczenie -------------------------------------------------------

    fn finish_lasso(&mut self, pts: &[Pt]) {
        let r = bounds(pts).intersect(self.doc.bounds());
        if pts.len() < 3 || r.w() < 2 || r.h() < 2 || r.is_empty() {
            return;
        }
        let rel = |p: &Pt| {
            let f = |v: f64, o: i32, s: i32| ((v - o as f64) / s as f64).clamp(0.0, 1.0);
            (f(p.0, r.x0, r.w()), f(p.1, r.y0, r.h()))
        };
        let outline = Some(pts.iter().map(rel).collect());
        self.float = Float::Pixels(Selection { r, src: None, view: None, outline });
    }

    /// Kopia pikseli bieżącego elementu spod niepodniesionego zaznaczenia.
    fn extract(&self, s: &Selection) -> Bitmap {
        let mut out = self.doc.element().map_or_else(|| Bitmap::new(s.r.w(), s.r.h(), 0), |e| e.crop(s.r));
        cut_outside(&mut out, s);
        out
    }

    /// Podnosi zaznaczone piksele z elementu; z `keep` zostawia je też na miejscu.
    fn lift(&mut self, keep: bool) {
        let Float::Pixels(s) = &self.float else { return };
        if s.src.is_some() || !self.guard() {
            return;
        }
        let Float::Pixels(s) = &self.float else { return };
        let src = self.extract(s);
        let (r, mask) = (s.r, lasso_mask(s));
        self.begin();
        if !keep && src.content().is_some() {
            let mut w = self.open(Rect::default());
            let at = r.shift(-w.x, -w.y);
            match mask {
                None => w.bmp.fill_rect(at, 0),
                Some(m) => {
                    for y in 0..r.h() {
                        let line = m.row(y, 0, r.w());
                        let row = w.bmp.row_mut(at.y0 + y, at.x0, at.x1);
                        row.iter_mut().zip(line).filter(|(_, m)| **m >> 24 != 0).for_each(|(p, _)| *p = 0);
                    }
                }
            }
            self.close(w);
        }
        if let Float::Pixels(s) = &mut self.float {
            s.view = Some(src.clone());
            s.src = Some(src);
        }
    }

    fn shift_float(&mut self, dx: i32, dy: i32, first: bool, stamp: bool) {
        if let Float::Pixels(s) = &self.float {
            let was_lifted = s.src.is_some();
            if first {
                self.lift(stamp);
            }
            if stamp && (was_lifted || !first) {
                self.stamp_selection();
            }
        }
        match &mut self.float {
            Float::Pixels(Selection { r, .. }) | Float::Shape { r, .. } => *r = r.shift(dx, dy),
            Float::Text(t) => t.r = t.r.shift(dx, dy),
            Float::Path { pts, .. } => {
                for p in pts {
                    *p = (p.0 + dx as f64, p.1 + dy as f64);
                }
            }
            Float::None => {}
        }
    }

    /// Odbija unoszące się zaznaczenie na elemencie, nie kończąc przenoszenia.
    fn stamp_selection(&mut self) {
        let key = self.key();
        let Float::Pixels(Selection { r, view: Some(v), .. }) = &self.float else { return };
        let (r, v) = (*r, v.clone());
        let mut w = self.open(r);
        w.bmp.blit(&v, r.x0 - w.x, r.y0 - w.y, key, 100);
        self.close(w);
    }

    /// Przesunięcie strzałkami.
    pub fn nudge(&mut self, dx: i32, dy: i32) -> bool {
        match self.float {
            Float::Text(_) => false,
            Float::None => {
                let Some(id) = self.element_rect().and(self.doc.element()).map(|e| e.id) else { return false };
                self.edit_as(Some(("przesunięcie", id)), |d| {
                    if let Some(e) = d.element_mut() {
                        (e.x, e.y) = (e.x + dx, e.y + dy);
                    }
                });
                true
            }
            _ => {
                if !self.has_selection() || self.guard() {
                    self.shift_float(dx, dy, true, false);
                }
                true
            }
        }
    }

    pub fn has_selection(&self) -> bool {
        matches!(self.float, Float::Pixels(_))
    }

    pub fn select_all(&mut self) {
        self.set_tool(Tool::Select);
        self.commit();
        let r = self.doc.bounds();
        self.float = Float::Pixels(Selection { r, src: None, view: None, outline: None });
    }

    /// Zaznaczone piksele, wybrany element albo – bez zaznaczenia – cały obraz.
    pub fn copy(&self) -> Bitmap {
        match (&self.float, self.doc.element()) {
            (Float::Pixels(s), _) => {
                let own = s.view.clone().unwrap_or_else(|| self.extract(s));
                if own.content().is_some() {
                    return own;
                }
                // Bieżący element jest tu pusty, więc chodzi raczej o to, co widać.
                let mut seen = self.compose(s.r);
                cut_outside(&mut seen, s);
                seen
            }
            (_, Some(e)) if self.element_rect().is_some() => (*e.bmp).clone(),
            _ => self.flatten(),
        }
    }

    pub fn delete_selection(&mut self) {
        if self.has_selection() {
            self.lift(false);
            self.float = Float::None;
            self.end();
        }
    }

    /// Wkleja obraz jako nowy element; za małe płótno się powiększa.
    pub fn paste(&mut self, b: Bitmap, at: (i32, i32), name: &str) {
        self.commit();
        self.unblock_layer();
        self.begin();
        let d = &mut self.doc;
        (d.w, d.h) = (d.w.max(b.w), d.h.max(b.h));
        let x = at.0.min(d.w - b.w).max(0);
        let y = at.1.min(d.h - b.h).max(0);
        self.place(Element::with_bitmap(name.into(), x, y, b));
        self.end();
        self.set_tool(Tool::Move);
    }

    /// Wstawia element, a jeśli bieżący czeka pusty – zajmuje jego miejsce.
    fn place(&mut self, e: Element) {
        match self.doc.element_mut() {
            Some(cur) if cur.is_empty() && cur.auto_name => *cur = e,
            _ => self.doc.insert(e),
        }
    }

    /// Nowe elementy nie mogą trafić na ukrytą lub zablokowaną warstwę.
    fn unblock_layer(&mut self) {
        let l = self.doc.layer();
        if l.locked || !l.visible {
            self.add_layer();
        }
    }

    /// Przenosi zaznaczony fragment na osobny element.
    pub fn split_selection(&mut self) {
        if !self.has_selection() {
            return;
        }
        self.lift(false);
        let Float::Pixels(s) = std::mem::replace(&mut self.float, Float::None) else { return };
        if let Some(v) = s.view.filter(|v| v.content().is_some()) {
            let name = self.doc.free_name("Element");
            self.doc.insert(Element::with_bitmap(name, s.r.x0, s.r.y0, v));
            self.end();
            self.set_tool(Tool::Move);
        } else {
            self.end();
            self.say("Na bieżącym elemencie nic tu nie ma.");
        }
    }

    /// Przycina obraz do zaznaczenia; to, co poza nim, przepada.
    pub fn crop_to_selection(&mut self) {
        let Float::Pixels(s) = &self.float else { return };
        let r = s.r;
        let outline = Selection { r: Rect::new(0, 0, r.w(), r.h()), src: None, view: None, outline: s.outline.clone() };
        self.edit(|d| {
            for e in d.elements_mut().filter(|e| !e.is_empty()) {
                let mut b = e.crop(r);
                cut_outside(&mut b, &outline);
                e.put(0, 0, b);
            }
            (d.w, d.h) = (r.w(), r.h());
        });
    }

    // ---- Operacje na zaznaczeniu, elemencie lub obrazie ---------------------

    pub fn target(&self) -> Target {
        if self.has_selection() {
            Target::Selection
        } else if self.element_rect().is_some() {
            Target::Element
        } else {
            Target::Image
        }
    }

    pub fn turn(&mut self, t: Turn) {
        match self.target() {
            Target::Selection => {
                self.lift(false);
                if let Float::Pixels(s) = &mut self.float {
                    let (Some(src), Some(view)) = (&s.src, &s.view) else { return };
                    let (cx, cy) = (s.r.x0 + s.r.x1, s.r.y0 + s.r.y1);
                    let (src, view) = (t.apply(src), t.apply(view));
                    s.r = Rect::new((cx - view.w) / 2, (cy - view.h) / 2, view.w, view.h);
                    s.src = Some(src);
                    s.view = Some(view);
                    if let Some(o) = &mut s.outline {
                        o.iter_mut().for_each(|p| *p = t.point(*p));
                    }
                }
            }
            Target::Element => self.edit(|d| {
                if let Some(e) = d.element_mut() {
                    e.transform(|b| t.apply(b));
                }
            }),
            Target::Image => self.edit(|d| {
                let (w, h) = (d.w, d.h);
                for e in d.elements_mut().filter(|e| !e.is_empty()) {
                    let at = t.place(e.rect(), w, h);
                    e.transform(|b| t.apply(b));
                    (e.x, e.y) = at;
                }
                if t.swaps_sides() {
                    (d.w, d.h) = (h, w);
                }
            }),
        }
    }

    /// Zmiana kolorów w miejscu (negatyw, szarości, czerń i biel).
    pub fn recolor(&mut self, f: fn(&mut Bitmap)) {
        let g = |b: &Bitmap| {
            let mut b = b.clone();
            f(&mut b);
            b
        };
        match self.target() {
            Target::Selection => {
                self.lift(false);
                if let Float::Pixels(s) = &mut self.float {
                    s.src = s.src.as_ref().map(g);
                    s.view = s.view.as_ref().map(g);
                }
            }
            Target::Element => self.edit(|d| {
                if let Some(e) = d.element_mut() {
                    e.transform(g);
                }
            }),
            Target::Image => self.edit(|d| {
                for e in d.elements_mut().filter(|e| !e.is_empty()) {
                    e.transform(g);
                }
                d.background = Rgb::from_px(g(&Bitmap::new(1, 1, d.background.px())).px[0]);
            }),
        }
    }

    /// Zmienia rozmiar w pikselach i pochyla o podane kąty.
    pub fn resize(&mut self, w: i32, h: i32, smooth: bool, skew: (f64, f64)) {
        let (w, h) = (w.clamp(1, MAX_SIDE), h.clamp(1, MAX_SIDE));
        let slanted = skew != (0.0, 0.0);
        match self.target() {
            Target::Selection => {
                self.lift(false);
                if let Float::Pixels(s) = &mut self.float {
                    let Some(src) = &s.src else { return };
                    let mut out = src.scale(w, h, smooth);
                    if slanted {
                        out = out.skew(skew.0, skew.1, 0);
                        s.outline = None;
                    }
                    s.r = Rect::new(s.r.x0, s.r.y0, out.w, out.h);
                    s.view = Some(out.clone());
                    s.src = Some(out);
                }
            }
            Target::Element => self.edit(|d| {
                if let Some(e) = d.element_mut() {
                    e.scale_to(Rect::new(e.x, e.y, w, h), smooth);
                    if slanted {
                        let b = e.bmp.skew(skew.0, skew.1, 0);
                        e.put(e.x, e.y, b);
                    }
                }
            }),
            Target::Image => self.edit(|d| {
                let old = (d.w as f64, d.h as f64);
                (d.w, d.h) = (w, h);
                let fx = |v: i32| (v as f64 * w as f64 / old.0).round() as i32;
                let fy = |v: i32| (v as f64 * h as f64 / old.1).round() as i32;
                for e in d.elements_mut().filter(|e| !e.is_empty()) {
                    let r = e.rect();
                    let (x0, y0) = (fx(r.x0), fy(r.y0));
                    e.scale_to(Rect { x0, y0, x1: fx(r.x1).max(x0 + 1), y1: fy(r.y1).max(y0 + 1) }, smooth);
                    if slanted {
                        // Kąt liczy się względem całego obrazu, a nie samego elementu.
                        let b = e.crop(Rect::new(0, 0, w, h)).skew(skew.0, skew.1, 0);
                        e.put(0, 0, b);
                    }
                }
                if slanted {
                    let sample = Bitmap::new(w, h, 0).skew(skew.0, skew.1, 0);
                    (d.w, d.h) = (sample.w, sample.h);
                }
            }),
        }
    }

    /// Wymiary tego, na co podziała `resize`.
    pub fn target_size(&self) -> (i32, i32) {
        match self.target() {
            Target::Image => (self.doc.w, self.doc.h),
            _ => self.float_rect().map_or((self.doc.w, self.doc.h), |r| (r.w(), r.h())),
        }
    }

    /// Zmienia płótno. To, co wystaje poza nie, zostaje w elementach i da się wsunąć z powrotem.
    pub fn set_canvas_size(&mut self, w: i32, h: i32) {
        self.edit(|d| (d.w, d.h) = (w.clamp(1, MAX_SIDE), h.clamp(1, MAX_SIDE)));
    }

    pub fn clear(&mut self) {
        self.edit(|d| {
            let blank = Doc::new(d.w, d.h, None);
            (d.layers, d.active) = (blank.layers, 0);
        });
    }

    // ---- Tekst ---------------------------------------------------------------

    pub fn text_mut(&mut self) -> Option<&mut TextBox> {
        match &mut self.float {
            Float::Text(t) => Some(t),
            _ => None,
        }
    }

    pub fn is_typing(&self) -> bool {
        matches!(self.float, Float::Text(_)) && !matches!(self.drag, Drag::NewText { .. })
    }

    /// Edycja pola tekstowego; po niej ramka dopasowuje wysokość.
    pub fn edit_text(&mut self, f: impl FnOnce(&mut TextBox, &TextStyle)) {
        if let Float::Text(t) = &mut self.float {
            f(t, &self.s.text);
            t.fit(&self.s.text);
        }
    }

    pub fn refresh_text(&mut self) {
        self.edit_text(|_, _| {});
    }
}

fn bounds(pts: &[Pt]) -> Rect {
    let f = |g: fn(&Pt) -> f64| {
        let v = pts.iter().map(g);
        (v.clone().fold(f64::MAX, f64::min).floor() as i32, v.fold(f64::MIN, f64::max).ceil() as i32)
    };
    let ((x0, x1), (y0, y1)) = (f(|p| p.0), f(|p| p.1));
    Rect { x0, y0, x1, y1 }
}

/// Zasięg chwytania cienkich linii: kilka pikseli ekranu.
fn reach(p: &Ptr) -> i32 {
    (4.0 / p.zoom).ceil().min(24.0) as i32
}

/// Miejsce zajmowane przez obiekt, także poza obrazem.
fn float_area(f: &Float, line: i32) -> Rect {
    match f {
        Float::None => Rect::default(),
        Float::Pixels(s) => s.r,
        Float::Shape { r, .. } => r.norm().grow(2),
        Float::Path { pts, .. } => bounds(pts).grow(line + 2),
        Float::Text(t) => t.r.norm(),
    }
}

/// Nazwa, jaką kształt lub tekst nada nowemu elementowi.
fn float_name(f: &Float) -> Option<String> {
    Some(match f {
        Float::Shape { kind, .. } => kind.label().into(),
        Float::Path { kind: PathKind::Line, .. } => Tool::Line.label().into(),
        Float::Path { kind: PathKind::Curve, .. } => Tool::Curve.label().into(),
        Float::Path { kind: PathKind::Polygon, .. } => Tool::Polygon.label().into(),
        Float::Text(t) => {
            let line = t.text.lines().find(|l| !l.trim().is_empty())?.trim();
            let short: String = line.chars().take(22).collect();
            if short.len() < line.len() { format!("{}…", short.trim_end()) } else { short }
        }
        _ => return None,
    })
}

/// Zeruje piksele leżące poza odręcznym obrysem.
fn cut_outside(b: &mut Bitmap, s: &Selection) {
    if let Some(mask) = lasso_mask(s) {
        b.px.iter_mut().zip(&mask.px).filter(|(_, m)| **m >> 24 == 0).for_each(|(p, _)| *p = 0);
    }
}

fn lasso_mask(s: &Selection) -> Option<Bitmap> {
    let pts = s.outline.as_ref()?;
    let (w, h) = (s.r.w(), s.r.h());
    let mut m = Bitmap::new(w, h, 0);
    m.draw(m.bounds(), |cr| {
        cr.set_antialias(cairo::Antialias::None);
        for p in pts {
            cr.line_to(p.0 * w as f64, p.1 * h as f64);
        }
        cr.close_path();
        cr.set_source_rgb(0.0, 0.0, 0.0);
        cr.fill().ok();
    });
    Some(m)
}

pub fn handle_pos(r: Rect, h: Handle) -> Pt {
    let f = |a: i32, b: i32, k: i32| match k {
        -1 => a as f64,
        1 => b as f64,
        _ => (a + b) as f64 / 2.0,
    };
    (f(r.x0, r.x1, h.0), f(r.y0, r.y1, h.1))
}

fn resize_rect(o: Rect, h: Handle, p: Pt, keep_ratio: bool, allow_flip: bool) -> Rect {
    let mut r = o;
    let (x, y) = (p.0.round() as i32, p.1.round() as i32);
    match h.0 {
        -1 => r.x0 = x,
        1 => r.x1 = x,
        _ => {}
    }
    match h.1 {
        -1 => r.y0 = y,
        1 => r.y1 = y,
        _ => {}
    }
    if keep_ratio && h.0 != 0 && h.1 != 0 && o.w() > 0 && o.h() > 0 {
        let k = (r.w() as f64 / o.w() as f64).max(r.h() as f64 / o.h() as f64);
        let (w, hh) = ((o.w() as f64 * k).round() as i32, (o.h() as f64 * k).round() as i32);
        let (sx, sy) = ((r.x1 - r.x0).signum(), (r.y1 - r.y0).signum());
        if h.0 < 0 { r.x0 = r.x1 - w * sx } else { r.x1 = r.x0 + w * sx }
        if h.1 < 0 { r.y0 = r.y1 - hh * sy } else { r.y1 = r.y0 + hh * sy }
    }
    let lim = |a: &mut i32, b: &mut i32, moving_first: bool| {
        let bad = if allow_flip { *a == *b } else { *b - *a < 1 };
        if bad {
            if moving_first { *a = *b - 1 } else { *b = *a + 1 }
        }
        // Chroni przed ogromną ramką przy przypadkowym szarpnięciu.
        if (*b - *a).abs() > MAX_SIDE {
            let s = (*b - *a).signum() * MAX_SIDE;
            if moving_first { *a = *b - s } else { *b = *a + s }
        }
    };
    lim(&mut r.x0, &mut r.x1, h.0 < 0);
    lim(&mut r.y0, &mut r.y1, h.1 < 0);
    r
}

fn square(a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let m = dx.abs().max(dy.abs());
    let sg = |v: i32| if v < 0 { -1 } else { 1 };
    (a.0 + m * sg(dx), a.1 + m * sg(dy))
}

fn snap45(a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let step = std::f64::consts::FRAC_PI_4;
    let k = (dy.atan2(dx) / step).round() as i32;
    let m = dx.abs().max(dy.abs());
    match k.rem_euclid(8) {
        0 | 4 => (b.0, a.1),
        2 | 6 => (a.0, b.1),
        q => {
            let sx = if q == 1 || q == 7 { 1.0 } else { -1.0 };
            let sy = if q < 4 { 1.0 } else { -1.0 };
            (a.0 + m * sx, a.1 + m * sy)
        }
    }
}

fn segment_distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

#[cfg(test)]
mod tests;
