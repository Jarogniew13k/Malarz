//! Okna dialogowe.

use super::{APP_ID, Win, hbox, vbox};
use crate::bitmap::{MAX_SIDE, Rgb};
use crate::doc::Doc;
use crate::editor::Target;
use adw::prelude::*;
use gtk::glib::clone;
use gtk::{gdk, glib};
use std::cell::Cell;
use std::rc::Rc;

/// Okno z grupami wierszy oraz przyciskami w nagłówku. Enter zatwierdza, Esc zamyka.
/// `first` to pole, w którym od razu można pisać.
fn form(
    win: &Win,
    title: &str,
    ok: &str,
    groups: &[&adw::PreferencesGroup],
    first: &adw::SpinRow,
    apply: impl Fn() + 'static,
) {
    let d = adw::Dialog::builder().title(title).content_width(440).build();
    let header = adw::HeaderBar::builder().show_start_title_buttons(false).show_end_title_buttons(false).build();
    let cancel = gtk::Button::with_label("Anuluj");
    let accept = gtk::Button::builder().label(ok).css_classes(["suggested-action"]).build();
    header.pack_start(&cancel);
    header.pack_end(&accept);
    let body = vbox(20);
    for m in [gtk::Widget::set_margin_start, gtk::Widget::set_margin_end, gtk::Widget::set_margin_bottom] {
        m(body.upcast_ref(), 18);
    }
    body.set_margin_top(6);
    for g in groups {
        body.append(*g);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&body)
        .build();
    let frame = adw::ToolbarView::new();
    frame.add_top_bar(&header);
    frame.set_content(Some(&scroll));
    d.set_child(Some(&frame));
    d.set_default_widget(Some(&accept));
    cancel.connect_clicked(clone!(
        #[weak]
        d,
        move |_| {
            d.close();
        }
    ));
    accept.connect_clicked(clone!(
        #[weak]
        d,
        move |b| {
            // Przeniesienie fokusu zatwierdza liczbę wpisywaną właśnie w polu.
            b.grab_focus();
            apply();
            d.close();
        }
    ));
    win.show_dialog(&d);
    first.grab_focus();
}

fn group(title: &str, rows: &[&gtk::Widget]) -> adw::PreferencesGroup {
    let g = adw::PreferencesGroup::builder().title(title).build();
    for r in rows {
        g.add(*r);
    }
    g
}

fn spin(title: &str, lo: f64, hi: f64, value: f64) -> adw::SpinRow {
    let r = adw::SpinRow::with_range(lo, hi, 1.0);
    r.set_title(title);
    r.set_value(value);
    if let Some(t) = r.delegate().and_downcast::<gtk::Text>() {
        t.set_activates_default(true);
    }
    r
}

fn combo(title: &str, items: &[&str]) -> adw::ComboRow {
    adw::ComboRow::builder().title(title).model(&gtk::StringList::new(items)).build()
}

fn switch(title: &str, subtitle: &str, on: bool) -> adw::SwitchRow {
    adw::SwitchRow::builder().title(title).subtitle(subtitle).active(on).build()
}

fn row_value(r: &adw::SpinRow) -> i32 {
    r.value().round() as i32
}

pub fn new_image(win: &Rc<Win>) {
    let (w, h) = {
        let ed = win.ed.borrow();
        (ed.doc.w as f64, ed.doc.h as f64)
    };
    const PRESETS: [(&str, i32, i32); 6] = [
        ("Własny rozmiar", 0, 0),
        ("HD · 1280 × 720", 1280, 720),
        ("Full HD · 1920 × 1080", 1920, 1080),
        ("Kwadrat · 1080 × 1080", 1080, 1080),
        ("A4 pionowo · 1240 × 1754", 1240, 1754),
        ("Ikona · 256 × 256", 256, 256),
    ];
    let max = MAX_SIDE as f64;
    let (sw, sh) = (spin("Szerokość", 1.0, max, w), spin("Wysokość", 1.0, max, h));
    let preset = combo("Szablon", &PRESETS.map(|p| p.0));
    preset.connect_selected_notify(clone!(
        #[weak]
        sw,
        #[weak]
        sh,
        move |c| {
            let (_, w, h) = PRESETS[c.selected() as usize % PRESETS.len()];
            if w > 0 {
                sw.set_value(w as f64);
                sh.set_value(h as f64);
            }
        }
    ));
    let clear = switch("Przezroczyste tło", "Możesz je też włączyć później ikoną oka przy tle", false);
    let g = group("", &[preset.upcast_ref(), sw.upcast_ref(), sh.upcast_ref(), clear.upcast_ref()]);
    form(
        win,
        "Nowy obraz",
        "Utwórz",
        &[&g],
        &sw.clone(),
        clone!(
            #[weak]
            win,
            move || {
                let background = (!clear.is_active()).then_some(Rgb::WHITE);
                win.ed.borrow_mut().load(Doc::new(row_value(&sw), row_value(&sh), background));
                win.flat_ok.set(false);
                win.forget_layer_selection();
                win.view.fit_when_ready();
                win.set_file(None);
            }
        ),
    );
}

