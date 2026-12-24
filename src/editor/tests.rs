use super::*;
use crate::doc::Node;
use crate::shapes::ShapeKind;

const W: u32 = 0xFFFF_FFFF;
const K: u32 = 0xFF00_0000;
const RED: Rgb = Rgb(255, 0, 0);

fn at(x: f64, y: f64) -> Ptr {
    Ptr { x, y, right: false, shift: false, ctrl: false, double: false, zoom: 1.0 }
}

fn editor(tool: Tool) -> Editor {
    let mut e = Editor::new(Doc::new(100, 80, Some(Rgb::WHITE)));
    e.s.smooth = false;
    e.set_tool(tool);
    e
}

fn drag(e: &mut Editor, a: Ptr, b: Ptr) {
    e.press(a);
    e.motion(Ptr { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0, ..b });
    e.release(b);
}

/// Liczba pikseli w danym kolorze w całym widocznym obrazie.
fn count(e: &Editor, p: u32) -> usize {
    e.flatten().px.iter().filter(|&&q| q == p).count()
}

fn get(e: &Editor, x: i32, y: i32) -> Option<u32> {
    e.flatten().get(x, y)
}

/// Maluje prostokąt wprost na bieżącym elemencie, z pominięciem historii.
fn paint(e: &mut Editor, r: Rect, p: u32) {
    let mut w = e.open(r);
    let at = r.shift(-w.x, -w.y);
    w.bmp.fill_rect(at, p);
    e.close(w);
}

/// Czy na bieżącym elemencie nic jeszcze nie ma (podgląd się nie liczy).
fn untouched(e: &Editor) -> bool {
    e.doc.element().is_some_and(|e| e.is_empty())
}

fn names(e: &Editor) -> Vec<Vec<&str>> {
    e.doc.layers.iter().map(|l| l.elements.iter().map(|e| e.name.as_str()).collect()).collect()
}

/// Rysuje prostokąt i zostawia go na bieżącym elemencie.
fn draw_rect(e: &mut Editor, a: Ptr, b: Ptr) {
    e.set_tool(Tool::Shape(ShapeKind::Rectangle));
    drag(e, a, b);
    e.commit();
}

#[test]
fn olowek_rysuje_i_da_sie_cofnac() {
    let mut e = editor(Tool::Pencil);
    drag(&mut e, at(10.0, 10.0), at(20.0, 10.0));
    assert_eq!(count(&e, K), 11);
    assert!(e.is_modified() && e.can_undo());
    e.undo();
    assert_eq!(count(&e, K), 0);
    assert!(!e.is_modified());
    e.redo();
    assert_eq!(count(&e, K), 11);
}

#[test]
fn esc_porzuca_pociagniecie() {
    let mut e = editor(Tool::Brush);
    e.press(at(10.0, 10.0));
    e.motion(at(50.0, 50.0));
    assert!(e.cancel());
    assert_eq!(count(&e, W), 8000);
    assert!(!e.can_undo());
}

#[test]
fn prawy_przycisk_uzywa_koloru_drugiego() {
    let mut e = editor(Tool::Pencil);
    e.s.color2 = RED;
    let r = |x| Ptr { right: true, ..at(x, 5.0) };
    drag(&mut e, r(3.0), r(6.0));
    assert_eq!(count(&e, RED.px()), 4);
}

#[test]
fn prostokat_ma_dokladny_obrys_i_wypelnienie() {
    let mut e = editor(Tool::Shape(ShapeKind::Rectangle));
    e.s.line_size = 1;
    e.s.fill = true;
    e.s.color2 = RED;
    drag(&mut e, at(10.0, 10.0), at(19.0, 14.0));
    assert!(untouched(&e), "przed zatwierdzeniem element jest nietknięty");
    e.commit();
    assert_eq!(count(&e, K), 2 * 10 + 2 * 3);
    assert_eq!(count(&e, RED.px()), 8 * 3);
    assert_eq!(get(&e, 10, 10), Some(K));
    assert_eq!(get(&e, 19, 14), Some(K));
    assert_eq!(get(&e, 20, 14), Some(W));
}

