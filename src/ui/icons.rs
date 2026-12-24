//! Ikony narzędzi rysowane wektorowo w siatce 24×24.
//! Biorą kolor tekstu z motywu, więc pasują do jasnego i ciemnego.

use crate::brush::BrushKind;
use crate::shapes;
use crate::tools::Tool;
use gtk::{cairo, gdk, prelude::*};
use std::f64::consts::{PI, TAU};

/// Krycie jaśniejszego wypełnienia; kontur ma pełny kolor tekstu.
const TINT: f64 = 0.30;

/// Widżet z ikoną o boku `size` pikseli.
pub fn widget(size: i32, draw: impl Fn(&cairo::Context, &gdk::RGBA) + 'static) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder().content_width(size).content_height(size).build();
    a.set_halign(gtk::Align::Center);
    a.set_valign(gtk::Align::Center);
    a.set_draw_func(move |w, cr, width, height| {
        let k = size as f64 / 24.0;
        cr.translate((width - size) as f64 / 2.0, (height - size) as f64 / 2.0);
        cr.scale(k, k);
        cr.set_line_width(1.6);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        draw(cr, &w.color());
    });
    a
}

pub fn tool(cr: &cairo::Context, t: Tool, fg: &gdk::RGBA) {
    let ink = |a: f64| cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, a);
    let accent = || ink(TINT);
    let poly = |pts: &[(f64, f64)]| {
        cr.new_path();
        for p in pts {
            cr.line_to(p.0, p.1);
        }
    };
    // Wypełnia ścieżkę wyróżnieniem i obrysowuje kolorem tekstu.
    let both = || {
        accent();
        cr.fill_preserve().ok();
        ink(1.0);
        cr.stroke().ok();
    };
    let line = |pts: &[(f64, f64)]| {
        poly(pts);
        ink(1.0);
        cr.stroke().ok();
    };
    match t {
        Tool::Move => {
            // Strzałka kursora.
            poly(&[(5.5, 3.5), (19.5, 11.5), (13.2, 13.2), (10.2, 19.5)]);
            cr.close_path();
            both();
        }
        Tool::Select => {
            ink(1.0);
            cr.set_dash(&[2.6, 2.9], 1.0);
            cr.rectangle(3.5, 5.0, 17.0, 14.0);
            cr.stroke().ok();
            cr.set_dash(&[], 0.0);
        }
        Tool::Lasso => {
            ink(1.0);
            cr.set_dash(&[2.6, 2.9], 0.0);
            cr.move_to(9.0, 17.5);
            cr.curve_to(1.0, 15.5, 1.5, 5.0, 12.0, 4.5);
            cr.curve_to(23.0, 4.0, 23.5, 14.5, 15.0, 16.0);
            cr.curve_to(12.5, 16.5, 11.0, 17.0, 9.0, 17.5);
            cr.stroke().ok();
            cr.set_dash(&[], 0.0);
            cr.move_to(9.0, 17.5);
            cr.curve_to(7.0, 18.5, 8.0, 21.0, 5.0, 21.0);
            cr.stroke().ok();
        }
        Tool::Pencil => {
            poly(&[(7.0, 13.8), (16.2, 4.6), (19.4, 7.8), (10.2, 17.0)]);
            cr.close_path();
            both();
            line(&[(7.0, 13.8), (4.5, 19.5), (10.2, 17.0)]);
            line(&[(13.8, 7.0), (17.0, 10.2)]);
        }
        Tool::Brush => {
            line(&[(20.0, 4.0), (12.5, 11.5)]);
            cr.set_line_width(3.2);
            line(&[(20.0, 4.0), (14.0, 10.0)]);
            cr.set_line_width(1.6);
            cr.move_to(13.8, 13.0);
            cr.curve_to(14.5, 18.5, 9.0, 20.5, 4.0, 19.5);
            cr.curve_to(6.5, 18.5, 5.5, 15.5, 7.5, 13.0);
            cr.curve_to(9.0, 11.0, 12.5, 10.5, 13.8, 13.0);
            cr.close_path();
            both();
        }
        Tool::Spray => {
            cr.rectangle(11.0, 10.0, 8.0, 11.0);
            both();
            line(&[(12.5, 10.0), (12.5, 7.5), (17.5, 7.5), (17.5, 10.0)]);
            line(&[(15.0, 7.5), (15.0, 5.0)]);
            for (x, y) in [(10.5, 5.0), (7.0, 3.0), (7.0, 6.8), (3.6, 5.0), (3.6, 9.0), (3.6, 1.8)] {
                cr.arc(x, y, 1.0, 0.0, TAU);
                cr.fill().ok();
            }
        }
        Tool::Eraser => {
            poly(&[(4.0, 14.5), (13.0, 5.5), (19.5, 12.0), (12.5, 19.0), (8.5, 19.0)]);
            cr.close_path();
            ink(1.0);
            cr.stroke().ok();
            poly(&[(9.0, 9.5), (13.0, 5.5), (19.5, 12.0), (15.5, 16.0)]);
            cr.close_path();
            both();
            line(&[(8.5, 19.0), (20.5, 19.0)]);
        }
        Tool::Fill => {
            poly(&[(10.0, 4.5), (17.5, 12.0), (10.0, 19.5), (2.5, 12.0)]);
            cr.close_path();
            ink(1.0);
            cr.stroke().ok();
            poly(&[(2.5, 12.0), (17.5, 12.0), (10.0, 19.5)]);
            cr.close_path();
            both();
            line(&[(10.0, 10.0), (10.0, 2.0)]);
            cr.move_to(20.5, 13.5);
            cr.curve_to(23.0, 17.0, 22.8, 19.5, 20.5, 19.5);
            cr.curve_to(18.2, 19.5, 18.0, 17.0, 20.5, 13.5);
            ink(1.0);
            cr.fill().ok();
        }
        Tool::Picker => {
            line(&[(12.0, 8.0), (4.5, 15.5), (3.5, 20.5), (8.5, 19.5), (16.0, 12.0)]);
            line(&[(10.0, 6.0), (18.0, 14.0)]);
            cr.move_to(12.7, 8.7);
            cr.line_to(16.0, 4.6);
            cr.curve_to(18.0, 2.0, 22.0, 6.0, 19.4, 8.0);
            cr.line_to(15.3, 11.3);
            cr.close_path();
            both();
        }
        Tool::Text => {
            cr.set_line_width(2.2);
            line(&[(4.5, 8.0), (4.5, 4.5), (17.5, 4.5), (17.5, 8.0)]);
            line(&[(11.0, 4.5), (11.0, 19.5)]);
            line(&[(8.0, 19.5), (14.0, 19.5)]);
            ink(0.55);
            cr.set_line_width(1.6);
            cr.move_to(20.5, 11.0);
            cr.line_to(20.5, 21.0);
            cr.stroke().ok();
        }
        Tool::Zoom => {
            cr.arc(10.0, 10.0, 6.5, 0.0, TAU);
            ink(1.0);
            cr.stroke().ok();
            cr.set_line_width(2.6);
            cr.move_to(15.5, 15.5);
            cr.line_to(20.5, 20.5);
            cr.stroke().ok();
            cr.set_line_width(1.6);
            line(&[(7.5, 10.0), (12.5, 10.0)]);
            line(&[(10.0, 7.5), (10.0, 12.5)]);
        }
        Tool::Line => line(&[(4.0, 20.0), (20.0, 4.0)]),
        Tool::Curve => {
            ink(1.0);
            cr.move_to(3.5, 18.0);
            cr.curve_to(8.0, -2.0, 15.0, 26.0, 20.5, 6.0);
            cr.stroke().ok();
        }
        Tool::Polygon => {
            poly(&[(4.0, 9.0), (12.0, 13.0), (15.0, 4.0), (20.5, 14.0), (13.0, 20.0), (5.0, 18.5)]);
            cr.close_path();
            ink(1.0);
            cr.stroke().ok();
        }
        Tool::Shape(k) => {
            shapes::path(cr, k, 3.5, 4.0, 20.5, 20.0);
            ink(1.0);
            cr.stroke().ok();
        }
    }
}

