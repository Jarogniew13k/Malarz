//! Widok obrazu: przewijanie, powiększenie, linijki i to, co leży nad obrazem.

use crate::bitmap::{Bitmap, Rect};
use crate::editor::{CANVAS_KNOB, Editor};
use crate::tools::Tool;
use gtk::{cairo, gdk, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::f64::consts::{PI, TAU};

/// Kolejne stopnie dla przycisków i kółka myszy. Gładzik i szczypanie
/// oraz „dopasuj do okna” ustawiają też wartości pośrednie.
const STEPS: [f64; 19] = [
    1.0 / 16.0, 1.0 / 12.0, 1.0 / 8.0, 1.0 / 6.0, 0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0,
    1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0,
];
const ZOOM_MIN: f64 = 1.0 / 32.0;
const ZOOM_MAX: f64 = 32.0;

/// Miejsce zostawiane przy krawędziach na pływające panele: lewo, góra, prawo, dół.
const INSETS: [f64; 4] = [88.0, 76.0, 88.0, 84.0];
/// Dolny margines, gdy widać panel warstw.
const LAYERS: f64 = 156.0;
/// Margines, gdy panele są ukryte.
const BARE: f64 = 32.0;
const RULER: i32 = 22;

pub struct View {
    pub root: gtk::Grid,
    /// Warstwa z obrazem i pływającymi panelami.
    pub overlay: gtk::Overlay,
    pub area: gtk::DrawingArea,
    pub hruler: gtk::DrawingArea,
    pub vruler: gtk::DrawingArea,
    corner: gtk::Box,
    pub hadj: gtk::Adjustment,
    pub vadj: gtk::Adjustment,
    hbar: gtk::Scrollbar,
    vbar: gtk::Scrollbar,
    zoom: Cell<f64>,
    pub grid: Cell<bool>,
    pub panels: Cell<bool>,
    pub layers: Cell<bool>,
    panel_list: RefCell<Vec<gtk::Widget>>,
    /// Po otwarciu pliku duży obraz ma się zmieścić w oknie.
    fit_pending: Cell<bool>,
    /// Powiększenie wynika z dopasowania, więc zmienia się razem z oknem.
    fitted: Cell<bool>,
    /// Położenie wskaźnika w widżecie, o ile jest nad obrazem.
    pub pointer: Cell<Option<(f64, f64)>>,
    pub caret_on: Cell<bool>,
    doc_size: Cell<(i32, i32)>,
}

impl View {
    pub fn new() -> View {
        let area = gtk::DrawingArea::builder().hexpand(true).vexpand(true).focusable(true).build();
        area.add_css_class("stage");
        let adj = || gtk::Adjustment::new(0.0, 0.0, 1.0, 40.0, 200.0, 1.0);
        let (hadj, vadj) = (adj(), adj());
        let hbar = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&hadj));
        let vbar = gtk::Scrollbar::new(gtk::Orientation::Vertical, Some(&vadj));
        hbar.set_valign(gtk::Align::End);
        vbar.set_halign(gtk::Align::End);
        let overlay = gtk::Overlay::builder().child(&area).hexpand(true).vexpand(true).build();
        for bar in [&hbar, &vbar] {
            bar.add_css_class("overlay-indicator");
            overlay.add_overlay(bar);
        }
        let hruler = gtk::DrawingArea::builder().content_height(RULER).build();
        let vruler = gtk::DrawingArea::builder().content_width(RULER).build();
        let corner = gtk::Box::builder().css_classes(["ruler"]).build();
        hruler.add_css_class("ruler");
        vruler.add_css_class("ruler");
        let root = gtk::Grid::new();
        root.attach(&corner, 0, 0, 1, 1);
        root.attach(&hruler, 1, 0, 1, 1);
        root.attach(&vruler, 0, 1, 1, 1);
        root.attach(&overlay, 1, 1, 1, 1);
        View {
            root,
            overlay,
            area,
            hruler,
            vruler,
            corner,
            hadj,
            vadj,
            hbar,
            vbar,
            zoom: Cell::new(1.0),
            grid: Cell::new(false),
            panels: Cell::new(true),
            layers: Cell::new(true),
            panel_list: RefCell::default(),
            fit_pending: Cell::new(true),
            fitted: Cell::new(false),
            pointer: Cell::new(None),
            caret_on: Cell::new(true),
            doc_size: Cell::new((1, 1)),
        }
    }

    pub fn zoom(&self) -> f64 {
        self.zoom.get()
    }

    /// Najbliższy stopień w górę (`up`) lub w dół od bieżącego powiększenia.
    pub fn step(&self, up: bool) -> f64 {
        let z = self.zoom();
        let next = if up {
            STEPS.into_iter().find(|s| *s > z * 1.01)
        } else {
            STEPS.into_iter().rev().find(|s| *s < z * 0.99)
        };
        next.unwrap_or(z)
    }

    pub fn show_rulers(&self, on: bool) {
        self.hruler.set_visible(on);
        self.vruler.set_visible(on);
        self.corner.set_visible(on);
    }

    /// Zapamiętuje panel, który znika razem z pozostałymi.
    pub fn add_panel(&self, w: &impl IsA<gtk::Widget>) {
        self.panel_list.borrow_mut().push(w.clone().upcast());
    }

    pub fn show_panels(&self, on: bool) {
        let old = self.insets();
        self.panels.set(on);
        // Zmienia się margines, a obraz ma zostać w tym samym miejscu ekranu.
        let new = self.insets();
        self.update_scroll(self.doc_size.get());
        self.hadj.set_value(self.hadj.value() + new[0] - old[0]);
        self.vadj.set_value(self.vadj.value() + new[1] - old[1]);
        for w in self.panel_list.borrow().iter() {
            w.set_visible(on);
        }
    }

    pub fn redraw(&self) {
        self.area.queue_draw();
        self.hruler.queue_draw();
        self.vruler.queue_draw();
    }

    fn insets(&self) -> [f64; 4] {
        match (self.panels.get(), self.layers.get()) {
            (false, _) => [BARE; 4],
            (true, false) => INSETS,
            (true, true) => [INSETS[0], INSETS[1], INSETS[2], LAYERS],
        }
    }

    /// Położenie lewego górnego rogu obrazu w widżecie.
    fn origin(&self) -> (f64, f64) {
        let ([l, t, r, b], z, (w, h)) = (self.insets(), self.zoom(), self.doc_size.get());
        let axis = |near: f64, far: f64, len: f64, page: f64, adj: &gtk::Adjustment| {
            if near + len + far > page {
                near - adj.value()
            } else {
                // Mieszczący się obraz leży na środku okna, byle nie pod panelem.
                ((page - len) / 2.0).clamp(near, page - far - len)
            }
        };
        // Zaokrąglenie trzyma piksele obrazu równo z pikselami ekranu.
        (
            axis(l, r, w as f64 * z, self.area.width() as f64, &self.hadj).round(),
            axis(t, b, h as f64 * z, self.area.height() as f64, &self.vadj).round(),
        )
    }

    /// Współrzędne widżetu → współrzędne obrazu.
    pub fn to_image(&self, x: f64, y: f64) -> (f64, f64) {
        let (o, z) = (self.origin(), self.zoom());
        ((x - o.0) / z, (y - o.1) / z)
    }

    /// Jak `to_image`, ale odporne na szum: GTK potrafi podać 115,99999 zamiast 116,
    /// a po odcięciu ułamka byłby to już sąsiedni piksel.
    pub fn pointer_to_image(&self, x: f64, y: f64) -> (f64, f64) {
        self.to_image(x + 1e-3, y + 1e-3)
    }

    /// Przy najbliższej okazji zmniejszy widok tak, by zmieścił się cały obraz.
    pub fn fit_when_ready(&self) {
        self.fit_pending.set(true);
    }

    /// Dopasowuje paski przewijania do rozmiaru obrazu i okna.
    pub fn update_scroll(&self, doc: (i32, i32)) {
        self.doc_size.set(doc);
        if self.area.width() > 1 && self.fit_pending.replace(false) {
            self.zoom.set(self.fitting_zoom().min(1.0));
            self.fitted.set(true);
        }
        let ([l, t, r, b], z) = (self.insets(), self.zoom());
        let set = |a: &gtk::Adjustment, bar: &gtk::Scrollbar, len: f64, page: i32| {
            let page = (page as f64).max(1.0);
            let upper = len.max(page);
            let v = a.value().min(upper - page).max(0.0);
            a.configure(v, 0.0, upper, 40.0, page * 0.9, page);
            bar.set_visible(upper > page + 0.5);
        };
        set(&self.hadj, &self.hbar, doc.0 as f64 * z + l + r, self.area.width());
        set(&self.vadj, &self.vbar, doc.1 as f64 * z + t + b, self.area.height());
        self.redraw();
    }

    /// Ustawia powiększenie; punkt `anchor` (w widżecie) zostaje na swoim miejscu.
    pub fn set_zoom(&self, z: f64, anchor: Option<(f64, f64)>) {
        let z = z.clamp(ZOOM_MIN, ZOOM_MAX);
        if z == self.zoom() {
            return;
        }
        let a = anchor.unwrap_or((self.area.width() as f64 / 2.0, self.area.height() as f64 / 2.0));
        let p = self.to_image(a.0, a.1);
        self.zoom.set(z);
        self.fitted.set(false);
        self.update_scroll(self.doc_size.get());
        let [l, t, ..] = self.insets();
        self.hadj.set_value((p.0 * z + l - a.0).round());
        self.vadj.set_value((p.1 * z + t - a.1).round());
        self.redraw();
    }

    fn fitting_zoom(&self) -> f64 {
        let ((w, h), [l, t, r, b]) = (self.doc_size.get(), self.insets());
        let zx = (self.area.width() as f64 - l - r) / w as f64;
        let zy = (self.area.height() as f64 - t - b) / h as f64;
        let z = zx.min(zy);
        // Powyżej 100% tylko całkowite powiększenia dają równe piksele.
        (if z > 1.0 { z.floor().min(8.0) } else { z }).clamp(ZOOM_MIN, ZOOM_MAX)
    }

    pub fn zoom_to_fit(&self) {
        self.set_zoom(self.fitting_zoom(), None);
        self.fitted.set(true);
    }

    /// Okno zmieniło rozmiar: dopasowany obraz ma pozostać dopasowany.
    pub fn resized(&self) {
        if self.fitted.get() {
            self.fit_pending.set(true);
        }
    }

    /// Lewy górny róg widocznej części obrazu – tam trafia wklejany obraz.
    pub fn visible_corner(&self) -> (i32, i32) {
        let [l, t, ..] = self.insets();
        let p = self.to_image(l, t);
        (p.0.ceil().max(0.0) as i32, p.1.ceil().max(0.0) as i32)
    }

    pub fn paint(&self, ed: &mut Editor, cr: &cairo::Context, w: i32, h: i32) {
        let (z, (ox, oy)) = (self.zoom(), self.origin());
        let (dw, dh) = ((ed.doc.w as f64 * z).round(), (ed.doc.h as f64 * z).round());
        paint_shadow(cr, ox, oy, dw, dh);

        // Rysowana jest wyłącznie widoczna część, więc duże powiększenia nic nie kosztują.
        let (a, b) = (self.to_image(0.0, 0.0), self.to_image(w as f64, h as f64));
        // Najpierw całkowite uśrednianie bloków, resztę skali dokłada cairo.
        let step = if z < 1.0 { (1.0 / z + 1e-6).floor() as i32 } else { 1 };
        let mut vis = Rect {
            x0: a.0.floor() as i32 - step,
            y0: a.1.floor() as i32 - step,
            x1: b.0.ceil() as i32 + step,
            y1: b.1.ceil() as i32 + step,
        }
        .intersect(ed.doc.bounds());
        if !vis.is_empty() {
            vis.x0 -= vis.x0 % step;
            vis.y0 -= vis.y0 % step;
            let part = ed.compose(vis);
            let part = if step > 1 { shrink(&part, step) } else { part };
            let k = z * step as f64;
            let crisp = k >= 2.0 || (k - k.round()).abs() < 1e-6;
            cr.save().ok();
            cr.rectangle(ox, oy, dw, dh);
            cr.clip();
            if !ed.doc.show_background {
                paint_checkers(cr, (ox, oy), (w as f64, h as f64));
            }
            cr.translate(ox + vis.x0 as f64 * z, oy + vis.y0 as f64 * z);
            cr.scale(k, k);
            if cr.set_source_surface(part.to_surface(), 0.0, 0.0).is_ok() {
                let src = cr.source();
                src.set_filter(if crisp { cairo::Filter::Nearest } else { cairo::Filter::Bilinear });
                src.set_extend(cairo::Extend::Pad);
                cr.paint().ok();
            }
            cr.restore().ok();
            if self.grid.get() && z >= 4.0 {
                self.paint_grid(cr, vis, z, (ox, oy));
            }
        }
        self.paint_overlay(ed, cr, z, (ox, oy), (dw, dh));
        self.paint_pointer(ed, cr, z);
    }

    fn paint_grid(&self, cr: &cairo::Context, vis: Rect, z: f64, o: (f64, f64)) {
        cr.set_line_width(1.0);
        let (x0, x1) = (o.0 + vis.x0 as f64 * z, o.0 + vis.x1 as f64 * z);
        let (y0, y1) = (o.1 + vis.y0 as f64 * z, o.1 + vis.y1 as f64 * z);
        // Co ósma linia jest mocniejsza.
        for (strong, alpha) in [(false, 0.28), (true, 0.6)] {
            for x in (vis.x0..=vis.x1).filter(|x| (x % 8 == 0) == strong) {
                let sx = (o.0 + x as f64 * z).round() + 0.5;
                cr.move_to(sx, y0);
                cr.line_to(sx, y1);
            }
            for y in (vis.y0..=vis.y1).filter(|y| (y % 8 == 0) == strong) {
                let sy = (o.1 + y as f64 * z).round() + 0.5;
                cr.move_to(x0, sy);
                cr.line_to(x1, sy);
            }
            cr.set_source_rgba(0.5, 0.5, 0.5, alpha);
            cr.stroke().ok();
        }
    }

    fn paint_overlay(&self, ed: &Editor, cr: &cairo::Context, z: f64, o: (f64, f64), size: (f64, f64)) {
        let acc = accent(&self.area);
        let tone = |a: f64| cr.set_source_rgba(acc.red() as f64, acc.green() as f64, acc.blue() as f64, a);
        let at = |p: (f64, f64)| ((o.0 + p.0 * z).round() + 0.5, (o.1 + p.1 * z).round() + 0.5);
        let ov = ed.overlay();
        // Biała linia pod kolorowymi kreskami jest czytelna na każdym tle.
        let two_tone = || {
            cr.set_line_width(2.0);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
            cr.stroke_preserve().ok();
            cr.set_dash(&[5.0, 4.0], 0.0);
            cr.set_line_width(1.5);
            tone(1.0);
            cr.stroke().ok();
            cr.set_dash(&[], 0.0);
        };
        for (x, y, w, h) in &ov.highlight {
            cr.rectangle(o.0 + x * z, o.1 + y * z, w * z, h * z);
            tone(0.28);
            cr.fill().ok();
        }
        if let Some(r) = ov.hover {
            let (a, b) = (at((r.x0 as f64, r.y0 as f64)), at((r.x1 as f64, r.y1 as f64)));
            cr.rectangle(a.0, a.1, b.0 - a.0, b.1 - a.1);
            cr.set_line_width(2.0);
            tone(0.55);
            cr.stroke().ok();
        }
        for f in &ov.frames {
            for p in f {
                let p = at(*p);
                cr.line_to(p.0, p.1);
            }
            cr.close_path();
            two_tone();
        }
        if ov.lasso.len() > 1 {
            for p in &ov.lasso {
                let p = at(*p);
                cr.line_to(p.0, p.1);
            }
            two_tone();
        }
        if let Some((x, y, h)) = ov.caret.filter(|_| self.caret_on.get()) {
            let (a, b) = (at((x, y)), at((x, y + h)));
            cr.move_to(a.0, a.1);
            cr.line_to(b.0, b.1);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
            cr.set_line_width(4.0);
            cr.stroke_preserve().ok();
            tone(1.0);
            cr.set_line_width(2.0);
            cr.stroke().ok();
        }
        for h in &ov.handles {
            let (x, y) = (o.0 + h.0 * z, o.1 + h.1 * z);
            cr.arc(x, y + 0.8, 6.0, 0.0, TAU);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.22);
            cr.fill().ok();
            cr.arc(x, y, 5.0, 0.0, TAU);
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.fill_preserve().ok();
            tone(1.0);
            cr.set_line_width(2.0);
            cr.stroke().ok();
        }
        // Uchwyty płótna: dwie kapsułki i narożnik.
        let c = self.area.color();
        let hot = self.pointer.get().and_then(|p| {
            let (dx, dy) = (p.0 - o.0 - size.0, p.1 - o.1 - size.1);
            let near = |v: f64| (0.0..=20.0).contains(&v);
            match (near(dx), near(dy)) {
                (true, true) => Some((1, 1)),
                (true, false) if (dy + size.1 / 2.0).abs() < 24.0 => Some((1, 0)),
                (false, true) if (dx + size.0 / 2.0).abs() < 24.0 => Some((0, 1)),
                _ => None,
            }
        });
        cr.set_line_width(5.0);
        cr.set_line_cap(cairo::LineCap::Round);
        let (rx, ry) = (o.0 + size.0 + CANVAS_KNOB, o.1 + size.1 + CANVAS_KNOB);
        let (mx, my) = (o.0 + size.0 / 2.0, o.1 + size.1 / 2.0);
        for (id, pts) in [
            ((1, 0), vec![(rx, my - 12.0), (rx, my + 12.0)]),
            ((0, 1), vec![(mx - 12.0, ry), (mx + 12.0, ry)]),
            ((1, 1), vec![(rx, ry - 9.0), (rx, ry), (rx - 9.0, ry)]),
        ] {
            for p in pts {
                cr.line_to(p.0, p.1);
            }
            if hot == Some(id) {
                tone(1.0);
            } else {
                cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 0.28);
            }
            cr.set_line_join(cairo::LineJoin::Round);
            cr.stroke().ok();
        }
        if let Some((w, h)) = ov.canvas_preview {
            let (a, b) = (at((0.0, 0.0)), at((w as f64, h as f64)));
            cr.rectangle(a.0, a.1, b.0 - a.0, b.1 - a.1);
            two_tone();
        }
    }

    /// Obrys końcówki pędzla lub gumki pod wskaźnikiem.
    fn paint_pointer(&self, ed: &mut Editor, cr: &cairo::Context, z: f64) {
        let Some((x, y)) = self.pointer.get() else { return };
        let tool = ed.tool();
        if !matches!(tool, Tool::Brush | Tool::Spray | Tool::Eraser) {
            return;
        }
        let Some((&mut size, ..)) = ed.size() else { return };
        let d = size as f64 * z;
        if tool == Tool::Eraser {
            let (o, p) = (self.origin(), self.pointer_to_image(x, y));
            let corner = |v: f64, o: f64| o + (v.floor() - (size / 2) as f64) * z;
            cr.rectangle(corner(p.0, o.0).round() + 0.5, corner(p.1, o.1).round() + 0.5, d - 1.0, d - 1.0);
        } else if d >= 6.0 {
            cr.arc(x, y, d / 2.0, 0.0, TAU);
        } else {
            return;
        }
        cr.set_line_width(2.5);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.65);
        cr.stroke_preserve().ok();
        cr.set_line_width(1.0);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.85);
        cr.stroke().ok();
    }

    pub fn paint_ruler(&self, cr: &cairo::Context, w: i32, h: i32, horizontal: bool) {
        let ruler = if horizontal { &self.hruler } else { &self.vruler };
        let c = ruler.color();
        let ink = |a: f64| cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, a);
        let z = self.zoom();
        let (o, len, thick) =
            if horizontal { (self.origin().0, w, h as f64) } else { (self.origin().1, h, w as f64) };
        if !horizontal {
            // Pionowa linijka to pozioma odbita względem przekątnej.
            cr.transform(cairo::Matrix::new(0.0, 1.0, 1.0, 0.0, 0.0, 0.0));
        }
        let steps = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000];
        let major = steps.into_iter().find(|s| *s as f64 * z >= 64.0).unwrap_or(5000);
        let minor = [10, 5, 2, 1].into_iter().find(|k| major % k == 0 && (major / k) as f64 * z >= 6.0);
        let minor = major / minor.unwrap_or(1);
        let mut v = ((-o / z / minor as f64).floor() as i32) * minor;
        cr.set_line_width(1.0);
        cr.select_font_face("sans-serif", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size(9.5);
        while o + v as f64 * z < len as f64 {
            let p = (o + v as f64 * z).round() + 0.5;
            let big = v % major == 0;
            ink(if big { 0.45 } else { 0.22 });
            cr.move_to(p, thick);
            cr.line_to(p, thick - if big { 8.0 } else { 4.0 });
            cr.stroke().ok();
            if big {
                let t = v.to_string();
                let adv = cr.text_extents(&t).map(|e| e.x_advance()).unwrap_or(0.0);
                cr.save().ok();
                if !horizontal {
                    // Cyfry mają pozostać nieodbite, czytane od dołu do góry.
                    cr.transform(cairo::Matrix::new(-1.0, 0.0, 0.0, 1.0, 2.0 * p, 0.0));
                }
                ink(0.65);
                cr.move_to(p - adv / 2.0, 10.5);
                cr.show_text(&t).ok();
                cr.restore().ok();
                cr.new_path();
            }
            v += minor;
        }
        if let Some((x, y)) = self.pointer.get() {
            let p = (if horizontal { x } else { y }).floor() + 0.5;
            let a = accent(ruler);
            cr.set_source_rgb(a.red() as f64, a.green() as f64, a.blue() as f64);
            cr.move_to(p - 4.0, thick - 6.0);
            cr.line_to(p + 4.0, thick - 6.0);
            cr.line_to(p, thick);
            cr.close_path();
            cr.fill().ok();
        }
    }
}