#[test]
fn ksztalt_mozna_przesunac_i_rozciagnac_uchwytem() {
    let mut e = editor(Tool::Shape(ShapeKind::Ellipse));
    drag(&mut e, at(10.0, 10.0), at(39.0, 29.0));
    drag(&mut e, at(25.0, 20.0), at(30.0, 25.0));
    assert_eq!(e.float_rect(), Some(Rect::new(15, 15, 30, 20)));
    drag(&mut e, at(45.0, 35.0), at(65.0, 55.0));
    assert_eq!(e.float_rect(), Some(Rect::new(15, 15, 50, 40)));
    e.undo();
    assert_eq!(count(&e, W), 8000);
    e.redo();
    assert_ne!(count(&e, W), 8000);
}

#[test]
fn przeniesienie_zaznaczenia() {
    let mut e = editor(Tool::Select);
    paint(&mut e, Rect::new(10, 10, 5, 5), K);
    drag(&mut e, at(10.0, 10.0), at(14.0, 14.0));
    assert_eq!(e.float_rect(), Some(Rect::new(10, 10, 5, 5)));
    // Małe zaznaczenie zasłaniają uchwyty, więc chwytamy je w powiększeniu.
    let z = |x, y| Ptr { zoom: 8.0, ..at(x, y) };
    drag(&mut e, z(12.3, 11.4), z(42.3, 31.4));
    e.commit();
    assert_eq!(count(&e, K), 25);
    assert_eq!(get(&e, 40, 30), Some(K));
    assert_eq!(get(&e, 10, 10), Some(W));
    e.undo();
    assert_eq!(get(&e, 10, 10), Some(K));
    assert_eq!(get(&e, 40, 30), Some(W));
}

#[test]
fn ctrl_przenosi_kopie() {
    let mut e = editor(Tool::Select);
    paint(&mut e, Rect::new(10, 10, 20, 20), K);
    drag(&mut e, at(10.0, 10.0), at(29.0, 29.0));
    drag(&mut e, Ptr { ctrl: true, ..at(22.0, 22.0) }, Ptr { ctrl: true, ..at(62.0, 62.0) });
    e.commit();
    assert_eq!(get(&e, 12, 12), Some(K));
    assert_eq!(get(&e, 52, 52), Some(K));
    assert_eq!(count(&e, K), 800);
}

#[test]
fn przezroczyste_zaznaczenie_nie_zaslania_tla() {
    let mut e = editor(Tool::Select);
    paint(&mut e, Rect::new(50, 0, 50, 80), RED.px());
    paint(&mut e, Rect::new(20, 20, 1, 1), K);
    paint(&mut e, Rect::new(21, 20, 5, 5), W);
    e.s.transparent = true;
    drag(&mut e, at(10.0, 10.0), at(39.0, 39.0));
    drag(&mut e, at(25.0, 25.0), at(75.0, 25.0));
    e.commit();
    assert_eq!(get(&e, 70, 20), Some(K));
    assert_eq!(get(&e, 71, 20), Some(RED.px()));
}

#[test]
fn lasso_zostawia_piksele_poza_obrysem() {
    let mut e = editor(Tool::Lasso);
    paint(&mut e, Rect::new(0, 0, 100, 80), K);
    e.press(at(10.0, 10.0));
    for p in [(50.0, 10.0), (10.0, 50.0)] {
        e.motion(at(p.0, p.1));
    }
    e.release(at(10.0, 10.0));
    e.delete_selection();
    assert_eq!(get(&e, 12, 12), Some(W));
    assert_eq!(get(&e, 48, 48), Some(K));
}

#[test]
fn obrot_zaznaczenia_i_calego_obrazu() {
    let mut e = editor(Tool::Select);
    paint(&mut e, Rect::new(10, 10, 1, 1), K);
    drag(&mut e, at(10.0, 10.0), at(39.0, 19.0));
    e.turn(Turn::Rotate(1));
    assert_eq!(e.float_rect().map(|r| (r.w(), r.h())), Some((10, 30)));
    e.commit();
    assert_eq!(count(&e, K), 1);
    e.turn(Turn::Rotate(1));
    assert_eq!((e.doc.w, e.doc.h), (80, 100));
    e.undo();
    assert_eq!((e.doc.w, e.doc.h), (100, 80));
}

