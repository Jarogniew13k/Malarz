//! Bitmapa w pamięci i operacje na pikselach.
//!
//! Piksel to `u32` w układzie 0xAARRGGBB z alfą przemnożoną (premultiplied),
//! czyli dokładnie w takim, jakiego używa cairo (`Format::ARgb32`).
//! Zero oznacza więc piksel całkowicie przezroczysty.

use gtk::cairo;

/// Największy dopuszczalny bok obrazu w pikselach.
pub const MAX_SIDE: i32 = 16_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const BLACK: Rgb = Rgb(0, 0, 0);
    pub const WHITE: Rgb = Rgb(255, 255, 255);

    #[inline]
    pub fn px(self) -> u32 {
        0xFF00_0000 | (self.0 as u32) << 16 | (self.1 as u32) << 8 | self.2 as u32
    }

    #[inline]
    pub fn from_px(p: u32) -> Rgb {
        Rgb((p >> 16) as u8, (p >> 8) as u8, p as u8)
    }

    /// Składowe 0..1 dla cairo.
    pub fn unit(self) -> (f64, f64, f64) {
        (self.0 as f64 / 255.0, self.1 as f64 / 255.0, self.2 as f64 / 255.0)
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    pub fn from_hex(s: &str) -> Option<Rgb> {
        let v = u32::from_str_radix(s.strip_prefix('#')?, 16).ok()?;
        (s.len() == 7).then(|| Rgb::from_px(v))
    }

    pub fn luma(self) -> f64 {
        0.299 * self.0 as f64 + 0.587 * self.1 as f64 + 0.114 * self.2 as f64
    }
}

/// Miesza kolor `fg` z tłem (także przezroczystym), `cov` w zakresie 0..=255.
#[inline]
pub fn mix(bg: u32, fg: Rgb, cov: u8) -> u32 {
    if cov == 255 {
        return fg.px();
    }
    let c = cov as u32;
    let ch = |sh: u32, f: u8| {
        let b = (bg >> sh) & 0xFF;
        ((b * (255 - c) + f as u32 * c + 127) / 255) << sh
    };
    ch(24, 255) | ch(16, fg.0) | ch(8, fg.1) | ch(0, fg.2)
}

/// Osłabia krycie piksela, `k` w zakresie 0..=255.
#[inline]
pub fn fade(p: u32, k: u32) -> u32 {
    let ch = |sh: u32| (((p >> sh) & 0xFF) * k + 127) / 255 << sh;
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// Nakłada piksel premultiplied na inny (operator OVER).
#[inline]
pub fn over(bg: u32, fg: u32) -> u32 {
    let a = fg >> 24;
    match a {
        255 => fg,
        0 => bg,
        _ => {
            let inv = 255 - a;
            let ch = |sh: u32| {
                let v = ((fg >> sh) & 0xFF) + (((bg >> sh) & 0xFF) * inv + 127) / 255;
                v.min(255) << sh
            };
            ch(24) | ch(16) | ch(8) | ch(0)
        }
    }
}

/// Prostokąt w pikselach, [x0, x1) × [y0, y1). Bywa „odwrócony” (x1 < x0).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x0: x, y0: y, x1: x + w, y1: y + h }
    }

    /// Prostokąt obejmujący oba piksele; pamięta kierunek przeciągania.
    pub fn from_pixels(a: (i32, i32), b: (i32, i32)) -> Rect {
        let axis = |s: i32, e: i32| if e >= s { (s, e + 1) } else { (s + 1, e) };
        let (x0, x1) = axis(a.0, b.0);
        let (y0, y1) = axis(a.1, b.1);
        Rect { x0, y0, x1, y1 }
    }

    pub fn norm(self) -> Rect {
        Rect {
            x0: self.x0.min(self.x1),
            y0: self.y0.min(self.y1),
            x1: self.x0.max(self.x1),
            y1: self.y0.max(self.y1),
        }
    }

    pub fn w(&self) -> i32 {
        (self.x1 - self.x0).abs()
    }

    pub fn h(&self) -> i32 {
        (self.y1 - self.y0).abs()
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn intersect(self, o: Rect) -> Rect {
        Rect {
            x0: self.x0.max(o.x0),
            y0: self.y0.max(o.y0),
            x1: self.x1.min(o.x1),
            y1: self.y1.min(o.y1),
        }
    }

    /// Najmniejszy prostokąt obejmujący oba (puste się nie liczą).
    pub fn union(self, o: Rect) -> Rect {
        match (self.is_empty(), o.is_empty()) {
            (true, _) => o,
            (_, true) => self,
            _ => Rect {
                x0: self.x0.min(o.x0),
                y0: self.y0.min(o.y0),
                x1: self.x1.max(o.x1),
                y1: self.y1.max(o.y1),
            },
        }
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && y >= self.y0 && x < self.x1 && y < self.y1
    }

    pub fn grow(self, m: i32) -> Rect {
        Rect { x0: self.x0 - m, y0: self.y0 - m, x1: self.x1 + m, y1: self.y1 + m }
    }

    pub fn shift(self, dx: i32, dy: i32) -> Rect {
        Rect { x0: self.x0 + dx, y0: self.y0 + dy, x1: self.x1 + dx, y1: self.y1 + dy }
    }
}