pub fn resize(win: &Rc<Win>) {
    // Nieskończony kształt lub tekst najpierw staje się częścią obrazu.
    if !win.ed.borrow().has_selection() {
        win.edit(|e| e.commit());
    }
    let (w, h) = win.ed.borrow().target_size();
    let (w, h) = (w as f64, h as f64);
    let units = combo("Jednostka", &["Procenty", "Piksele"]);
    let (sw, sh) = (spin("Szerokość", 1.0, 1000.0, 100.0), spin("Wysokość", 1.0, 1000.0, 100.0));
    let keep = switch("Zachowaj proporcje", "", true);
    let smooth = switch("Wygładzaj", "Wyłącz dla grafiki z wyraźnymi pikselami", true);

    // Flaga nie pozwala polom poprawiać się nawzajem w kółko.
    let busy = Rc::new(Cell::new(false));
    let link = |from: &adw::SpinRow, to: &adw::SpinRow, ratio: f64| {
        from.connect_value_notify(clone!(
            #[weak]
            to,
            #[weak]
            keep,
            #[weak]
            units,
            #[strong]
            busy,
            move |s| {
                if keep.is_active() && !busy.replace(true) {
                    let k = if units.selected() == 0 { 1.0 } else { ratio };
                    to.set_value((s.value() * k).round().max(1.0));
                    busy.set(false);
                }
            }
        ));
    };
    link(&sw, &sh, h / w);
    link(&sh, &sw, w / h);
    units.connect_selected_notify(clone!(
        #[weak]
        sw,
        #[weak]
        sh,
        #[strong]
        busy,
        move |u| {
            busy.set(true);
            for (s, full) in [(&sw, w), (&sh, h)] {
                let v = s.value();
                if u.selected() == 0 {
                    s.set_range(1.0, 1000.0);
                    s.set_value((v / full * 100.0).round());
                } else {
                    s.set_range(1.0, MAX_SIDE as f64);
                    s.set_value((v / 100.0 * full).round());
                }
            }
            busy.set(false);
        }
    ));
    let (kx, ky) = (spin("W poziomie (°)", -85.0, 85.0, 0.0), spin("W pionie (°)", -85.0, 85.0, 0.0));
    let size = group("", &[units.upcast_ref(), sw.upcast_ref(), sh.upcast_ref(), keep.upcast_ref(), smooth.upcast_ref()]);
    let skew = group("Pochylenie", &[kx.upcast_ref(), ky.upcast_ref()]);
    let title = match win.ed.borrow().target() {
        Target::Selection => "Rozmiar zaznaczenia",
        Target::Element => "Rozmiar elementu",
        Target::Image => "Rozmiar obrazu",
    };
    form(
        win,
        title,
        "Zastosuj",
        &[&size, &skew],
        &sw.clone(),
        clone!(
            #[weak]
            win,
            move || {
                let to = |v: f64, full: f64| {
                    (if units.selected() == 0 { v / 100.0 * full } else { v }).round().max(1.0) as i32
                };
                let (nw, nh) = (to(sw.value(), w), to(sh.value(), h));
                if nw > MAX_SIDE || nh > MAX_SIDE {
                    win.error("Obraz byłby zbyt duży", &format!("Największy dopuszczalny bok to {MAX_SIDE} px."));
                    return;
                }
                win.edit(|e| e.resize(nw, nh, smooth.is_active(), (kx.value(), ky.value())));
            }
        ),
    );
}