/// Ikony poleceń. Własne, bo nie każdy system ma komplet ikon symbolicznych.
#[derive(Clone, Copy)]
pub enum Cmd {
    New,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    Menu,
    Picture,
    Swap,
    Smooth,
    Crop,
    RotateLeft,
    RotateRight,
    FlipH,
    FlipV,
    Resize,
    Transparent,
    AlignLeft,
    AlignCenter,
    AlignRight,
    Backdrop,
    Layers,
    NewLayer,
    Eye,
    EyeOff,
    Lock,
    Unlock,
    Up,
    Down,
    Left,
    Right,
    Duplicate,
    Merge,
    Trash,
    Split,
    WholeImage,
}

pub fn command(cr: &cairo::Context, c: Cmd, fg: &gdk::RGBA) {
    cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, fg.alpha() as f64);
    cr.set_line_width(1.8);
    let ink = |a: f64| cr.set_source_rgba(fg.red() as f64, fg.green() as f64, fg.blue() as f64, a * fg.alpha() as f64);
    // Wypełnia ostatni zamknięty kształt jaśniejszym odcieniem.
    let tint = || {
        cr.close_path();
        ink(TINT);
        cr.fill_preserve().ok();
        ink(1.0);
    };
    let line = |pts: &[(f64, f64)]| {
        cr.new_sub_path();
        for p in pts {
            cr.line_to(p.0, p.1);
        }
    };
    match c {
        Cmd::New => {
            line(&[(14.0, 3.5), (6.0, 3.5), (6.0, 20.5), (18.0, 20.5), (18.0, 7.5), (14.0, 3.5)]);
            line(&[(13.5, 4.0), (13.5, 8.0), (17.5, 8.0)]);
        }
        Cmd::Undo | Cmd::Redo => {
            if matches!(c, Cmd::Redo) {
                cr.translate(24.0, 0.0);
                cr.scale(-1.0, 1.0);
            }
            line(&[(8.5, 4.5), (4.0, 9.0), (8.5, 13.5)]);
            cr.move_to(4.5, 9.0);
            cr.line_to(14.0, 9.0);
            cr.curve_to(22.0, 9.0, 22.0, 19.5, 14.0, 19.5);
            cr.line_to(9.0, 19.5);
        }
        Cmd::ZoomIn | Cmd::ZoomOut => {
            line(&[(5.0, 12.0), (19.0, 12.0)]);
            if matches!(c, Cmd::ZoomIn) {
                line(&[(12.0, 5.0), (12.0, 19.0)]);
            }
        }
        Cmd::Menu => {
            for y in [6.5, 12.0, 17.5] {
                line(&[(5.0, y), (19.0, y)]);
            }
        }
        Cmd::Picture => {
            line(&[(3.5, 5.0), (20.5, 5.0), (20.5, 19.0), (3.5, 19.0), (3.5, 5.0)]);
            cr.stroke().ok();
            line(&[(4.5, 18.5), (9.5, 11.5), (13.0, 15.5), (15.0, 13.5), (19.5, 18.5)]);
            tint();
            cr.stroke().ok();
            cr.arc(15.6, 9.2, 1.5, 0.0, TAU);
            cr.fill().ok();
        }
        Cmd::Swap => {
            line(&[(8.0, 4.0), (4.0, 8.0), (8.0, 12.0)]);
            line(&[(4.5, 8.0), (19.5, 8.0)]);
            line(&[(16.0, 12.5), (20.0, 16.5), (16.0, 20.5)]);
            line(&[(19.5, 16.5), (4.5, 16.5)]);
        }
        Cmd::Smooth => {
            // Koło: lewa połowa w schodkach, prawa gładka.
            line(&[
                (12.0, 4.0), (8.5, 4.0), (8.5, 6.2), (6.2, 6.2), (6.2, 8.5), (4.0, 8.5),
                (4.0, 15.5), (6.2, 15.5), (6.2, 17.8), (8.5, 17.8), (8.5, 20.0), (12.0, 20.0),
            ]);
            ink(0.5);
            cr.stroke().ok();
            ink(1.0);
            cr.arc(12.0, 12.0, 8.0, -PI / 2.0, PI / 2.0);
        }
        Cmd::Crop => {
            line(&[(7.0, 2.5), (7.0, 17.0), (21.5, 17.0)]);
            line(&[(2.5, 7.0), (17.0, 7.0), (17.0, 21.5)]);
        }
        Cmd::RotateLeft | Cmd::RotateRight => {
            if matches!(c, Cmd::RotateLeft) {
                cr.translate(24.0, 0.0);
                cr.scale(-1.0, 1.0);
            }
            // Łuk otwarty u góry po prawej, zakończony grotem.
            cr.arc(12.0, 12.5, 7.5, PI * 0.22, PI * 1.80);
            cr.stroke().ok();
            line(&[(19.3, 3.2), (18.9, 8.4), (13.7, 8.2)]);
        }
        Cmd::FlipH | Cmd::FlipV => {
            if matches!(c, Cmd::FlipV) {
                cr.transform(cairo::Matrix::new(0.0, 1.0, 1.0, 0.0, 0.0, 0.0));
            }
            line(&[(9.0, 6.0), (9.0, 18.0), (3.0, 18.0)]);
            tint();
            cr.stroke().ok();
            line(&[(15.0, 6.0), (15.0, 18.0), (21.0, 18.0), (15.0, 6.0)]);
            cr.stroke().ok();
            cr.set_dash(&[1.5, 3.2], 0.0);
            line(&[(12.0, 3.5), (12.0, 20.5)]);
        }
        Cmd::Resize => {
            line(&[(13.5, 4.0), (20.0, 4.0), (20.0, 10.5)]);
            line(&[(19.5, 4.5), (13.5, 10.5)]);
            line(&[(10.5, 20.0), (4.0, 20.0), (4.0, 13.5)]);
            line(&[(4.5, 19.5), (10.5, 13.5)]);
        }
        Cmd::Transparent | Cmd::Backdrop => {
            cr.rectangle(4.0, 4.0, 16.0, 16.0);
            cr.stroke().ok();
            if matches!(c, Cmd::Transparent) {
                cr.rectangle(4.5, 4.5, 7.5, 7.5);
                cr.rectangle(12.0, 12.0, 7.5, 7.5);
                ink(0.55);
                cr.fill().ok();
            } else {
                cr.rectangle(4.5, 4.5, 15.0, 15.0);
                ink(TINT);
                cr.fill().ok();
                ink(1.0);
                line(&[(8.5, 9.0), (8.5, 8.0), (15.5, 8.0), (15.5, 9.0)]);
                line(&[(12.0, 8.0), (12.0, 16.0)]);
            }
        }
        Cmd::Layers => {
            line(&[(12.0, 3.5), (21.0, 8.5), (12.0, 13.5), (3.0, 8.5), (12.0, 3.5)]);
            tint();
            cr.stroke().ok();
            line(&[(3.5, 12.5), (12.0, 17.0), (20.5, 12.5)]);
            line(&[(3.5, 16.5), (12.0, 21.0), (20.5, 16.5)]);
        }
        Cmd::NewLayer => {
            line(&[(10.0, 8.0), (18.0, 12.5), (10.0, 17.0), (2.0, 12.5), (10.0, 8.0)]);
            tint();
            cr.stroke().ok();
            line(&[(2.5, 16.5), (10.0, 20.8), (17.5, 16.5)]);
            line(&[(18.5, 2.5), (18.5, 9.5)]);
            line(&[(15.0, 6.0), (22.0, 6.0)]);
        }
        Cmd::Eye | Cmd::EyeOff => {
            cr.move_to(2.5, 12.0);
            cr.curve_to(7.0, 4.5, 17.0, 4.5, 21.5, 12.0);
            cr.curve_to(17.0, 19.5, 7.0, 19.5, 2.5, 12.0);
            if matches!(c, Cmd::EyeOff) {
                ink(0.55);
                cr.stroke().ok();
                ink(1.0);
                line(&[(5.0, 20.0), (19.0, 4.0)]);
            } else {
                cr.stroke().ok();
                cr.arc(12.0, 12.0, 3.0, 0.0, TAU);
                cr.fill().ok();
            }
        }
        Cmd::Lock | Cmd::Unlock => {
            cr.rectangle(5.5, 11.0, 13.0, 9.5);
            ink(TINT);
            cr.fill_preserve().ok();
            ink(1.0);
            cr.stroke().ok();
            let open = matches!(c, Cmd::Unlock);
            cr.move_to(8.0, 11.0);
            cr.line_to(8.0, 8.0);
            cr.arc(12.0, 8.0, 4.0, PI, if open { PI * 1.85 } else { TAU });
            if !open {
                cr.line_to(16.0, 11.0);
            }
        }
        Cmd::Up | Cmd::Down => {
            if matches!(c, Cmd::Down) {
                cr.translate(0.0, 24.0);
                cr.scale(1.0, -1.0);
            }
            line(&[(12.0, 19.5), (12.0, 5.0)]);
            line(&[(6.0, 10.5), (12.0, 4.5), (18.0, 10.5)]);
        }
        Cmd::Left | Cmd::Right => {
            if matches!(c, Cmd::Right) {
                cr.translate(24.0, 0.0);
                cr.scale(-1.0, 1.0);
            }
            line(&[(19.5, 12.0), (5.0, 12.0)]);
            line(&[(10.5, 6.0), (4.5, 12.0), (10.5, 18.0)]);
        }
        Cmd::Duplicate => {
            cr.rectangle(8.5, 8.5, 12.0, 12.0);
            ink(TINT);
            cr.fill_preserve().ok();
            ink(1.0);
            cr.stroke().ok();
            line(&[(15.5, 5.0), (15.5, 3.5), (3.5, 3.5), (3.5, 15.5), (5.0, 15.5)]);
        }
        Cmd::Merge => {
            line(&[(12.0, 3.0), (12.0, 13.5)]);
            line(&[(7.5, 9.5), (12.0, 14.0), (16.5, 9.5)]);
            line(&[(4.0, 15.5), (4.0, 20.0), (20.0, 20.0), (20.0, 15.5)]);
        }
        Cmd::Trash => {
            line(&[(4.0, 6.5), (20.0, 6.5)]);
            line(&[(9.0, 6.0), (9.0, 3.5), (15.0, 3.5), (15.0, 6.0)]);
            cr.stroke().ok();
            line(&[(6.0, 7.0), (7.0, 20.5), (17.0, 20.5), (18.0, 7.0)]);
            tint();
        }
        Cmd::Split => {
            cr.set_dash(&[2.4, 2.8], 0.0);
            line(&[(3.5, 9.0), (3.5, 20.5), (15.0, 20.5)]);
            cr.stroke().ok();
            cr.set_dash(&[], 0.0);
            line(&[(9.0, 4.0), (20.0, 4.0), (20.0, 15.0), (9.0, 15.0), (9.0, 4.0)]);
            tint();
        }
        Cmd::WholeImage => {
            line(&[(3.5, 8.0), (3.5, 3.5), (8.0, 3.5)]);
            line(&[(16.0, 3.5), (20.5, 3.5), (20.5, 8.0)]);
            line(&[(20.5, 16.0), (20.5, 20.5), (16.0, 20.5)]);
            line(&[(8.0, 20.5), (3.5, 20.5), (3.5, 16.0)]);
            cr.stroke().ok();
            line(&[(12.0, 7.0), (17.0, 12.0), (12.0, 17.0), (7.0, 12.0), (12.0, 7.0)]);
            tint();
        }
        Cmd::AlignLeft | Cmd::AlignCenter | Cmd::AlignRight => {
            for (y, len) in [(5.5, 16.0), (10.0, 10.0), (14.5, 14.0), (19.0, 8.0)] {
                let x = match c {
                    Cmd::AlignLeft => 4.0,
                    Cmd::AlignRight => 20.0 - len,
                    _ => 12.0 - len / 2.0,
                };
                line(&[(x, y), (x + len, y)]);
            }
        }
    }
    cr.stroke().ok();
}

