//! Projekty z warstwami w otwartym formacie OpenRaster (.ora).
//!
//! To archiwum ZIP z plikami PNG i opisem `stack.xml`, które otwiera też
//! między innymi Krita. Warstwa Malarza jest tam grupą (`stack`),
//! a element pojedynczą warstwą (`layer`).

use crate::bitmap::{Bitmap, MAX_SIDE, Rgb};
use crate::doc::{Doc, Element, Layer};
use crate::io::{decode, to_image, write_file};
use image::{ImageFormat, ImageReader};
use roxmltree::Node;
use std::fmt::Write as _;
use std::io::{Cursor, Read, Seek, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// Atrybut, po którym poznajemy tło obrazu; inne programy widzą zwykłą warstwę.
const BACKGROUND: &str = "malarz-tlo";

fn png(b: &Bitmap) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    to_image(b).write_to(&mut out, ImageFormat::Png).map_err(|e| format!("Nie udało się zakodować obrazu: {e}"))?;
    Ok(out.into_inner())
}

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn attrs(name: &str, visible: bool, opacity: u8) -> String {
    format!(
        "name=\"{}\" visibility=\"{}\" opacity=\"{:.2}\" composite-op=\"svg:src-over\"",
        escape(name),
        if visible { "visible" } else { "hidden" },
        opacity as f32 / 100.0,
    )
}

/// Zapisuje dokument; `merged` to jego spłaszczony wygląd dla przeglądarek plików.
pub fn save(d: &Doc, merged: &Bitmap, path: &Path) -> Result<(), String> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let mut add = |name: &str, data: &[u8], method: CompressionMethod| {
        zip.start_file(name, SimpleFileOptions::default().compression_method(method))
            .and_then(|_| Ok(zip.write_all(data)?))
            .map_err(|e| format!("Nie udało się utworzyć projektu: {e}"))
    };
    // Ten wpis musi być pierwszy i nieskompresowany; PNG są już spakowane.
    add("mimetype", b"image/openraster", CompressionMethod::Stored)?;

    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<image version=\"0.0.3\" w=\"{}\" h=\"{}\">\n <stack>\n",
        d.w, d.h
    );
    let mut n = 0;
    // W pliku kolejność jest odwrotna: najwyższa warstwa stoi pierwsza.
    for (i, l) in d.layers.iter().enumerate().rev() {
        let lock = if l.locked { " edit-locked=\"true\"" } else { "" };
        writeln!(xml, "  <stack isolation=\"isolate\" {}{lock}>", attrs(&l.name, l.visible, l.opacity)).ok();
        for (j, e) in l.elements.iter().enumerate().rev() {
            let src = format!("data/element{n}.png");
            n += 1;
            add(&src, &png(&e.bmp)?, CompressionMethod::Stored)?;
            let sel = if i == d.active && j == l.current { " selected=\"true\"" } else { "" };
            let look = attrs(&e.name, e.visible, e.opacity);
            writeln!(xml, "   <layer {look} x=\"{}\" y=\"{}\" src=\"{src}\"{sel}/>", e.x, e.y).ok();
        }
        xml.push_str("  </stack>\n");
    }
    add("data/tlo.png", &png(&Bitmap::new(d.w, d.h, d.background.px()))?, CompressionMethod::Stored)?;
    let look = attrs("Tło", d.show_background, 100);
    writeln!(xml, "  <layer {look} x=\"0\" y=\"0\" src=\"data/tlo.png\" {BACKGROUND}=\"{}\"/>", d.background.hex()).ok();
    xml.push_str(" </stack>\n</image>\n");
    add("stack.xml", xml.as_bytes(), CompressionMethod::Deflated)?;

    let k = (256.0 / merged.w.max(merged.h) as f64).min(1.0);
    let small = |v: i32| (v as f64 * k).round() as i32;
    let thumb = merged.scale(small(merged.w), small(merged.h), true);
    add("Thumbnails/thumbnail.png", &png(&thumb)?, CompressionMethod::Stored)?;
    add("mergedimage.png", &png(merged)?, CompressionMethod::Stored)?;
    let data = zip.finish().map_err(|e| format!("Nie udało się utworzyć projektu: {e}"))?;
    write_file(path, &data.into_inner())
}