#[test]
fn obrot_kwadratowego_i_rozciagnietego_zaznaczenia() {
    let mut e = editor(Tool::Select);
    drag(&mut e, at(10.0, 10.0), at(29.0, 29.0));
    drag(&mut e, at(30.0, 30.0), at(50.0, 40.0));
    assert_eq!(e.target_size(), (40, 30));
    e.turn(Turn::Rotate(1));
    assert_eq!(e.target_size(), (30, 40));
    e.turn(Turn::FlipH);
    assert_eq!(e.target_size(), (30, 40));
    e.turn(Turn::Rotate(2));
    assert_eq!(e.target_size(), (30, 40));
}

#[test]
fn wklejenie_wiekszego_obrazu_powieksza_plotno() {
    let mut e = editor(Tool::Pencil);
    drag(&mut e, at(5.0, 50.0), at(9.0, 50.0));
    e.undo();
    e.redo();
    e.paste(Bitmap::new(150, 20, K), (0, 0), "Wklejony obraz");
    assert_eq!((e.doc.w, e.doc.h), (150, 80));
    assert_eq!(e.tool(), Tool::Move);
    assert_eq!(names(&e), [["Element 1", "Wklejony obraz"]]);
    paint(&mut e, Rect::default(), 0);
    e.undo();
    e.undo();
    e.paste(Bitmap::new(150, 20, K), (0, 0), "Wklejony obraz");
    assert_eq!(names(&e), [["Wklejony obraz"]], "pusty element oddaje miejsce");
    assert_eq!(count(&e, K), 3000);
    e.undo();
    assert_eq!((e.doc.w, e.doc.h), (100, 80));
}

#[test]
fn kadrowanie_i_zmiana_rozmiaru() {
    let mut e = editor(Tool::Select);
    drag(&mut e, at(10.0, 10.0), at(29.0, 19.0));
    e.crop_to_selection();
    assert_eq!((e.doc.w, e.doc.h), (20, 10));
    e.resize(40, 40, true, (45.0, 0.0));
    assert_eq!((e.doc.w, e.doc.h), (80, 40));
    e.undo();
    e.undo();
    assert_eq!((e.doc.w, e.doc.h), (100, 80));
    assert!(!e.is_modified());
}

#[test]
fn uchwyt_plotna_zmienia_jego_rozmiar() {
    let mut e = editor(Tool::Pencil);
    drag(&mut e, at(105.0, 85.0), at(130.0, 60.0));
    assert_eq!((e.doc.w, e.doc.h), (130, 60));
}

#[test]
fn krzywa_zatwierdza_sie_po_drugim_wygieciu() {
    let mut e = editor(Tool::Curve);
    drag(&mut e, at(10.0, 40.0), at(90.0, 40.0));
    drag(&mut e, at(30.0, 40.0), at(30.0, 5.0));
    assert!(untouched(&e));
    drag(&mut e, at(60.0, 40.0), at(60.0, 75.0));
    assert_ne!(count(&e, W), 8000);
    assert!(matches!(e.float, Float::None));
}

#[test]
fn wielokat_zamyka_sie_przy_pierwszym_punkcie() {
    let mut e = editor(Tool::Polygon);
    e.s.fill = true;
    e.s.color2 = RED;
    drag(&mut e, at(10.0, 10.0), at(80.0, 10.0));
    drag(&mut e, at(80.0, 70.0), at(80.0, 70.0));
    drag(&mut e, at(11.0, 11.0), at(11.0, 11.0));
    assert!(matches!(e.float, Float::None));
    assert_eq!(get(&e, 65, 30), Some(RED.px()));
    assert_eq!(get(&e, 20, 60), Some(W));
}

