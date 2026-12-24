//! Pociągnięcia: ołówek, gumka, pędzle i aerograf.
//!
//! Pędzle pamiętają pokrycie każdego piksela w ramach jednego pociągnięcia
//! i mieszają kolor z obrazem *sprzed* pociągnięcia. Dzięki temu półprzezroczysty
//! marker nie ciemnieje tam, gdzie kolejne odcinki zachodzą na siebie.

use crate::bitmap::{Bitmap, Rgb, mix};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BrushKind {
    Round,
    NibRight,
    NibLeft,
    Marker,
    Crayon,
    Charcoal,
    Watercolor,
    Oil,
}

impl BrushKind {
    pub const ALL: [BrushKind; 8] = [
        BrushKind::Round,
        BrushKind::NibRight,
        BrushKind::NibLeft,
        BrushKind::Marker,
        BrushKind::Crayon,
        BrushKind::Charcoal,
        BrushKind::Watercolor,
        BrushKind::Oil,
    ];

    pub fn label(self) -> &'static str {
        match self {
            BrushKind::Round => "Okrągły",
            BrushKind::NibRight => "Stalówka prawa",
            BrushKind::NibLeft => "Stalówka lewa",
            BrushKind::Marker => "Marker",
            BrushKind::Crayon => "Kredka",
            BrushKind::Charcoal => "Węgiel",
            BrushKind::Watercolor => "Akwarela",
            BrushKind::Oil => "Farba olejna",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StrokeKind {
    Pencil,
    /// Gumka do przezroczystości; z podanym kolorem usuwa tylko piksele w tym kolorze.
    Eraser(Option<Rgb>),
    Brush(BrushKind),
    Spray,
}

/// Mały generator pseudolosowy (xorshift) – wystarcza do rozprysku farby.
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed | 1)
    }

    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f64 / u32::MAX as f64
    }
}

struct Bristle {
    dx: f64,
    dy: f64,
    r: f64,
    color: Rgb,
}

/// Końcówka pędzla: elipsa obrócona o kąt, spłaszczona `flat` razy.
#[derive(Clone, Copy)]
struct Nib {
    cos: f64,
    sin: f64,
    flat: f64,
    r: f64,
}

pub struct Stroke {
    kind: StrokeKind,
    color: Rgb,
    size: i32,
    smooth: bool,
    cov: Vec<u8>,
    last: (f64, f64),
    rng: Rng,
    bristles: Vec<Bristle>,
}

impl Stroke {
    /// Zaczyna pociągnięcie i od razu stawia pierwszy ślad.
    pub fn start(
        kind: StrokeKind,
        color: Rgb,
        size: i32,
        smooth: bool,
        seed: u32,
        at: (f64, f64),
        base: &Bitmap,
        doc: &mut Bitmap,
    ) -> Stroke {
        let mut rng = Rng::new(seed);
        let mut bristles = Vec::new();
        if kind == StrokeKind::Brush(BrushKind::Oil) {
            let r = size as f64 / 2.0;
            for _ in 0..(size as usize * 2).clamp(6, 90) {
                let (a, d) = (rng.unit() * std::f64::consts::TAU, rng.unit().sqrt() * r * 0.92);
                let shade = (rng.unit() - 0.5) * 52.0;
                let tint = |v: u8| (v as f64 + shade).clamp(0.0, 255.0) as u8;
                bristles.push(Bristle {
                    dx: a.cos() * d,
                    dy: a.sin() * d,
                    r: (r * 0.13).max(0.7) * (0.7 + rng.unit() * 0.7),
                    color: Rgb(tint(color.0), tint(color.1), tint(color.2)),
                });
            }
        }
        let needs_cov = matches!(kind, StrokeKind::Brush(b) if b != BrushKind::Oil);
        let mut s = Stroke {
            kind,
            color,
            size: size.max(1),
            smooth,
            cov: if needs_cov { vec![0; doc.px.len()] } else { Vec::new() },
            last: at,
            rng,
            bristles,
        };
        s.line_to(at, base, doc);
        s
    }