/// Bufor oddawany cairo bez kopiowania do `Vec<u8>`.
struct Buf(Vec<u32>);

impl AsMut<[u8]> for Buf {
    fn as_mut(&mut self) -> &mut [u8] {
        bytemuck::cast_slice_mut(&mut self.0)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Bitmap {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Bitmap {
    pub fn new(w: i32, h: i32, fill: u32) -> Bitmap {
        let (w, h) = (w.max(1), h.max(1));
        Bitmap { w, h, px: vec![fill; w as usize * h as usize] }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    #[inline]
    pub fn idx(&self, x: i32, y: i32) -> usize {
        y as usize * self.w as usize + x as usize
    }

    #[inline]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }

    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Option<u32> {
        self.contains(x, y).then(|| self.px[self.idx(x, y)])
    }

    #[inline]
    pub fn set(&mut self, x: i32, y: i32, p: u32) {
        if self.contains(x, y) {
            let i = self.idx(x, y);
            self.px[i] = p;
        }
    }

    pub fn row(&self, y: i32, x0: i32, x1: i32) -> &[u32] {
        &self.px[self.idx(x0, y)..self.idx(x0, y) + (x1 - x0) as usize]
    }

    pub fn row_mut(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u32] {
        let i = self.idx(x0, y);
        &mut self.px[i..i + (x1 - x0) as usize]
    }

    /// Wycina fragment; część poza obrazem dostaje wartość `outside`.
    pub fn crop(&self, r: Rect, outside: u32) -> Bitmap {
        let mut out = Bitmap::new(r.w(), r.h(), outside);
        let c = r.intersect(self.bounds());
        if !c.is_empty() {
            for y in c.y0..c.y1 {
                out.row_mut(y - r.y0, c.x0 - r.x0, c.x1 - r.x0).copy_from_slice(self.row(y, c.x0, c.x1));
            }
        }
        out
    }

    pub fn fill_rect(&mut self, r: Rect, p: u32) {
        let c = r.intersect(self.bounds());
        if !c.is_empty() {
            for y in c.y0..c.y1 {
                self.row_mut(y, c.x0, c.x1).fill(p);
            }
        }
    }

    /// Nakłada `src` w punkcie (x, y) z kryciem w procentach. Piksele równe `key` są pomijane.
    pub fn blit(&mut self, src: &Bitmap, x: i32, y: i32, key: Option<u32>, opacity: u8) {
        let c = Rect::new(x, y, src.w, src.h).intersect(self.bounds());
        if c.is_empty() || opacity == 0 {
            return;
        }
        let k = opacity.min(100) as u32 * 255 / 100;
        for yy in c.y0..c.y1 {
            let s = src.row(yy - y, c.x0 - x, c.x1 - x);
            for (d, &p) in self.row_mut(yy, c.x0, c.x1).iter_mut().zip(s) {
                if p != 0 && key != Some(p) {
                    *d = over(*d, if k == 255 { p } else { fade(p, k) });
                }
            }
        }
    }

    /// Obszar zajęty przez cokolwiek widocznego.
    pub fn content(&self) -> Option<Rect> {
        let blank = |y: i32| self.row(y, 0, self.w).iter().all(|&p| p == 0);
        let y0 = (0..self.h).find(|&y| !blank(y))?;
        let y1 = (0..self.h).rev().find(|&y| !blank(y))? + 1;
        let (mut x0, mut x1) = (self.w, 0);
        for y in y0..y1 {
            // Szukamy tylko poza znanym już zakresem kolumn.
            let row = self.row(y, 0, self.w);
            if let Some(l) = row[..x0 as usize].iter().position(|&p| p != 0) {
                x0 = l as i32;
            }
            if let Some(r) = row[x1 as usize..].iter().rposition(|&p| p != 0) {
                x1 += r as i32 + 1;
            }
        }
        Some(Rect { x0, y0, x1, y1 })
    }

    pub fn is_opaque(&self) -> bool {
        self.px.iter().all(|p| p >> 24 == 255)
    }

    /// Ten sam obraz na jednolitym tle.
    pub fn on_color(&self, bg: Rgb) -> Bitmap {
        let mut out = Bitmap::new(self.w, self.h, bg.px());
        out.blit(self, 0, 0, None, 100);
        out
    }

    pub fn to_surface(&self) -> cairo::ImageSurface {
        cairo::ImageSurface::create_for_data(
            Buf(self.px.clone()),
            cairo::Format::ARgb32,
            self.w,
            self.h,
            self.w * 4,
        )
        .expect("powierzchnia cairo")
    }

    /// Rysuje przez cairo w obszarze `area` (współrzędne bitmapy).
    pub fn draw(&mut self, area: Rect, f: impl FnOnce(&cairo::Context)) {
        let c = area.intersect(self.bounds());
        if c.is_empty() {
            return;
        }
        let mut surf = self.crop(c, 0).to_surface();
        {
            let cr = cairo::Context::new(&surf).expect("kontekst cairo");
            cr.translate(-c.x0 as f64, -c.y0 as f64);
            f(&cr);
        }
        surf.flush();
        let data = surf.data().expect("dane powierzchni");
        let w = c.w() as usize;
        for (i, line) in data.chunks_exact(w * 4).enumerate() {
            let dst = self.row_mut(c.y0 + i as i32, c.x0, c.x1);
            bytemuck::cast_slice_mut::<u32, u8>(dst).copy_from_slice(line);
        }
    }

    // ---- Przekształcenia ------------------------------------------------

    pub fn flip_h(&self) -> Bitmap {
        let mut out = self.clone();
        for line in out.px.chunks_exact_mut(self.w as usize) {
            line.reverse();
        }
        out
    }

    pub fn flip_v(&self) -> Bitmap {
        let mut out = Bitmap::new(self.w, self.h, 0);
        for y in 0..self.h {
            out.row_mut(self.h - 1 - y, 0, self.w).copy_from_slice(self.row(y, 0, self.w));
        }
        out
    }

    pub fn transpose(&self) -> Bitmap {
        let mut out = Bitmap::new(self.h, self.w, 0);
        for y in 0..self.h {
            for (x, &p) in self.row(y, 0, self.w).iter().enumerate() {
                out.px[x * self.h as usize + y as usize] = p;
            }
        }
        out
    }

    /// Obrót zgodnie z ruchem wskazówek zegara o `quarters` × 90°.
    pub fn rotate(&self, quarters: u8) -> Bitmap {
        match quarters % 4 {
            1 => self.transpose().flip_h(),
            2 => self.flip_h().flip_v(),
            3 => self.transpose().flip_v(),
            _ => self.clone(),
        }
    }

    pub fn invert(&mut self) {
        for p in &mut self.px {
            // Dla alfy premultiplied negatyw to a - c (a nie 255 - c).
            let a = *p >> 24;
            let ch = |sh: u32| (a - ((*p >> sh) & 0xFF).min(a)) << sh;
            *p = a << 24 | ch(16) | ch(8) | ch(0);
        }
    }

    pub fn grayscale(&mut self) {
        for p in &mut self.px {
            let l = Rgb::from_px(*p).luma().round() as u32;
            *p = (*p & 0xFF00_0000) | l << 16 | l << 8 | l;
        }
    }

    pub fn black_white(&mut self) {
        for p in &mut self.px {
            let a = *p >> 24;
            let v = if Rgb::from_px(*p).luma() * 2.0 >= a as f64 { a } else { 0 };
            *p = a << 24 | v << 16 | v << 8 | v;
        }
    }

    pub fn scale(&self, w: i32, h: i32, smooth: bool) -> Bitmap {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h) == (self.w, self.h) {
            return self.clone();
        }
        if !smooth {
            let mut out = Bitmap::new(w, h, 0);
            for y in 0..h {
                let sy = ((y as i64 * 2 + 1) * self.h as i64 / (h as i64 * 2)) as i32;
                let src = self.row(sy, 0, self.w);
                for (x, d) in out.row_mut(y, 0, w).iter_mut().enumerate() {
                    *d = src[((x as i64 * 2 + 1) * self.w as i64 / (w as i64 * 2)) as usize];
                }
            }
            return out;
        }
        // Filtr trójkątny: przy powiększaniu dwuliniowy, przy zmniejszaniu uśrednia.
        resample_rows(&resample_rows(self, w).transpose(), h).transpose()
    }

    /// Pochylenie w stopniach; `bg` wypełnia odsłonięte rogi.
    pub fn skew(&self, h_deg: f64, v_deg: f64, bg: u32) -> Bitmap {
        let a = skew_rows(self, h_deg, bg);
        if v_deg == 0.0 { a } else { skew_rows(&a.transpose(), v_deg, bg).transpose() }
    }

    /// Spójny obszar o kolorze zbliżonym do piksela (x, y);
    /// `tol` to dopuszczalna różnica kanału.
    pub fn flood_mask(&self, x: i32, y: i32, tol: u8) -> Vec<bool> {
        match self.get(x, y) {
            Some(color) => self.flood_from(vec![(x as usize, y as usize)], color, tol),
            None => vec![false; self.px.len()],
        }
    }

    /// Obszar o kolorze zbliżonym do `color`, połączony z którymś z punktów `stack`.
    fn flood_from(&self, mut stack: Vec<(usize, usize)>, color: u32, tol: u8) -> Vec<bool> {
        let mut seen = vec![false; self.px.len()];
        let near = |p: u32| p == color || tol > 0 && distance(p, color) <= tol as u32;
        let w = self.w as usize;
        while let Some((sx, sy)) = stack.pop() {
            let base = sy * w;
            if seen[base + sx] {
                continue;
            }
            let (mut l, mut r) = (sx, sx);
            while l > 0 && !seen[base + l - 1] && near(self.px[base + l - 1]) {
                l -= 1;
            }
            while r + 1 < w && !seen[base + r + 1] && near(self.px[base + r + 1]) {
                r += 1;
            }
            seen[base + l..=base + r].fill(true);
            // W sąsiednich wierszach odkładamy po jednym punkcie z każdego odcinka.
            for ny in [sy.wrapping_sub(1), sy + 1] {
                if ny >= self.h as usize {
                    continue;
                }
                let nb = ny * w;
                let mut inside = false;
                for i in l..=r {
                    let ok = !seen[nb + i] && near(self.px[nb + i]);
                    if ok && !inside {
                        stack.push((i, ny));
                    }
                    inside = ok;
                }
            }
        }
        seen
    }

    /// Najczęstszy kolor na brzegu, o ile brzeg jest w miarę jednolity.
    fn backdrop(&self, tol: u8) -> Option<u32> {
        let (w, h) = (self.w, self.h);
        let edge: Vec<u32> = (0..w)
            .flat_map(|x| [(x, 0), (x, h - 1)])
            .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]))
            .filter_map(|(x, y)| self.get(x, y))
            .collect();
        // Zbliżone odcienie wpadają do jednej przegródki, bo JPEG nigdy nie ma czystej bieli.
        let mut bins = std::collections::HashMap::<u32, (usize, u32)>::new();
        for &p in edge.iter().filter(|p| **p >> 24 == 255) {
            let e = bins.entry(p & 0xFFF0_F0F0).or_insert((0, p));
            e.0 += 1;
        }
        let color = bins.values().max_by_key(|v| **v)?.1;
        let alike = edge.iter().filter(|p| distance(**p, color) <= tol as u32).count();
        (alike * 2 >= edge.len()).then_some(color)
    }