#[test]
fn pipeta_wraca_do_poprzedniego_narzedzia() {
    let mut e = editor(Tool::Brush);
    paint(&mut e, Rect::new(0, 0, 100, 80), RED.px());
    e.set_tool(Tool::Picker);
    drag(&mut e, at(5.0, 5.0), at(5.0, 5.0));
    assert_eq!(e.s.color1, RED);
    assert_eq!(e.tool(), Tool::Brush);
    assert!(!e.can_undo());
}

#[test]
fn tekst_z_polskimi_znakami() {
    let mut e = editor(Tool::Text);
    drag(&mut e, at(5.0, 5.0), at(95.0, 40.0));
    e.edit_text(|t, _| t.insert("Zażółć gęślą"));
    e.edit_text(|t, s| t.delete(Move::Left, s));
    e.edit_text(|t, s| t.delete(Move::WordLeft, s));
    assert_eq!(e.text_mut().map(|t| t.text.clone()).as_deref(), Some("Zażółć "));
    e.edit_text(|t, s| {
        t.move_cursor(Move::LineStart, true, s);
        assert_eq!(t.selected(), "Zażółć ");
        t.move_cursor(Move::End, false, s);
    });
    assert!(untouched(&e));
    e.commit();
    assert_eq!(names(&e), [["Zażółć"]]);
    assert_ne!(count(&e, W), 8000);
    e.undo();
    assert_eq!(count(&e, W), 8000);
}

#[test]
fn podswietlenie_obejmuje_tylko_zaznaczone_wiersze() {
    let mut e = editor(Tool::Text);
    drag(&mut e, at(5.0, 5.0), at(95.0, 40.0));
    e.edit_text(|t, _| t.insert("ab\ncd"));
    e.edit_text(|t, s| t.move_cursor(Move::WordLeft, true, s));
    // Jeden wiersz bywa opisany kilkoma prostokątami, więc liczą się wysokości.
    let lines = |e: &Editor| {
        let mut y: Vec<i64> = e.overlay().highlight.iter().map(|r| r.1.round() as i64).collect();
        y.dedup();
        y.len()
    };
    assert_eq!(lines(&e), 1);
    e.edit_text(|t, _| t.select_all());
    assert_eq!(lines(&e), 2);
}

#[test]
fn puste_pole_tekstowe_nic_nie_zostawia() {
    let mut e = editor(Tool::Text);
    drag(&mut e, at(5.0, 5.0), at(95.0, 40.0));
    e.commit();
    assert!(!e.can_undo() && !e.is_modified());
}

#[test]
fn shift_wyrownuje_linie() {
    assert_eq!(snap45((0.0, 0.0), (10.0, 1.0)), (10.0, 0.0));
    assert_eq!(snap45((0.0, 0.0), (-9.0, 10.0)), (-10.0, 10.0));
    assert_eq!(snap45((0.0, 0.0), (1.0, -10.0)), (0.0, -10.0));
    assert_eq!(snap45((0.0, 0.0), (8.0, -9.0)), (9.0, -9.0));
}

#[test]
fn podglad_zgadza_sie_z_wynikiem() {
    for tool in [Tool::Shape(ShapeKind::Star5), Tool::Shape(ShapeKind::Bubble), Tool::Line, Tool::Polygon] {
        let mut e = editor(tool);
        e.s.smooth = true;
        drag(&mut e, at(10.0, 12.0), at(80.0, 61.0));
        let part = Rect::new(20, 20, 50, 40);
        let preview = e.compose(part);
        e.commit();
        // Cairo może inaczej zaokrąglić wygładzoną krawędź, stąd mała tolerancja.
        let result = e.flatten().crop(part, 0);
        let worst = preview.px.iter().zip(&result.px).map(|(a, b)| (a & 0xFF).abs_diff(b & 0xFF)).max();
        assert!(worst <= Some(20), "{tool:?}: różnica {worst:?}");
    }
}

// ---- Elementy, warstwy i przezroczystość ------------------------------------