pub fn properties(win: &Rc<Win>) {
    win.edit(|e| e.commit());
    let (w, h) = {
        let ed = win.ed.borrow();
        (ed.doc.w as f64, ed.doc.h as f64)
    };
    let info = |title: &str, value: &str| {
        // Klasa `property` wyróżnia wartość, a nazwę pokazuje drobniej.
        let r = adw::ActionRow::builder().title(title).css_classes(["property"]).use_markup(false).build();
        r.set_subtitle(value);
        r.set_subtitle_selectable(true);
        r
    };
    let path = win.file.borrow().clone();
    let meta = path.as_ref().and_then(|p| std::fs::metadata(p).ok());
    let place = path.as_ref().map_or("Jeszcze nie zapisano".into(), |p| p.display().to_string());
    let file = info("Plik", &place);
    let mut rows = vec![file];
    if let Some(m) = meta {
        let date = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|d| glib::DateTime::from_unix_local(d.as_secs() as i64).ok())
            .and_then(|d| d.format("%d.%m.%Y %H:%M").ok());
        rows.push(info("Rozmiar na dysku", &glib::format_size(m.len())));
        if let Some(d) = date {
            rows.push(info("Ostatni zapis", &d));
        }
    }
    let refs: Vec<&gtk::Widget> = rows.iter().map(|r| r.upcast_ref()).collect();
    let about = group("", &refs);

    let units = combo("Jednostka", &["Piksele", "Centymetry", "Cale"]);
    let (sw, sh) = (spin("Szerokość", 1.0, MAX_SIDE as f64, w), spin("Wysokość", 1.0, MAX_SIDE as f64, h));
    // Ile pikseli ma dana jednostka przy 96 dpi.
    let per = |i: u32| [1.0, 96.0 / 2.54, 96.0][i as usize % 3];
    let last = Cell::new(0);
    units.connect_selected_notify(clone!(
        #[weak]
        sw,
        #[weak]
        sh,
        move |u| {
            let (old, new) = (per(last.replace(u.selected())), per(u.selected()));
            for s in [&sw, &sh] {
                let v = s.value() * old / new;
                s.set_digits(if new == 1.0 { 0 } else { 2 });
                s.set_range(if new == 1.0 { 1.0 } else { 0.01 }, MAX_SIDE as f64 / new);
                s.set_value(v);
            }
        }
    ));
    let canvas = group("Płótno", &[units.upcast_ref(), sw.upcast_ref(), sh.upcast_ref()]);
    canvas.set_description(Some("Elementy wystające poza mniejsze płótno nie giną i można je wsunąć z powrotem. Jednostki liczone przy 96 dpi."));
    form(
        win,
        "Właściwości obrazu",
        "Zastosuj",
        &[&about, &canvas],
        &sw.clone(),
        clone!(
            #[weak]
            win,
            move || {
                let k = per(units.selected());
                let px = |s: &adw::SpinRow| (s.value() * k).round().max(1.0) as i32;
                win.edit(|e| e.set_canvas_size(px(&sw), px(&sh)));
            }
        ),
    );
}

const SHORTCUTS: &[(&str, &[(&str, &[&str])])] = &[
    (
        "Narzędzia",
        &[
            ("Przesuwanie elementów", &["M"]),
            ("Zaznaczanie prostokątne i odręczne", &["S", "D"]),
            ("Ołówek, pędzel, aerograf", &["O", "P", "A"]),
            ("Gumka", &["G"]),
            ("Wypełnianie i pobieranie koloru", &["W", "K"]),
            ("Tekst", &["T"]),
            ("Lupa", &["Z"]),
            ("Linia, krzywa, wielokąt", &["L", "C", "V"]),
            ("Prostokąt i elipsa", &["R", "E"]),
            ("Cieniej i grubiej", &["[", "]"]),
            ("Zamiana kolorów", &["X"]),
        ],
    ),
    (
        "Elementy i warstwy",
        &[
            ("Nowy element", &["N"]),
            ("Powiel", &["Ctrl", "D"]),
            ("Bliżej wierzchu lub spodu", &["Ctrl", "] / ["]),
            ("Wydziel zaznaczenie jako element", &["Ctrl", "J"]),
            ("Przenieś kopię elementu", &["Ctrl", "Przeciągnij"]),
            ("Usuń wybrany element", &["Delete"]),
            ("Zmień nazwę", &["F2"]),
            ("Pokaż lub ukryj panel", &["F7"]),
        ],
    ),
    (
        "Podczas rysowania",
        &[
            ("Prosto, równe boki lub proporcje", &["Shift"]),
            ("Zatwierdź kształt", &["Enter"]),
            ("Porzuć lub odznacz", &["Esc"]),
            ("Przesuń o 1 px", &["Strzałki"]),
            ("Przesuń o 10 px", &["Shift", "Strzałki"]),
            ("Zakończ pisanie", &["Ctrl", "Enter"]),
        ],
    ),
    (
        "Plik i edycja",
        &[
            ("Nowy obraz", &["Ctrl", "N"]),
            ("Otwórz", &["Ctrl", "O"]),
            ("Zapisz", &["Ctrl", "S"]),
            ("Zapisz jako", &["Ctrl", "Shift", "S"]),
            ("Drukuj", &["Ctrl", "P"]),
            ("Cofnij", &["Ctrl", "Z"]),
            ("Ponów", &["Ctrl", "Y"]),
            ("Wytnij, kopiuj, wklej", &["Ctrl", "X / C / V"]),
            ("Zaznacz wszystko", &["Ctrl", "A"]),
            ("Usuń zaznaczenie", &["Delete"]),
        ],
    ),
    (
        "Obraz",
        &[
            ("Właściwości", &["Ctrl", "E"]),
            ("Zmień rozmiar lub pochyl", &["Ctrl", "W"]),
            ("Kadruj do zaznaczenia", &["Ctrl", "Shift", "X"]),
            ("Odwróć kolory", &["Ctrl", "Shift", "I"]),
            ("Wyczyść obraz", &["Ctrl", "Shift", "Delete"]),
        ],
    ),
    (
        "Widok",
        &[
            ("Powiększ i pomniejsz", &["Ctrl", "+ / −"]),
            ("Powiększanie myszą", &["Ctrl", "Kółko"]),
            ("Rzeczywisty rozmiar", &["Ctrl", "0"]),
            ("Dopasuj do okna", &["Ctrl", "9"]),
            ("Przesuwanie widoku", &["Środkowy przycisk"]),
            ("Linijki", &["Ctrl", "R"]),
            ("Siatka pikseli", &["Ctrl", "G"]),
            ("Ukryj lub pokaż panele", &["F9"]),
            ("Pełny ekran", &["F11"]),
        ],
    ),
];