    /// Zamienia jednolite tło stykające się z brzegiem na przezroczystość.
    /// Zwraca `None`, gdy obraz takiego tła nie ma.
    pub fn without_backdrop(&self, tol: u8) -> Option<Bitmap> {
        let bg = self.backdrop(tol)?;
        let (w, h) = (self.w, self.h);
        let near = |x: i32, y: i32| self.get(x, y).is_some_and(|p| distance(p, bg) <= tol as u32);
        let seeds = (0..w)
            .flat_map(|x| [(x, 0), (x, h - 1)])
            .chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]))
            .filter(|&(x, y)| near(x, y))
            .map(|(x, y)| (x as usize, y as usize))
            .collect();
        let gone = self.flood_from(seeds, bg, tol);
        let is_gone = |x: i32, y: i32| self.contains(x, y) && gone[self.idx(x, y)];
        let around = |x: i32, y: i32, r: i32| (-r..=r).flat_map(move |dy| (-r..=r).map(move |dx| (x + dx, y + dy)));
        let mut out = self.clone();
        for y in 0..h {
            for x in 0..w {
                let i = self.idx(x, y);
                if gone[i] {
                    out.px[i] = 0;
                    continue;
                }
                if !around(x, y, 1).any(|(x, y)| is_gone(x, y)) {
                    continue;
                }
                // Wygładzony brzeg to mieszanka tła i rysunku. Kolor rysunku podpowiada
                // najbardziej różny od tła sąsiad, a z proporcji wychodzi krycie –
                // bez tego wokół obrazka zostałaby jasna obwódka.
                let p = self.px[i];
                let near_by = around(x, y, 2).filter(|&(x, y)| !is_gone(x, y)).filter_map(|(x, y)| self.get(x, y));
                let Some(fg) = near_by.max_by_key(|q| distance(*q, bg)) else { continue };
                let (d, full) = (distance(p, bg), distance(fg, bg));
                if d < full {
                    out.px[i] = fade(fg, d * 255 / full);
                }
            }
        }
        Some(out)
    }
}

