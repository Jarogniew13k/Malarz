//! Odczyt i zapis plików graficznych. Projekty z warstwami obsługuje [`crate::ora`].

use crate::bitmap::{Bitmap, MAX_SIDE, Rgb};
use crate::doc::Doc;
use crate::ora;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbImage, RgbaImage};
use std::io::{BufRead, Cursor, Seek};
use std::path::Path;

/// Rozszerzenie projektu, który zachowuje warstwy i elementy.
pub const PROJECT: &str = "ora";

/// Formaty płaskich obrazów. Ostatnia wartość mówi, czy zapisują przezroczystość.
pub const FORMATS: [(&str, &[&str], bool); 7] = [
    ("PNG", &["png"], true),
    ("JPEG", &["jpg", "jpeg"], false),
    ("WebP", &["webp"], true),
    ("BMP", &["bmp"], false),
    ("GIF", &["gif"], true),
    ("TIFF", &["tif", "tiff"], true),
    ("Ikona ICO", &["ico"], true),
];

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_project(path: &Path) -> bool {
    extension(path) == PROJECT
}

pub fn can_save_as(path: &Path) -> bool {
    let e = extension(path);
    e == PROJECT || FORMATS.iter().any(|f| f.1.contains(&e.as_str()))
}

pub fn keeps_alpha(path: &Path) -> bool {
    let e = extension(path);
    e == PROJECT || FORMATS.iter().any(|f| f.2 && f.1.contains(&e.as_str()))
}

fn explain(e: image::ImageError) -> String {
    match e {
        image::ImageError::Unsupported(_) => "Ten format pliku nie jest obsługiwany.".to_string(),
        image::ImageError::IoError(e) => format!("Nie można odczytać pliku: {e}"),
        image::ImageError::Limits(_) => "Obraz jest zbyt duży.".to_string(),
        e => format!("Plik jest uszkodzony lub nie jest obrazem ({e})."),
    }
}

/// Otwiera projekt albo zwykły obraz.
pub fn open(path: &Path) -> Result<Doc, String> {
    if is_project(path) {
        return ora::load(path);
    }
    let name: String = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("Obraz".into());
    Ok(Doc::from_bitmap(load(path)?, &name))
}

/// Wczytuje płaski obraz razem z przezroczystością.
pub fn load(path: &Path) -> Result<Bitmap, String> {
    let r = ImageReader::open(path).and_then(|r| r.with_guessed_format());
    decode(r.map_err(|e| format!("Nie można odczytać pliku: {e}"))?)
}

pub fn decode<R: BufRead + Seek>(reader: ImageReader<R>) -> Result<Bitmap, String> {
    let mut decoder = reader.into_decoder().map_err(explain)?;
    let (w, h) = decoder.dimensions();
    if w > MAX_SIDE as u32 || h > MAX_SIDE as u32 {
        return Err(format!("Obraz ma {w} × {h} pikseli, a największy obsługiwany bok to {MAX_SIDE}."));
    }
    // Zdjęcia z telefonu często są zapisane „na boku” z adnotacją w EXIF.
    let turn = decoder.orientation().map_err(explain)?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(explain)?;
    img.apply_orientation(turn);
    let img = img.into_rgba8();
    let px = img.pixels().map(|p| {
        let [r, g, b, a] = p.0.map(u32::from);
        let m = |c: u32| (c * a + 127) / 255;
        a << 24 | m(r) << 16 | m(g) << 8 | m(b)
    });
    Ok(Bitmap { w: img.width() as i32, h: img.height() as i32, px: px.collect() })
}