/// Dach i okno z przykładu: dwa osobne elementy na jednej warstwie.
fn house() -> Editor {
    let mut e = editor(Tool::Pencil);
    e.s.fill = true;
    e.s.outline = false;
    draw_rect(&mut e, at(10.0, 10.0), at(59.0, 29.0));
    e.add_element();
    e.s.color1 = RED;
    draw_rect(&mut e, at(20.0, 15.0), at(29.0, 24.0));
    e
}

#[test]
fn elementy_sa_niezalezne() {
    let mut e = house();
    e.rename(e.node(), "Okno");
    assert_eq!(names(&e), [["Prostokąt", "Okno"]]);
    assert_eq!((count(&e, K), count(&e, RED.px())), (900, 100));

    // Przeciągnięcie okna odsłania dach, którego okno nigdy nie uszkodziło.
    e.set_tool(Tool::Move);
    let z = |x, y| Ptr { zoom: 8.0, ..at(x, y) };
    drag(&mut e, z(23.5, 18.5), z(73.5, 58.5));
    assert_eq!((count(&e, K), count(&e, RED.px())), (1000, 100));
    assert_eq!(get(&e, 70, 55), Some(RED.px()));

    // Kliknięcie dachu wybiera dach, a usunięcie zostawia okno.
    drag(&mut e, z(12.5, 12.5), z(12.5, 12.5));
    assert_eq!(e.name_of(e.node()).as_deref(), Some("Prostokąt"));
    assert_eq!(e.delete_node(e.node()).as_deref(), Some("Prostokąt"));
    assert_eq!((count(&e, K), count(&e, RED.px())), (0, 100));
    e.undo();
    e.undo();
    assert_eq!((count(&e, K), count(&e, RED.px())), (900, 100));
}

#[test]
fn nowy_element_nie_mnozy_pustych() {
    let mut e = editor(Tool::Pencil);
    e.add_element();
    e.add_element();
    assert_eq!(names(&e), [["Element 1"]]);
    assert!(e.take_notice().is_some() && !e.can_undo());
    drag(&mut e, at(1.0, 1.0), at(5.0, 5.0));
    e.add_element();
    assert_eq!(names(&e), [["Element 1", "Element 2"]]);
}

#[test]
fn ksztalty_jako_osobne_elementy() {
    let mut e = editor(Tool::Pencil);
    e.s.separate = true;
    draw_rect(&mut e, at(10.0, 10.0), at(20.0, 20.0));
    draw_rect(&mut e, at(30.0, 10.0), at(40.0, 20.0));
    assert_eq!(names(&e), [["Prostokąt", "Prostokąt"]]);
    e.undo();
    assert_eq!(names(&e), [["Prostokąt"]]);
}

#[test]
fn skalowanie_elementu_nie_traci_jakosci() {
    let mut e = house();
    let before = e.flatten();
    e.set_tool(Tool::Move);
    assert_eq!(e.float_rect(), Some(Rect::new(20, 15, 10, 10)));
    let z = |x, y| Ptr { zoom: 8.0, ..at(x, y) };
    drag(&mut e, z(30.0, 25.0), z(22.0, 17.0));
    assert_eq!(e.target_size(), (2, 2));
    drag(&mut e, z(22.0, 17.0), z(30.0, 25.0));
    assert!(e.flatten() == before);
}

#[test]
fn gumka_sciera_do_przezroczystosci() {
    let mut e = editor(Tool::Eraser);
    paint(&mut e, Rect::new(0, 0, 100, 80), RED.px());
    e.toggle_background();
    drag(&mut e, at(50.0, 40.0), at(50.0, 40.0));
    assert_eq!(get(&e, 50, 40), Some(0));
    assert_eq!(count(&e, 0), 16 * 16);
    e.toggle_background();
    assert_eq!(get(&e, 50, 40), Some(W));
}

#[test]
fn gumka_nie_rusza_innych_elementow() {
    let mut e = house();
    e.set_tool(Tool::Eraser);
    drag(&mut e, at(5.0, 20.0), at(95.0, 20.0));
    assert_eq!(count(&e, RED.px()), 0);
    assert_eq!(count(&e, K), 1000, "znikło okno, dach jest cały");
}