/// Największa różnica w pojedynczym kanale.
fn distance(a: u32, b: u32) -> u32 {
    [24, 16, 8, 0].into_iter().map(|sh| ((a >> sh) & 0xFF).abs_diff((b >> sh) & 0xFF)).max().unwrap_or(0)
}

fn resample_rows(src: &Bitmap, w: i32) -> Bitmap {
    if w == src.w {
        return src.clone();
    }
    let ratio = src.w as f32 / w as f32;
    let support = ratio.max(1.0);
    // Wagi są wspólne dla wszystkich wierszy.
    let weights: Vec<(usize, Vec<f32>)> = (0..w)
        .map(|i| {
            let c = (i as f32 + 0.5) * ratio - 0.5;
            let lo = ((c - support).ceil().max(0.0)) as i32;
            let hi = ((c + support).floor() as i32).min(src.w - 1);
            let mut ws: Vec<f32> =
                (lo..=hi).map(|j| (1.0 - (j as f32 - c).abs() / support).max(0.0)).collect();
            let sum: f32 = ws.iter().sum();
            ws.iter_mut().for_each(|v| *v /= sum);
            (lo as usize, ws)
        })
        .collect();
    let mut out = Bitmap::new(w, src.h, 0);
    for y in 0..src.h {
        let line = src.row(y, 0, src.w);
        for (d, (lo, ws)) in out.row_mut(y, 0, w).iter_mut().zip(&weights) {
            let mut acc = [0f32; 4];
            for (p, k) in line[*lo..].iter().zip(ws) {
                for (c, a) in acc.iter_mut().enumerate() {
                    *a += ((p >> (c * 8)) & 0xFF) as f32 * k;
                }
            }
            *d = acc.iter().enumerate().fold(0, |v, (c, a)| v | ((a + 0.5) as u32).min(255) << (c * 8));
        }
    }
    out
}