pub fn load(path: &Path) -> Result<Doc, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("Nie można odczytać pliku: {e}"))?;
    read(std::io::BufReader::new(file))
}

fn read<R: Read + Seek>(src: R) -> Result<Doc, String> {
    let bad = "Plik jest uszkodzony lub nie jest projektem OpenRaster.";
    let mut zip = ZipArchive::new(src).map_err(|_| bad)?;
    let mut xml = String::new();
    // Opis ma kilka kilobajtów; limit chroni przed spreparowanym plikiem.
    zip.by_name("stack.xml").map_err(|_| bad)?.take(8 << 20).read_to_string(&mut xml).map_err(|_| bad)?;
    let tree = roxmltree::Document::parse(&xml).map_err(|_| bad)?;
    let image = tree.root_element();
    let side = |k: &str| image.attribute(k).and_then(|v| v.parse::<i32>().ok()).filter(|v| (1..=MAX_SIDE).contains(v));
    let (Some(w), Some(h)) = (side("w"), side("h")) else { return Err(bad.into()) };
    let root = image.children().find(|n| n.has_tag_name("stack")).ok_or(bad)?;

    let mut d = Doc::new(w, h, None);
    d.layers.clear();
    let mut selected = None;
    // Tło bez naszego znacznika to zwykła warstwa innego programu.
    for n in root.children().filter(Node::is_element).collect::<Vec<_>>().into_iter().rev() {
        if let Some(c) = n.attribute(BACKGROUND).and_then(Rgb::from_hex) {
            (d.background, d.show_background) = (c, shown(&n));
            continue;
        }
        let mut l = Layer::new(label(&n, || d.free_name("Warstwa")));
        l.locked = n.attribute("edit-locked") == Some("true");
        if n.has_tag_name("stack") {
            (l.visible, l.opacity) = (shown(&n), opacity(&n));
            collect(&n, &mut zip, &mut l.elements, &mut selected)?;
        } else {
            // Pojedyncza warstwa z Krity lub GIMP-a staje się warstwą z jednym elementem.
            element(&n, &mut zip, &mut l.elements, &mut selected)?;
        }
        d.layers.push(l);
    }
    if d.layers.is_empty() {
        d.layers = Doc::new(w, h, None).layers;
    }
    d.active = d.layers.len() - 1;
    if let Some((l, e)) = selected.and_then(|id| d.find_element(id)) {
        d.select(l, e);
    }
    Ok(d)
}

fn shown(n: &Node) -> bool {
    n.attribute("visibility") != Some("hidden")
}

fn opacity(n: &Node) -> u8 {
    let o: f32 = n.attribute("opacity").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    (o.clamp(0.0, 1.0) * 100.0).round() as u8
}

fn label(n: &Node, other: impl FnOnce() -> String) -> String {
    n.attribute("name").filter(|s| !s.trim().is_empty()).map_or_else(other, String::from)
}

/// Zbiera elementy grupy od dołu; zagnieżdżone grupy trafiają na tę samą warstwę.
fn collect<R: Read + Seek>(
    n: &Node,
    zip: &mut ZipArchive<R>,
    out: &mut Vec<Element>,
    selected: &mut Option<u64>,
) -> Result<(), String> {
    for c in n.children().filter(Node::is_element).collect::<Vec<_>>().into_iter().rev() {
        if c.has_tag_name("stack") {
            let from = out.len();
            collect(&c, zip, out, selected)?;
            for e in &mut out[from..] {
                e.visible &= shown(&c);
                e.opacity = (e.opacity as u32 * opacity(&c) as u32 / 100) as u8;
            }
        } else {
            element(&c, zip, out, selected)?;
        }
    }
    Ok(())
}