    pub fn line_to(&mut self, to: (f64, f64), base: &Bitmap, doc: &mut Bitmap) {
        let from = std::mem::replace(&mut self.last, to);
        match self.kind {
            StrokeKind::Pencil => stamp_line(doc, from, to, self.size, true, self.color.px(), None),
            StrokeKind::Eraser(only) => stamp_line(doc, from, to, self.size, false, 0, only),
            StrokeKind::Spray => self.spray(doc),
            StrokeKind::Brush(BrushKind::Oil) => {
                for b in &self.bristles {
                    let p = |q: (f64, f64)| (q.0 + b.dx, q.1 + b.dy);
                    let nib = Nib { cos: 1.0, sin: 0.0, flat: 1.0, r: b.r };
                    sweep(doc, p(from), p(to), nib, |d, i, _, _, dist, grad| {
                        let c = edge(b.r, dist, grad, true);
                        d.px[i] = mix(d.px[i], b.color, (c * 255.0) as u8);
                    });
                }
            }
            StrokeKind::Brush(kind) => self.brush(kind, from, to, base, doc),
        }
    }

    /// Kolejna porcja farby z aerografu, wołana cyklicznie przy wciśniętym przycisku.
    pub fn tick(&mut self, doc: &mut Bitmap) {
        if self.kind == StrokeKind::Spray {
            self.spray(doc);
        }
    }

    pub fn is_spray(&self) -> bool {
        self.kind == StrokeKind::Spray
    }

    fn spray(&mut self, doc: &mut Bitmap) {
        let r = self.size as f64 / 2.0;
        for _ in 0..(self.size / 2).max(4) {
            // Mniejszy wykładnik niż przy rozkładzie równomiernym zagęszcza środek.
            let (a, d) = (self.rng.unit() * std::f64::consts::TAU, self.rng.unit().powf(0.62) * r);
            let (x, y) = (self.last.0 + a.cos() * d, self.last.1 + a.sin() * d);
            doc.set(x.floor() as i32, y.floor() as i32, self.color.px());
        }
    }

    fn brush(&mut self, kind: BrushKind, a: (f64, f64), b: (f64, f64), base: &Bitmap, doc: &mut Bitmap) {
        let r = (self.size as f64 / 2.0).max(0.5);
        let (angle, flat): (f64, f64) = match kind {
            BrushKind::NibRight => (-45.0, 7.0),
            BrushKind::NibLeft => (45.0, 7.0),
            BrushKind::Marker => (-60.0, 2.5),
            _ => (0.0, 1.0),
        };
        let (sin, cos) = angle.to_radians().sin_cos();
        // Końcówka nie może być cieńsza niż mniej więcej jeden piksel.
        let nib = Nib { cos, sin, flat: flat.min(r / 0.55).max(1.0), r };
        let (cov, color, smooth) = (&mut self.cov, self.color, self.smooth);
        sweep(doc, a, b, nib, |doc, i, x, y, dist, grad| {
            let e = edge(r, dist, grad, smooth);
            if e <= 0.0 {
                return;
            }
            let t = dist / r;
            let c = match kind {
                BrushKind::Marker => e * 0.5,
                BrushKind::Crayon => {
                    let g = grain(x, y, 1.6) * 0.75 + grain(x, y, 5.0) * 0.25;
                    if g > 0.30 + 0.35 * t { e * (0.55 + 0.45 * g) } else { e * 0.06 }
                }
                BrushKind::Charcoal => {
                    let g = grain(x, y, 1.0) * 0.6 + grain(x, y, 3.0) * 0.4;
                    e * (1.0 - t * 0.8) * (0.25 + 0.75 * g) * 0.8
                }
                BrushKind::Watercolor => {
                    let s = ((1.0 - t) / 0.75).clamp(0.0, 1.0);
                    s * s * (3.0 - 2.0 * s) * (0.40 + 0.16 * grain(x, y, 9.0))
                }
                _ => e,
            };
            let c = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
            if c > cov[i] {
                cov[i] = c;
                doc.px[i] = mix(base.px[i], color, c);
            }
        });
    }
}