pub fn shortcuts(win: &Rc<Win>) {
    let page = adw::PreferencesPage::new();
    for (title, items) in SHORTCUTS {
        let g = adw::PreferencesGroup::builder().title(*title).build();
        for (name, keys) in *items {
            let r = adw::ActionRow::builder().title(*name).build();
            let caps = hbox(6);
            caps.set_valign(gtk::Align::Center);
            for k in *keys {
                caps.append(&gtk::Label::builder().label(*k).css_classes(["keycap"]).build());
            }
            r.add_suffix(&caps);
            g.add(&r);
        }
        page.add(&g);
    }
    let frame = adw::ToolbarView::new();
    frame.add_top_bar(&adw::HeaderBar::new());
    frame.set_content(Some(&page));
    let d = adw::Dialog::builder().title("Skróty klawiszowe").content_width(520).content_height(640).build();
    d.set_child(Some(&frame));
    win.show_dialog(&d);
}

pub fn about(win: &Rc<Win>) {
    let d = adw::AboutDialog::builder()
        .application_name("Malarz")
        .application_icon(APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .comments("Prosty edytor graficzny napisany w Ruście, z GTK 4 i libadwaita.")
        .license_type(gtk::License::MitX11)
        .build();
    win.show_dialog(&d);
}

impl Win {
    /// Pokazuje okno, a po jego zamknięciu oddaje klawiaturę płótnu. Bez tego fokus
    /// zostawał w zwiniętym menu, z którego okno otwarto, i skróty milkły.
    pub fn show_dialog(&self, d: &impl IsA<adw::Dialog>) {
        let area = self.view.area.clone();
        d.connect_closed(move |_| {
            area.grab_focus();
        });
        d.present(Some(&self.window));
    }

    /// Systemowe okno wyboru koloru dla koloru 1 lub 2.
    pub fn edit_color(self: &Rc<Self>, second: bool) {
        let win = self.clone();
        glib::spawn_future_local(async move {
            let cur = {
                let ed = win.ed.borrow();
                if second { ed.s.color2 } else { ed.s.color1 }
            };
            let (r, g, b) = cur.unit();
            let d = gtk::ColorDialog::builder()
                .title(if second { "Kolor 2" } else { "Kolor 1" })
                .with_alpha(false)
                .modal(true)
                .build();
            let start = gdk::RGBA::new(r as f32, g as f32, b as f32, 1.0);
            if let Ok(c) = d.choose_rgba_future(Some(&win.window), Some(&start)).await {
                let f = |v: f32| (v * 255.0).round() as u8;
                let c = Rgb(f(c.red()), f(c.green()), f(c.blue()));
                win.remember_color(c);
                win.set_color(second, c);
            }
        });
    }
}