fn element<R: Read + Seek>(
    n: &Node,
    zip: &mut ZipArchive<R>,
    out: &mut Vec<Element>,
    selected: &mut Option<u64>,
) -> Result<(), String> {
    let Some(src) = n.attribute("src").filter(|_| n.has_tag_name("layer")) else { return Ok(()) };
    let mut raw = Vec::new();
    zip.by_name(src)
        .map_err(|_| format!("W projekcie brakuje pliku „{src}”."))?
        .read_to_end(&mut raw)
        .map_err(|e| format!("Nie można odczytać „{src}”: {e}"))?;
    let reader = ImageReader::new(Cursor::new(raw)).with_guessed_format().map_err(|e| e.to_string())?;
    // Położenie bywa zapisane jako liczba z ułamkiem.
    let at = |k: &str| n.attribute(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0).round() as i32;
    let limit = |v: i32| v.clamp(-MAX_SIDE * 2, MAX_SIDE * 2);
    let mut e = Element::with_bitmap(label(n, || "Element".into()), limit(at("x")), limit(at("y")), decode(reader)?);
    (e.visible, e.opacity) = (shown(n), opacity(n));
    // Pusty element z nazwą nadaną przez program nadal może ją zmienić.
    e.auto_name = e.is_empty() && e.name.starts_with("Element ");
    if n.attribute("selected") == Some("true") {
        *selected = Some(e.id);
    }
    out.push(e);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projekt_wraca_w_calosci() {
        let red = Bitmap::new(6, 4, Rgb(255, 0, 0).px());
        let mut d = Doc::new(50, 40, Some(Rgb(1, 2, 3)));
        d.layers[0].elements[0] = Element::with_bitmap("Dach & <komin>".into(), -3, 7, red.clone());
        d.insert(Element { opacity: 40, visible: false, ..Element::with_bitmap("Okno \"1\"".into(), 20, 9, red) });
        d.insert(Element::new("Element 3".into()));
        let mut top = Layer { opacity: 75, locked: true, visible: false, ..Layer::new("Góra".into()) };
        top.elements.push(Element::new("Element 4".into()));
        d.layers.push(top);
        d.select(0, 1);

        let p = std::env::temp_dir().join(format!("malarz-{}.ora", std::process::id()));
        save(&d, &Bitmap::new(50, 40, 0), &p).unwrap();
        let r = load(&p).unwrap();
        assert_eq!((r.w, r.h, r.background, r.show_background), (50, 40, Rgb(1, 2, 3), true));
        assert_eq!(r.layers.len(), 2);
        assert_eq!((r.active, r.layers[0].current), (0, 1));
        for (a, b) in d.layers.iter().zip(&r.layers) {
            assert_eq!((&a.name, a.visible, a.locked, a.opacity), (&b.name, b.visible, b.locked, b.opacity));
            assert_eq!(a.elements.len(), b.elements.len());
            for (a, b) in a.elements.iter().zip(&b.elements) {
                assert_eq!((&a.name, a.visible, a.opacity, a.rect()), (&b.name, b.visible, b.opacity, b.rect()));
                assert!(a.bmp == b.bmp);
            }
        }
        // Wymóg formatu: pierwszy wpis to nieskompresowany typ pliku.
        let raw = std::fs::read(&p).unwrap();
        assert_eq!(&raw[30..54], b"mimetypeimage/openraster");
        std::fs::remove_file(p).ok();
    }

    #[test]
    fn projekt_z_innego_programu() {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let o = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in [
            ("a.png", png(&Bitmap::new(3, 3, Rgb::BLACK.px())).unwrap()),
            (
                "stack.xml",
                br#"<image w="20" h="10"><stack>
                    <stack opacity="0.5"><stack visibility="hidden"><layer src="a.png" x="4.0"/></stack><layer src="a.png"/></stack>
                    <layer name="Background" src="a.png" x="2" y="1" composite-op="svg:multiply"/>
                </stack></image>"#
                    .to_vec(),
            ),
        ] {
            zip.start_file(name, o).unwrap();
            zip.write_all(&data).unwrap();
        }
        let d = read(zip.finish().unwrap()).unwrap();
        assert_eq!((d.w, d.h, d.show_background), (20, 10, false));
        assert_eq!(d.layers.iter().map(|l| l.elements.len()).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(d.layers[1].opacity, 50);
        assert!(!d.layers[1].elements[1].visible && d.layers[1].elements[0].visible);
        assert!(read(Cursor::new(b"to nie zip".to_vec())).is_err());
    }
}