#[test]
fn wypelnianie_widzi_cale_zdjecie_ale_maluje_na_elemencie() {
    let mut e = house();
    e.add_element();
    e.set_tool(Tool::Fill);
    e.s.color1 = Rgb(0, 255, 0);
    drag(&mut e, at(25.0, 20.0), at(25.0, 20.0));
    assert_eq!(count(&e, Rgb(0, 255, 0).px()), 100);
    e.delete_node(e.node());
    assert_eq!(count(&e, RED.px()), 100, "okno pod spodem jest nietknięte");
    e.select(Node::Element(e.doc.layers[0].elements[0].id));
    e.s.fill_erase = true;
    e.set_tool(Tool::Fill);
    drag(&mut e, at(12.0, 12.0), at(12.0, 12.0));
    assert_eq!((count(&e, K), count(&e, RED.px())), (0, 100));
}

#[test]
fn krycie_i_widocznosc() {
    let mut e = editor(Tool::Pencil);
    paint(&mut e, Rect::new(0, 0, 100, 80), K);
    let (layer, element) = (Node::Layer(e.doc.layer().id), e.node());
    e.set_opacity(element, 50);
    let grey = get(&e, 5, 5).map(|p| p & 0xFF);
    assert_eq!(grey, Some(128));
    e.set_opacity(element, 100);
    e.set_opacity(layer, 50);
    assert_eq!(get(&e, 5, 5).map(|p| p & 0xFF), grey);
    e.toggle_visible(layer);
    assert_eq!(count(&e, W), 8000);
}

#[test]
fn zablokowana_warstwa_jest_nietykalna() {
    let mut e = house();
    let (id, before) = (e.doc.layer().id, e.flatten());
    e.toggle_lock(id);
    e.set_tool(Tool::Brush);
    drag(&mut e, at(5.0, 5.0), at(60.0, 60.0));
    assert!(e.take_notice().is_some_and(|n| n.contains("zablokowana")));
    e.set_tool(Tool::Move);
    drag(&mut e, at(25.0, 20.0), at(60.0, 60.0));
    assert_eq!(e.delete_node(e.node()), None);
    e.select_all();
    e.delete_selection();
    e.commit();
    assert!(e.flatten() == before);
    e.add_element();
    assert_eq!(e.doc.layers.len(), 2, "nowy element trafia na nową warstwę");
}

#[test]
fn kolejnosc_i_przenoszenie_miedzy_warstwami() {
    let mut e = house();
    let window = e.node();
    e.step_node(window, false);
    assert_eq!(count(&e, RED.px()), 0, "okno jest pod dachem");
    e.step_node(window, true);
    e.add_layer();
    e.select(window);
    e.step_node(window, true);
    assert_eq!(names(&e), [vec!["Prostokąt"], vec!["Prostokąt", "Element 1"]]);
    assert_eq!(e.node(), window);
    let layer = e.doc.layers[1].id;
    e.move_layer(layer, 0);
    assert_eq!(count(&e, RED.px()), 0);
    e.move_element(window_id(window), e.doc.layers[1].id, 9);
    assert_eq!(count(&e, RED.px()), 100);
}

fn window_id(n: Node) -> u64 {
    match n {
        Node::Element(id) | Node::Layer(id) => id,
    }
}

#[test]
fn scalanie_nie_zmienia_wygladu() {
    let mut e = house();
    e.set_opacity(e.node(), 60);
    e.add_layer();
    draw_rect(&mut e, at(40.0, 5.0), at(70.0, 60.0));
    e.set_opacity(Node::Layer(e.doc.layer().id), 40);
    let before = e.flatten();
    let close = |a: &Bitmap, b: &Bitmap| {
        a.px.iter().zip(&b.px).all(|(p, q)| [16, 8, 0].iter().all(|s| ((p >> s) & 0xFF).abs_diff((q >> s) & 0xFF) <= 2))
    };
    e.merge_down(Node::Layer(e.doc.layer().id));
    assert_eq!(e.doc.layers.len(), 1);
    assert!(close(&e.flatten(), &before), "warstwy");
    e.merge_down(e.node());
    assert_eq!(names(&e)[0].len(), 1);
    assert!(close(&e.flatten(), &before), "elementy");
    for _ in 0..3 {
        e.undo();
    }
    e.merge_all();
    assert_eq!(names(&e), [["Scalony obraz"]]);
}