fn edge(r: f64, dist: f64, grad: f64, smooth: bool) -> f64 {
    if smooth {
        ((r - dist) / grad + 0.5).clamp(0.0, 1.0)
    } else if dist <= r {
        1.0
    } else {
        0.0
    }
}

/// Odwiedza piksele w zasięgu końcówki przesuwanej z `a` do `b`.
/// Do `f` trafia indeks, położenie, odległość od osi i gradient tej odległości.
fn sweep(
    doc: &mut Bitmap,
    a: (f64, f64),
    b: (f64, f64),
    n: Nib,
    mut f: impl FnMut(&mut Bitmap, usize, i32, i32, f64, f64),
) {
    let m = n.r + 1.5;
    let x0 = ((a.0.min(b.0) - m).floor() as i32).max(0);
    let y0 = ((a.1.min(b.1) - m).floor() as i32).max(0);
    let x1 = ((a.0.max(b.0) + m).ceil() as i32).min(doc.w);
    let y1 = ((a.1.max(b.1) + m).ceil() as i32).min(doc.h);
    let map = |x: f64, y: f64| (x * n.cos + y * n.sin, (y * n.cos - x * n.sin) * n.flat);
    let (sx, sy) = map(b.0 - a.0, b.1 - a.1);
    let len2 = sx * sx + sy * sy;
    for y in y0..y1 {
        for x in x0..x1 {
            let (u, v) = map(x as f64 + 0.5 - a.0, y as f64 + 0.5 - a.1);
            let t = if len2 > 0.0 { ((u * sx + v * sy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let (du, dv) = (u - t * sx, v - t * sy);
            let dist = du.hypot(dv);
            if dist > (n.r + 0.75) * n.flat {
                continue;
            }
            let grad = if dist > 1e-6 { (du / dist).hypot(dv / dist * n.flat) } else { 1.0 };
            let i = doc.idx(x, y);
            f(doc, i, x, y, dist, grad);
        }
    }
}

/// Gładki szum 0..1 stały w układzie obrazu – udaje fakturę papieru.
fn grain(x: i32, y: i32, scale: f64) -> f64 {
    let hash = |x: i32, y: i32| {
        let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
        h = (h ^ h >> 15).wrapping_mul(0x2C1B_3C6D);
        h = (h ^ h >> 12).wrapping_mul(0x297A_2D39);
        (h ^ h >> 15) as f64 / u32::MAX as f64
    };
    let (fx, fy) = (x as f64 / scale, y as f64 / scale);
    let (ix, iy) = (fx.floor() as i32, fy.floor() as i32);
    let (tx, ty) = (fx - fx.floor(), fy - fy.floor());
    let top = hash(ix, iy) * (1.0 - tx) + hash(ix + 1, iy) * tx;
    let bot = hash(ix, iy + 1) * (1.0 - tx) + hash(ix + 1, iy + 1) * tx;
    top * (1.0 - ty) + bot * ty
}

/// Ostra linia ze stempli `size`×`size` (okrągłych lub kwadratowych).
pub fn stamp_line(
    doc: &mut Bitmap,
    a: (f64, f64),
    b: (f64, f64),
    size: i32,
    round: bool,
    p: u32,
    only: Option<Rgb>,
) {
    let size = size.max(1);
    // Zakres kolumn w każdym wierszu stempla.
    let c = (size - 1) as f64 / 2.0;
    let spans: Vec<(i32, i32)> = (0..size)
        .map(|j| {
            if !round || size < 3 {
                return (0, size);
            }
            let half = ((size as f64 / 2.0).powi(2) - (j as f64 - c).powi(2)).max(0.0).sqrt();
            ((c - half).ceil() as i32, (c + half).floor() as i32 + 1)
        })
        .collect();
    let only = only.map(Rgb::px);
    let (mut x, mut y) = (a.0.floor() as i32, a.1.floor() as i32);
    let (ex, ey) = (b.0.floor() as i32, b.1.floor() as i32);
    let (dx, dy) = ((ex - x).abs(), -(ey - y).abs());
    let (sx, sy) = ((ex - x).signum(), (ey - y).signum());
    let mut err = dx + dy;
    loop {
        for (j, &(l, r)) in spans.iter().enumerate() {
            let py = y - size / 2 + j as i32;
            if py < 0 || py >= doc.h {
                continue;
            }
            let (x0, x1) = ((x - size / 2 + l).max(0), (x - size / 2 + r).min(doc.w));
            if x0 >= x1 {
                continue;
            }
            let row = doc.row_mut(py, x0, x1);
            match only {
                None => row.fill(p),
                Some(o) => row.iter_mut().filter(|q| **q == o).for_each(|q| *q = p),
            }
        }
        if (x, y) == (ex, ey) {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 0xFFFF_FFFF;

    #[test]
    fn linia_jednopikselowa_jest_ciagla() {
        let mut b = Bitmap::new(20, 20, W);
        stamp_line(&mut b, (1.5, 2.5), (15.5, 9.5), 1, true, Rgb::BLACK.px(), None);
        for x in 1..=15 {
            let n = (0..20).filter(|&y| b.get(x, y) == Some(Rgb::BLACK.px())).count();
            assert_eq!(n, 1, "kolumna {x}");
        }
    }

    #[test]
    fn gumka_kolorowa_rusza_tylko_wskazany_kolor() {
        let mut b = Bitmap::new(10, 1, W);
        b.set(4, 0, Rgb(255, 0, 0).px());
        b.set(5, 0, Rgb(0, 0, 255).px());
        let only = Some(Rgb(255, 0, 0));
        stamp_line(&mut b, (0.0, 0.0), (9.0, 0.0), 3, false, Rgb(0, 255, 0).px(), only);
        assert_eq!(b.get(4, 0), Some(Rgb(0, 255, 0).px()));
        assert_eq!(b.get(5, 0), Some(Rgb(0, 0, 255).px()));
        assert_eq!(b.get(6, 0), Some(W));
    }

    #[test]
    fn marker_nie_ciemnieje_w_jednym_pociagnieciu() {
        let base = Bitmap::new(60, 30, W);
        let mut doc = base.clone();
        let kind = StrokeKind::Brush(BrushKind::Marker);
        let mut s = Stroke::start(kind, Rgb::BLACK, 14, true, 1, (15.0, 15.0), &base, &mut doc);
        s.line_to((45.0, 15.0), &base, &mut doc);
        let once = doc.get(30, 15);
        s.line_to((15.0, 15.0), &base, &mut doc);
        assert_eq!(doc.get(30, 15), once);
        assert_ne!(once, Some(W));
    }

    #[test]
    fn kazdy_pedzel_zostawia_slad_i_miesci_sie_w_obrazie() {
        for k in BrushKind::ALL {
            for size in [1, 2, 9, 40] {
                let base = Bitmap::new(50, 50, W);
                let mut doc = base.clone();
                let kind = StrokeKind::Brush(k);
                let mut s = Stroke::start(kind, Rgb::BLACK, size, true, 3, (25.0, 25.0), &base, &mut doc);
                s.line_to((80.0, -20.0), &base, &mut doc);
                assert_ne!(doc, base, "{k:?} rozmiar {size}");
                assert!(doc.is_opaque(), "{k:?} psuje alfę");
                // Na przezroczystym tle kolor nie może przekroczyć alfy.
                let base = Bitmap::new(50, 50, 0);
                let mut doc = base.clone();
                Stroke::start(kind, Rgb::WHITE, size, true, 3, (25.0, 25.0), &base, &mut doc);
                assert!(doc.px.iter().all(|p| p & 0xFF <= p >> 24), "{k:?} poza alfą");
                assert!(!doc.is_opaque());
            }
        }
    }
}