/// Próbka pociągnięcia dla listy pędzli.
pub fn brush(cr: &cairo::Context, k: BrushKind, w: i32, h: i32, fg: &gdk::RGBA) {
    use crate::bitmap::{Bitmap, Rgb};
    use crate::brush::{Stroke, StrokeKind};
    let c = |v: f32| (v * 255.0) as u8;
    let color = Rgb(c(fg.red()), c(fg.green()), c(fg.blue()));
    // Na czarnym i na białym tle osobno – z różnicy wychodzi przezroczystość.
    let draw = |bg: Rgb| {
        let base = Bitmap::new(w, h, bg.px());
        let mut b = base.clone();
        let at = |t: f64| {
            let x = 9.0 + t * (w as f64 - 18.0);
            (x, h as f64 / 2.0 - (t * TAU).sin() * h as f64 * 0.22)
        };
        let mut s = Stroke::start(StrokeKind::Brush(k), color, 9, true, 7, at(0.0), &base, &mut b);
        for i in 1..=30 {
            s.line_to(at(i as f64 / 30.0), &base, &mut b);
        }
        b
    };
    let (dark, light) = (draw(Rgb::BLACK), draw(Rgb::WHITE));
    let mut out = dark.clone();
    for (o, l) in out.px.iter_mut().zip(&light.px) {
        let a = 255 - (l & 0xFF).saturating_sub(*o & 0xFF);
        *o = (*o & 0x00FF_FFFF) | a << 24;
    }
    cr.set_source_surface(out.to_surface(), 0.0, 0.0).ok();
    cr.paint().ok();
}

