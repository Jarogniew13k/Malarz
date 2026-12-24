//! Kształty rysowane przez cairo. Te same ścieżki służą za ikony w przyborniku.

use crate::bitmap::{Rect, Rgb};
use gtk::cairo;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ShapeKind {
    Rectangle,
    Rounded,
    Ellipse,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    Octagon,
    Trapezoid,
    Parallelogram,
    ArrowRight,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    Star4,
    Star5,
    Star6,
    Heart,
    Drop,
    Bubble,
    Bolt,
    Cross,
}

use ShapeKind::*;

impl ShapeKind {
    pub const ALL: [ShapeKind; 23] = [
        Rectangle, Rounded, Ellipse, Triangle, RightTriangle, Diamond, Pentagon, Hexagon, Octagon,
        Trapezoid, Parallelogram, ArrowRight, ArrowLeft, ArrowUp, ArrowDown, Star4, Star5, Star6, Heart,
        Drop, Bubble, Bolt, Cross,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Rectangle => "Prostokąt",
            Rounded => "Zaokrąglony prostokąt",
            Ellipse => "Elipsa",
            Triangle => "Trójkąt",
            RightTriangle => "Trójkąt prostokątny",
            Diamond => "Romb",
            Pentagon => "Pięciokąt",
            Hexagon => "Sześciokąt",
            Octagon => "Ośmiokąt",
            Trapezoid => "Trapez",
            Parallelogram => "Równoległobok",
            ArrowRight => "Strzałka w prawo",
            ArrowLeft => "Strzałka w lewo",
            ArrowUp => "Strzałka w górę",
            ArrowDown => "Strzałka w dół",
            Star4 => "Gwiazda czteroramienna",
            Star5 => "Gwiazda pięcioramienna",
            Star6 => "Gwiazda sześcioramienna",
            Heart => "Serce",
            Drop => "Kropla",
            Bubble => "Dymek",
            Bolt => "Błyskawica",
            Cross => "Krzyż",
        }
    }

    /// Wierzchołki w układzie 0..1 (dla kształtów z samych odcinków).
    fn points(self) -> Vec<(f64, f64)> {
        let flat = |p: &[(f64, f64)]| p.to_vec();
        match self {
            Triangle => flat(&[(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            RightTriangle => flat(&[(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            Diamond => flat(&[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)]),
            Pentagon => regular(5, 1.0),
            Hexagon => flat(&[(0.25, 0.0), (0.75, 0.0), (1.0, 0.5), (0.75, 1.0), (0.25, 1.0), (0.0, 0.5)]),
            Octagon => {
                let k = 0.293;
                flat(&[
                    (k, 0.0), (1.0 - k, 0.0), (1.0, k), (1.0, 1.0 - k),
                    (1.0 - k, 1.0), (k, 1.0), (0.0, 1.0 - k), (0.0, k),
                ])
            }
            Trapezoid => flat(&[(0.22, 0.0), (0.78, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            Parallelogram => flat(&[(0.28, 0.0), (1.0, 0.0), (0.72, 1.0), (0.0, 1.0)]),
            ArrowRight => flat(&ARROW),
            ArrowLeft => ARROW.iter().map(|&(x, y)| (1.0 - x, y)).collect(),
            ArrowDown => ARROW.iter().map(|&(x, y)| (y, x)).collect(),
            ArrowUp => ARROW.iter().map(|&(x, y)| (y, 1.0 - x)).collect(),
            Star4 => regular(4, 0.36),
            Star5 => regular(5, 0.40),
            Star6 => regular(6, 0.577),
            Bolt => flat(&[(0.62, 0.0), (0.12, 0.56), (0.46, 0.56), (0.30, 1.0), (0.90, 0.38), (0.54, 0.38)]),
            Cross => {
                let (a, b) = (0.33, 0.67);
                flat(&[
                    (a, 0.0), (b, 0.0), (b, a), (1.0, a), (1.0, b), (b, b),
                    (b, 1.0), (a, 1.0), (a, b), (0.0, b), (0.0, a), (a, a),
                ])
            }
            Rectangle | Rounded | Ellipse | Heart | Drop | Bubble => {
                flat(&[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)])
            }
        }
    }
}

const ARROW: [(f64, f64); 7] =
    [(0.0, 0.28), (0.55, 0.28), (0.55, 0.0), (1.0, 0.5), (0.55, 1.0), (0.55, 0.72), (0.0, 0.72)];

/// Wielokąt foremny (`inner` = 1) lub gwiazda, rozciągnięte na kwadrat 0..1.
fn regular(n: usize, inner: f64) -> Vec<(f64, f64)> {
    let star = inner < 1.0;
    let m = if star { n * 2 } else { n };
    let raw: Vec<(f64, f64)> = (0..m)
        .map(|i| {
            let r = if star && i % 2 == 1 { inner } else { 1.0 };
            let a = std::f64::consts::TAU * i as f64 / m as f64 - std::f64::consts::FRAC_PI_2;
            (r * a.cos(), r * a.sin())
        })
        .collect();
    let range = |f: fn(&(f64, f64)) -> f64| {
        let v = raw.iter().map(f);
        (v.clone().fold(f64::MAX, f64::min), v.fold(f64::MIN, f64::max))
    };
    let ((x0, x1), (y0, y1)) = (range(|p| p.0), range(|p| p.1));
    raw.iter().map(|p| ((p.0 - x0) / (x1 - x0), (p.1 - y0) / (y1 - y0))).collect()
}

/// Dodaje do `cr` zamkniętą ścieżkę rozpiętą między (x0, y0) a (x1, y1).
/// Odwrócone narożniki dają odbicie lustrzane.
pub fn path(cr: &cairo::Context, kind: ShapeKind, x0: f64, y0: f64, x1: f64, y1: f64) {
    let (w, h) = (x1 - x0, y1 - y0);
    let at = |u: f64, v: f64| (x0 + u * w, y0 + v * h);
    let mv = |u, v| {
        let p = at(u, v);
        cr.move_to(p.0, p.1);
    };
    let ln = |u, v| {
        let p = at(u, v);
        cr.line_to(p.0, p.1);
    };
    let cv = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        let (a, b, c) = (at(a.0, a.1), at(b.0, b.1), at(c.0, c.1));
        cr.curve_to(a.0, a.1, b.0, b.1, c.0, c.1);
    };
    cr.new_path();
    const K: f64 = 0.5523;
    // Prostokąt z rogami o promieniu (ru, rv), z dołem na wysokości `bottom`.
    let rounded = |ru: f64, rv: f64, bottom: f64, tail: bool| {
        let (cu, cv_) = (ru * (1.0 - K), rv * (1.0 - K));
        mv(ru, 0.0);
        ln(1.0 - ru, 0.0);
        cv((1.0 - cu, 0.0), (1.0, cv_), (1.0, rv));
        ln(1.0, bottom - rv);
        cv((1.0, bottom - cv_), (1.0 - cu, bottom), (1.0 - ru, bottom));
        if tail {
            ln(0.46, bottom);
            ln(0.20, 1.0);
            ln(0.27, bottom);
        }
        ln(ru, bottom);
        cv((cu, bottom), (0.0, bottom - cv_), (0.0, bottom - rv));
        ln(0.0, rv);
        cv((0.0, cv_), (cu, 0.0), (ru, 0.0));
    };
    let radius = |share: f64| {
        let r = w.abs().min(h.abs()) * share;
        ((r / w.abs().max(1e-6)).min(0.5), (r / h.abs().max(1e-6)).min(0.5))
    };
    match kind {
        Ellipse => {
            let k = K / 2.0;
            mv(0.5, 0.0);
            cv((0.5 + k, 0.0), (1.0, 0.5 - k), (1.0, 0.5));
            cv((1.0, 0.5 + k), (0.5 + k, 1.0), (0.5, 1.0));
            cv((0.5 - k, 1.0), (0.0, 0.5 + k), (0.0, 0.5));
            cv((0.0, 0.5 - k), (0.5 - k, 0.0), (0.5, 0.0));
        }
        Rounded => {
            let (ru, rv) = radius(0.22);
            rounded(ru, rv, 1.0, false);
        }
        Bubble => {
            let (ru, rv) = radius(0.2);
            rounded(ru.min(0.2), rv, 0.76, true);
        }
        Heart => {
            mv(0.5, 1.0);
            cv((0.36, 0.80), (0.0, 0.60), (0.0, 0.30));
            cv((0.0, 0.10), (0.13, 0.0), (0.27, 0.0));
            cv((0.38, 0.0), (0.46, 0.07), (0.5, 0.18));
            cv((0.54, 0.07), (0.62, 0.0), (0.73, 0.0));
            cv((0.87, 0.0), (1.0, 0.10), (1.0, 0.30));
            cv((1.0, 0.60), (0.64, 0.80), (0.5, 1.0));
        }
        Drop => {
            mv(0.5, 0.0);
            cv((0.56, 0.18), (1.0, 0.42), (1.0, 0.68));
            cv((1.0, 0.87), (0.78, 1.0), (0.5, 1.0));
            cv((0.22, 1.0), (0.0, 0.87), (0.0, 0.68));
            cv((0.0, 0.42), (0.44, 0.18), (0.5, 0.0));
        }
        _ => {
            for (i, (u, v)) in kind.points().into_iter().enumerate() {
                if i == 0 { mv(u, v) } else { ln(u, v) }
            }
        }
    }
    cr.close_path();
}

/// Wygląd kształtu: osobno obrys i wypełnienie.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub outline: Option<Rgb>,
    pub fill: Option<Rgb>,
    pub width: f64,
    pub smooth: bool,
}

impl Style {
    /// Wypełnia i obrysowuje bieżącą ścieżkę.
    pub fn paint(&self, cr: &cairo::Context) {
        cr.set_antialias(if self.smooth { cairo::Antialias::Best } else { cairo::Antialias::None });
        if let Some(c) = self.fill {
            let (r, g, b) = c.unit();
            cr.set_source_rgb(r, g, b);
            cr.fill_preserve().ok();
        }
        if let Some(c) = self.outline {
            let (r, g, b) = c.unit();
            cr.set_source_rgb(r, g, b);
            cr.set_line_width(self.width);
            cr.stroke_preserve().ok();
        }
        cr.new_path();
    }
}

pub fn draw(cr: &cairo::Context, kind: ShapeKind, r: Rect, st: &Style) {
    // Obrys mieści się wewnątrz ramki, stąd wcięcie o pół grubości.
    let n = r.norm();
    let inset = if st.outline.is_some() { st.width / 2.0 } else { 0.0 };
    let ix = inset.min(n.w() as f64 / 2.0);
    let iy = inset.min(n.h() as f64 / 2.0);
    let (sx, sy) = (if r.x1 < r.x0 { -1.0 } else { 1.0 }, if r.y1 < r.y0 { -1.0 } else { 1.0 });
    path(
        cr,
        kind,
        r.x0 as f64 + ix * sx,
        r.y0 as f64 + iy * sy,
        r.x1 as f64 - ix * sx,
        r.y1 as f64 - iy * sy,
    );
    cr.set_line_join(if kind == Rectangle { cairo::LineJoin::Miter } else { cairo::LineJoin::Round });
    st.paint(cr);
}