#[test]
fn kopia_z_ctrl_i_wydzielenie_fragmentu() {
    let mut e = house();
    e.set_tool(Tool::Move);
    let z = |x, y| Ptr { zoom: 8.0, ctrl: true, ..at(x, y) };
    drag(&mut e, z(23.5, 18.5), z(73.5, 58.5));
    assert_eq!(count(&e, RED.px()), 200);
    assert_eq!(names(&e)[0], ["Prostokąt", "Prostokąt", "Prostokąt (kopia)"]);
    e.undo();
    assert_eq!(count(&e, RED.px()), 100);

    e.set_tool(Tool::Select);
    drag(&mut e, at(20.0, 10.0), at(24.0, 40.0));
    e.split_selection();
    assert_eq!(e.float_rect(), Some(Rect::new(20, 15, 5, 10)));
    assert_eq!(count(&e, RED.px()), 100);
    e.delete_node(e.node());
    assert_eq!(count(&e, RED.px()), 50);
}

#[test]
fn element_wystajacy_poza_obraz_nie_traci_pikseli() {
    let mut e = house();
    e.set_tool(Tool::Move);
    for _ in 0..25 {
        e.nudge(-1, 0);
    }
    assert_eq!(count(&e, RED.px()), 50);
    // Rysowanie po takim elemencie też nie może obciąć wystającej części.
    e.set_tool(Tool::Pencil);
    drag(&mut e, at(90.0, 70.0), at(90.0, 70.0));
    e.undo();
    e.set_tool(Tool::Move);
    for _ in 0..25 {
        e.nudge(1, 0);
    }
    assert_eq!(count(&e, RED.px()), 100);
}

#[test]
fn obroty_i_odbicia_calego_obrazu_przenosza_elementy() {
    let mut e = house();
    e.set_tool(Tool::Pencil);
    let before = e.flatten();
    for t in [Turn::Rotate(1), Turn::Rotate(2), Turn::Rotate(3), Turn::FlipH, Turn::FlipV] {
        e.turn(t);
        assert!(e.flatten() == t.apply(&before), "{t:?}");
        e.undo();
    }
    e.resize(200, 160, false, (0.0, 0.0));
    assert_eq!(count(&e, RED.px()), 400);
}

#[test]
fn obrot_dotyczy_tylko_wybranego_elementu() {
    let mut e = house();
    let roof = Node::Element(e.doc.layers[0].elements[0].id);
    e.set_tool(Tool::Move);
    e.select(roof);
    assert_eq!(e.target(), Target::Element);
    e.turn(Turn::Rotate(1));
    assert_eq!((e.doc.w, e.doc.h), (100, 80));
    assert_eq!(e.target_size(), (20, 50));
    assert_eq!(count(&e, RED.px()), 100);
}

#[test]
fn usuniecie_tla_to_jeden_krok_i_wlacza_przezroczystosc() {
    let mut b = Bitmap::new(60, 40, W);
    b.fill_rect(Rect::new(20, 10, 20, 20), RED.px());
    let mut e = Editor::new(Doc::from_bitmap(b, "logo"));
    let before = e.flatten();
    e.remove_backdrop();
    assert_eq!((count(&e, 0), count(&e, RED.px())), (60 * 40 - 400, 400));
    e.undo();
    assert!(e.flatten() == before && e.doc.show_background);
    e.redo();
    assert_eq!(get(&e, 0, 0), Some(0));

    let mut e = editor(Tool::Pencil);
    e.remove_backdrop();
    assert!(e.take_notice().is_some() && !e.can_undo(), "pusty element zostaje w spokoju");
}