/// Tryb obrysu i wypełnienia kształtu.
pub fn fill_mode(cr: &cairo::Context, outline: bool, fill: bool, fg: &gdk::RGBA) {
    let (r, g, b) = (fg.red() as f64, fg.green() as f64, fg.blue() as f64);
    cr.arc(12.0, 12.0, 8.0, 0.0, 2.0 * PI);
    if fill {
        cr.set_source_rgba(r, g, b, if outline { TINT } else { 1.0 });
        cr.fill_preserve().ok();
    }
    if outline {
        cr.set_line_width(2.0);
        cr.set_source_rgba(r, g, b, 1.0);
        cr.stroke().ok();
    }
    cr.new_path();
}

/// Tęczowe kółko przycisku otwierającego wybór dowolnego koloru.
pub fn color_wheel(cr: &cairo::Context) {
    const STOPS: [(f64, f64, f64); 6] = [
        (0.93, 0.26, 0.30),
        (0.97, 0.70, 0.17),
        (0.40, 0.78, 0.33),
        (0.18, 0.74, 0.78),
        (0.30, 0.45, 0.93),
        (0.80, 0.32, 0.80),
    ];
    cr.set_line_cap(cairo::LineCap::Butt);
    cr.set_line_width(4.0);
    for i in 0..60 {
        let t = i as f64 / 10.0;
        let (a, b) = (STOPS[t as usize % 6], STOPS[(t as usize + 1) % 6]);
        let f = t.fract();
        let m = |x: f64, y: f64| x + (y - x) * f;
        cr.set_source_rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2));
        // Mała zakładka, żeby między wycinkami nie było szczelin.
        cr.arc(12.0, 12.0, 8.5, TAU * i as f64 / 60.0, TAU * (i as f64 + 1.3) / 60.0);
        cr.stroke().ok();
    }
}