fn skew_rows(src: &Bitmap, deg: f64, bg: u32) -> Bitmap {
    let t = deg.to_radians().tan();
    let extra = (t.abs() * src.h as f64).ceil() as i32;
    if extra == 0 {
        return src.clone();
    }
    let mut out = Bitmap::new((src.w + extra).min(MAX_SIDE), src.h, bg);
    for y in 0..src.h {
        let lean = if t > 0.0 { (src.h - 1 - y) as f64 } else { y as f64 };
        let off = lean * t.abs();
        for x in 0..out.w {
            let sx = x as f64 - off;
            let i = sx.floor();
            let f = ((sx - i) * 255.0) as u32;
            let (a, b) = (src.get(i as i32, y), src.get(i as i32 + 1, y));
            if a.is_none() && b.is_none() {
                continue;
            }
            let (a, b) = (a.unwrap_or(bg), b.unwrap_or(bg));
            let ch = |sh: u32| (((a >> sh) & 0xFF) * (255 - f) + ((b >> sh) & 0xFF) * f + 127) / 255 << sh;
            out.set(x, y, ch(24) | ch(16) | ch(8) | ch(0));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Bitmap {
        let mut b = Bitmap::new(3, 2, 0);
        for (i, p) in b.px.iter_mut().enumerate() {
            *p = Rgb(i as u8 * 10, 0, 0).px();
        }
        b
    }

    #[test]
    fn obroty_i_odbicia_wracaja_do_oryginalu() {
        let b = sample();
        assert_eq!(b.rotate(1).rotate(3), b);
        assert_eq!(b.rotate(2).rotate(2), b);
        assert_eq!(b.rotate(1).rotate(1), b.rotate(2));
        assert_eq!(b.flip_h().flip_h(), b);
        assert_eq!(b.flip_v().flip_v(), b);
        // Po obrocie w prawo lewy górny róg trafia na prawo.
        let r = b.rotate(1);
        assert_eq!((r.w, r.h), (2, 3));
        assert_eq!(r.get(1, 0), b.get(0, 0));
        assert_eq!(r.get(0, 0), b.get(0, 1));
    }

    #[test]
    fn negatyw_dwa_razy_nic_nie_zmienia() {
        let mut b = sample();
        b.invert();
        assert_eq!(b.get(0, 0), Some(Rgb::WHITE.px()));
        b.invert();
        assert_eq!(b, sample());
    }

    #[test]
    fn wypelnianie_zatrzymuje_sie_na_krawedzi() {
        let mut b = Bitmap::new(20, 20, Rgb::WHITE.px());
        for i in 0..20 {
            b.set(10, i, Rgb::BLACK.px());
        }
        let m = b.flood_mask(2, 2, 0);
        assert!(m[b.idx(9, 19)]);
        assert!(!m[b.idx(10, 5)] && !m[b.idx(11, 5)]);
    }

    #[test]
    fn wypelnianie_z_tolerancja() {
        let mut b = Bitmap::new(3, 1, Rgb::WHITE.px());
        b.set(1, 0, Rgb(250, 250, 250).px());
        b.set(2, 0, Rgb(200, 200, 200).px());
        assert_eq!(b.flood_mask(0, 0, 10), [true, true, false]);
        assert_eq!(b.flood_mask(0, 0, 0), [true, false, false]);
    }

    #[test]
    fn usuwanie_jednolitego_tla() {
        let (white, red) = (Rgb::WHITE.px(), Rgb(200, 0, 0).px());
        let mut b = Bitmap::new(40, 30, white);
        b.set(3, 0, Rgb(250, 251, 249).px());
        b.fill_rect(Rect::new(10, 8, 20, 14), red);
        b.fill_rect(Rect::new(15, 12, 4, 4), white);
        // Wygładzona krawędź: pół na pół czerwień i biel.
        for y in 8..22 {
            b.set(9, y, mix(white, Rgb(200, 0, 0), 128));
        }
        let c = b.without_backdrop(25).unwrap();
        assert_eq!((c.get(0, 0), c.get(3, 0)), (Some(0), Some(0)));
        assert_eq!(c.get(20, 10), Some(red));
        assert_eq!(c.get(16, 13), Some(white), "biel zamknięta w środku zostaje");
        let edge = c.get(9, 15).unwrap();
        assert!((120..136).contains(&(edge >> 24)), "krawędź ma być półprzezroczysta: {edge:08X}");
        assert_eq!(edge & 0xFF, 0, "i bez domieszki bieli");

        // Kolorowy szum na brzegu to nie tło.
        let mut n = Bitmap::new(30, 30, white);
        for (i, p) in n.px.iter_mut().enumerate() {
            *p = Rgb((i * 37 % 256) as u8, (i * 91 % 256) as u8, (i * 53 % 256) as u8).px();
        }
        assert!(n.without_backdrop(25).is_none());
        assert!(Bitmap::new(5, 5, 0).without_backdrop(25).is_none());
    }

    #[test]
    fn zajety_obszar_i_krycie() {
        let mut b = Bitmap::new(20, 10, 0);
        assert_eq!(b.content(), None);
        b.set(7, 8, Rgb::BLACK.px());
        b.set(3, 2, Rgb::BLACK.px());
        b.set(12, 5, Rgb::BLACK.px());
        assert_eq!(b.content(), Some(Rect { x0: 3, y0: 2, x1: 13, y1: 9 }));

        let mut out = Bitmap::new(1, 1, 0);
        out.blit(&Bitmap::new(1, 1, Rgb(255, 0, 0).px()), 0, 0, None, 50);
        assert_eq!(out.px[0], 0x7F7F_0000);
        assert_eq!(out.on_color(Rgb::WHITE).px[0] >> 24, 255);
        assert_eq!(mix(0, Rgb(255, 0, 0), 127), 0x7F7F_0000);
    }

    #[test]
    fn skalowanie_jednolitego_koloru() {
        let c = Rgb(12, 200, 99).px();
        for smooth in [false, true] {
            let s = Bitmap::new(7, 5, c).scale(31, 2, smooth);
            assert_eq!((s.w, s.h), (31, 2));
            assert!(s.px.iter().all(|&p| p == c));
        }
    }

    #[test]
    fn wycinek_poza_obrazem() {
        let c = sample().crop(Rect::new(-1, -1, 3, 3), 7);
        assert_eq!(c.get(0, 0), Some(7));
        assert_eq!(c.get(1, 1), sample().get(0, 0));
    }

    #[test]
    fn pochylenie_powieksza_plotno() {
        let s = Bitmap::new(10, 10, Rgb::BLACK.px()).skew(45.0, 0.0, Rgb::WHITE.px());
        assert_eq!((s.w, s.h), (20, 10));
        assert_eq!(s.get(0, 0), Some(Rgb::WHITE.px()));
        assert_eq!(s.get(0, 9), Some(Rgb::BLACK.px()));
    }
}