/// Szachownica oznaczająca przezroczystość; kratki nie rosną razem z powiększeniem.
fn paint_checkers(cr: &cairo::Context, o: (f64, f64), size: (f64, f64)) {
    const S: f64 = 10.0;
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().ok();
    cr.set_source_rgb(0.88, 0.88, 0.89);
    let first = |o: f64| if o < 0.0 { (-o / S).floor() as i32 } else { 0 };
    let last = |o: f64, len: f64| ((len - o) / S).ceil() as i32;
    for y in first(o.1)..last(o.1, size.1) {
        for x in (first(o.0)..last(o.0, size.0)).filter(|x| (x + y) % 2 != 0) {
            cr.rectangle(o.0 + x as f64 * S, o.1 + y as f64 * S, S, S);
        }
    }
    cr.fill().ok();
}

/// Miękki cień pod kartką, złożony z kilku słabych warstw.
fn paint_shadow(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    for i in (0..14).rev() {
        let m = i as f64 * 1.7;
        let r = m + 1.0;
        let (x0, y0, x1, y1) = (x - m, y - m + 4.0, x + w + m, y + h + m + 4.0);
        cr.new_sub_path();
        cr.arc(x1 - r, y0 + r, r, -PI / 2.0, 0.0);
        cr.arc(x1 - r, y1 - r, r, 0.0, PI / 2.0);
        cr.arc(x0 + r, y1 - r, r, PI / 2.0, PI);
        cr.arc(x0 + r, y0 + r, r, PI, PI * 1.5);
        cr.close_path();
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.010);
        cr.fill().ok();
    }
    cr.rectangle(x - 1.0, y - 1.0, w + 2.0, h + 2.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.10);
    cr.fill().ok();
}