/// Bitmapa z alfą nieprzemnożoną, jakiej oczekują kodery.
pub fn to_image(b: &Bitmap) -> DynamicImage {
    let (w, h) = (b.w as u32, b.h as u32);
    let img = if b.is_opaque() {
        let raw = b.px.iter().flat_map(|&p| [(p >> 16) as u8, (p >> 8) as u8, p as u8]).collect();
        RgbImage::from_raw(w, h, raw).map(DynamicImage::ImageRgb8)
    } else {
        let raw = b.px.iter().flat_map(|&p| {
            let a = p >> 24;
            let ch = |sh: u32| (((p >> sh) & 0xFF) * 255 + a / 2).checked_div(a).unwrap_or(0).min(255) as u8;
            [ch(16), ch(8), ch(0), a as u8]
        });
        RgbaImage::from_raw(w, h, raw.collect()).map(DynamicImage::ImageRgba8)
    };
    img.unwrap_or_default()
}

/// Zapisuje spłaszczony obraz. Formaty bez przezroczystości dostają białe tło.
pub fn save(b: &Bitmap, path: &Path) -> Result<(), String> {
    let format = ImageFormat::from_path(path)
        .ok()
        .filter(|_| can_save_as(path))
        .ok_or("Nieznane rozszerzenie pliku. Użyj na przykład .png lub .jpg.")?;
    if format == ImageFormat::Ico && (b.w > 256 || b.h > 256) {
        return Err("Ikona ICO może mieć najwyżej 256 × 256 pikseli.".into());
    }
    let img = if keeps_alpha(path) { to_image(b) } else { to_image(&b.on_color(Rgb::WHITE)) };
    // Najpierw kodowanie do pamięci: błąd kodera nie może zniszczyć istniejącego pliku.
    let mut out = Cursor::new(Vec::new());
    let res = match format {
        ImageFormat::Jpeg => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 93).encode_image(&img),
        ImageFormat::Ico | ImageFormat::Gif => DynamicImage::from(img.to_rgba8()).write_to(&mut out, format),
        _ => img.write_to(&mut out, format),
    };
    res.map_err(|e| format!("Nie udało się zakodować obrazu: {e}"))?;
    write_file(path, &out.into_inner())
}

pub fn write_file(path: &Path, data: &[u8]) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| format!("Nie udało się zapisać pliku: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitmap::Rect;

    #[test]
    fn zapis_i_odczyt_wszystkich_formatow() {
        let mut b = Bitmap::new(40, 30, Rgb(250, 240, 10).px());
        b.fill_rect(Rect::new(5, 5, 10, 10), Rgb(0, 0, 200).px());
        let mut clear = b.clone();
        clear.fill_rect(Rect::new(20, 5, 10, 10), 0);
        let dir = std::env::temp_dir().join(format!("malarz-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (_, list, alpha) in FORMATS {
            for ext in list {
                let p = dir.join(format!("obraz.{ext}"));
                save(&b, &p).unwrap_or_else(|e| panic!("{ext}: {e}"));
                let r = load(&p).unwrap_or_else(|e| panic!("{ext}: {e}"));
                assert_eq!((r.w, r.h, r.is_opaque()), (40, 30, true), "{ext}");
                if !matches!(*ext, "jpg" | "jpeg" | "gif") {
                    assert!(r == b, "{ext} zmienia piksele");
                }
                save(&clear, &p).unwrap_or_else(|e| panic!("{ext}: {e}"));
                let hole = load(&p).unwrap().get(25, 10).unwrap();
                assert_eq!(hole == 0, alpha, "{ext}: przezroczystość");
                assert!(alpha || hole & 0xFF > 240, "{ext}: dziura ma być biała");
            }
        }
        assert!(save(&b, &dir.join("obraz.xyz")).is_err());
        assert!(save(&Bitmap::new(300, 10, 0), &dir.join("duza.ico")).is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn polprzezroczyste_piksele_przezywaja_zapis() {
        let mut b = Bitmap::new(256, 1, 0);
        for a in 0..256u32 {
            // Przemnożona czerwień o kryciu `a`.
            b.px[a as usize] = a << 24 | a << 16;
        }
        let p = std::env::temp_dir().join(format!("malarz-alfa-{}.png", std::process::id()));
        save(&b, &p).unwrap();
        assert!(load(&p).unwrap() == b);
        std::fs::remove_file(p).ok();
    }
}