/// Kolor wyróżnienia z motywu systemu.
pub fn accent(w: &impl IsA<gtk::Widget>) -> gdk::RGBA {
    // Następca w libadwaita wymaga wersji 1.6, a program działa też ze starszą.
    #[allow(deprecated)]
    let c = w.style_context().lookup_color("accent_bg_color");
    c.unwrap_or(gdk::RGBA::new(0.21, 0.52, 0.89, 1.0))
}

/// Pomniejsza `k` razy przez uśrednianie bloków.
fn shrink(b: &Bitmap, k: i32) -> Bitmap {
    let (w, h) = ((b.w + k - 1) / k, (b.h + k - 1) / k);
    let mut out = Bitmap::new(w, h, 0);
    let mut acc = vec![[0u32; 5]; w as usize];
    for y in 0..h {
        acc.fill([0; 5]);
        for sy in y * k..((y + 1) * k).min(b.h) {
            for (line, a) in b.row(sy, 0, b.w).chunks(k as usize).zip(&mut acc) {
                for p in line {
                    a[0] += (p >> 16) & 0xFF;
                    a[1] += (p >> 8) & 0xFF;
                    a[2] += p & 0xFF;
                    a[3] += p >> 24;
                }
                a[4] += line.len() as u32;
            }
        }
        for (d, a) in out.row_mut(y, 0, w).iter_mut().zip(&acc) {
            let n = a[4].max(1);
            *d = (a[3] / n) << 24 | (a[0] / n) << 16 | (a[1] / n) << 8 | a[2] / n;
        }
    }
    out
}

/// Bitmapa jako tekstura do schowka.
pub fn to_texture(b: &Bitmap) -> gdk::Texture {
    let bytes = glib::Bytes::from(bytemuck::cast_slice::<u32, u8>(&b.px));
    // u32 0xAARRGGBB leży w pamięci zależnie od kolejności bajtów procesora.
    let fmt = if cfg!(target_endian = "little") {
        gdk::MemoryFormat::B8g8r8a8Premultiplied
    } else {
        gdk::MemoryFormat::A8r8g8b8Premultiplied
    };
    gdk::MemoryTexture::new(b.w, b.h, fmt, &bytes, b.w as usize * 4).upcast()
}

pub fn from_texture(t: &gdk::Texture) -> Bitmap {
    let (w, h) = (t.width(), t.height());
    let mut out = Bitmap::new(w, h, 0);
    // `download` zawsze oddaje układ zgodny z cairo ARGB32.
    t.download(bytemuck::cast_slice_mut(&mut out.px), w as usize * 4);
    out
}
