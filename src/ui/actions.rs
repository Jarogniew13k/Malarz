//! Akcje, menu i skróty klawiaturowe.

use super::{Win, dialogs};
use crate::bitmap::{Bitmap, Rgb};
use crate::editor::Turn;
use super::view::{from_texture, to_texture};
use gtk::glib::clone;
use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::path::PathBuf;
use std::rc::Rc;

const ACCELS: &[(&str, &[&str])] = &[
    ("app.new-window", &["<Control><Shift>n"]),
    ("win.new", &["<Control>n"]),
    ("win.open", &["<Control>o"]),
    ("win.save", &["<Control>s"]),
    ("win.save-as", &["<Control><Shift>s", "F12"]),
    ("win.print", &["<Control>p"]),
    ("win.props", &["<Control>e"]),
    ("window.close", &["<Control>q", "<Alt>F4"]),
    ("win.undo", &["<Control>z"]),
    ("win.redo", &["<Control>y", "<Control><Shift>z"]),
    ("win.cut", &["<Control>x"]),
    ("win.copy", &["<Control>c"]),
    ("win.paste", &["<Control>v"]),
    ("win.select-all", &["<Control>a"]),
    ("win.crop", &["<Control><Shift>x"]),
    ("win.zoom-in", &["<Control>plus", "<Control>equal", "<Control>KP_Add", "<Control>Page_Up"]),
    ("win.zoom-out", &["<Control>minus", "<Control>KP_Subtract", "<Control>Page_Down"]),
    ("win.zoom-100", &["<Control>0", "<Control>KP_0"]),
    ("win.zoom-fit", &["<Control>9"]),
    ("win.rulers", &["<Control>r"]),
    ("win.grid", &["<Control>g"]),
    ("win.layers", &["F7"]),
    ("win.split", &["<Control>j"]),
    ("win.node-duplicate", &["<Control>d"]),
    ("win.node-up", &["<Control>bracketright"]),
    ("win.node-down", &["<Control>bracketleft"]),
    ("win.panels", &["F9"]),
    ("win.fullscreen", &["F11"]),
    ("win.resize", &["<Control>w"]),
    ("win.invert", &["<Control><Shift>i"]),
    ("win.clear", &["<Control><Shift>Delete"]),
    ("win.shortcuts", &["F1", "<Control>question"]),
];

pub fn set_accels(app: &adw::Application) {
    for (action, keys) in ACCELS {
        app.set_accels_for_action(action, keys);
    }
    let new = gio::SimpleAction::new("new-window", None);
    new.connect_activate(clone!(
        #[weak]
        app,
        move |_, _| Win::open(&app, None)
    ));
    app.add_action(&new);
}

fn section(items: &[(&str, &str)]) -> gio::Menu {
    let m = gio::Menu::new();
    for (label, action) in items {
        m.append(Some(label), Some(action));
    }
    m
}

fn sections(list: &[gio::Menu]) -> gio::Menu {
    let m = gio::Menu::new();
    for s in list {
        m.append_section(None, s);
    }
    m
}

/// Menu przy przycisku „Otwórz”: najczęstsze polecenia i ostatnio używane pliki.
pub fn file_menu(recent: &gio::Menu) -> gio::Menu {
    let m = gio::Menu::new();
    m.append_section(None, &section(&[("_Nowy obraz…", "win.new"), ("_Otwórz…", "win.open"), ("_Wklej z pliku…", "win.paste-from")]));
    m.append_section(Some("Ostatnio używane"), recent);
    m.append_section(None, &section(&[("_Zapisz", "win.save"), ("Zapisz _jako…", "win.save-as")]));
    m
}

/// Rodzaj tła obrazu oraz usuwanie tła z obrazka.
pub fn background_menu() -> gio::Menu {
    sections(&[
        section(&[
            ("_Przezroczyste", "win.background::brak"),
            ("_Białe", "win.background::biel"),
            ("_Inny kolor…", "win.background::kolor"),
        ]),
        section(&[("_Usuń tło z obrazka", "win.remove-backdrop")]),
    ])
}

pub fn main_menu() -> gio::Menu {
    let edit = sections(&[
        section(&[("_Cofnij", "win.undo"), ("P_onów", "win.redo")]),
        section(&[
            ("_Wytnij", "win.cut"),
            ("_Kopiuj", "win.copy"),
            ("Wk_lej", "win.paste"),
            ("_Usuń zaznaczenie", "win.delete"),
            ("Z_aznacz wszystko", "win.select-all"),
        ]),
        section(&[("Wklej z pl_iku…", "win.paste-from"), ("Zapi_sz zaznaczenie…", "win.copy-to")]),
    ]);
    let theme = section(&[
        ("Jak w _systemie", "win.theme::system"),
        ("_Jasny", "win.theme::jasny"),
        ("_Ciemny", "win.theme::ciemny"),
    ]);
    let layers = sections(&[
        section(&[("Nowy _element", "win.add-element"), ("Nowa _warstwa", "win.add-layer")]),
        section(&[
            ("Zmień _nazwę…", "win.node-rename"),
            ("_Powiel", "win.node-duplicate"),
            ("Bliżej wi_erzchu", "win.node-up"),
            ("_Bliżej spodu", "win.node-down"),
            ("_Scal z tym poniżej", "win.node-merge"),
            ("Scal _wszystko", "win.merge-all"),
            ("_Usuń", "win.node-delete"),
        ]),
        section(&[("Każdy kształt i tekst _osobno", "win.separate")]),
    ]);
    let more = gio::Menu::new();
    more.append_submenu(Some("_Edycja"), &edit);
    more.append_submenu(Some("Warstwy i _elementy"), &layers);
    more.append_submenu(Some("_Motyw"), &theme);
    sections(&[
        section(&[("Nowe _okno", "app.new-window")]),
        section(&[
            ("Zapisz _jako…", "win.save-as"),
            ("_Drukuj…", "win.print"),
            ("_Właściwości obrazu", "win.props"),
        ]),
        more,
        section(&[("_Skróty klawiszowe", "win.shortcuts"), ("O _programie Malarz", "win.about")]),
    ])
}

pub fn image_menu() -> gio::Menu {
    let size = section(&[("Zmień _rozmiar lub pochyl…", "win.resize"), ("_Kadruj do zaznaczenia", "win.crop")]);
    size.append_submenu(Some("_Tło obrazu"), &background_menu());
    sections(&[
        size,
        section(&[
            ("Obróć w _prawo", "win.rotate-right"),
            ("Obróć w _lewo", "win.rotate-left"),
            ("Obróć o _180°", "win.rotate-180"),
            ("Odbij w po_ziomie", "win.flip-h"),
            ("Odbij w pio_nie", "win.flip-v"),
        ]),
        section(&[
            ("Od_wróć kolory", "win.invert"),
            ("Odcienie _szarości", "win.gray"),
            ("Czerń i _biel", "win.black-white"),
        ]),
        section(&[("Wycz_yść obraz", "win.clear")]),
    ])
}

pub fn view_menu() -> gio::Menu {
    sections(&[
        section(&[
            ("_Dopasuj do okna", "win.zoom-fit"),
            ("_100%", "win.zoom-100"),
            ("_200%", "win.zoom-to(2.0)"),
            ("_400%", "win.zoom-to(4.0)"),
            ("_800%", "win.zoom-to(8.0)"),
        ]),
        section(&[("_Linijki", "win.rulers"), ("_Siatka pikseli", "win.grid")]),
        section(&[("_Warstwy i elementy", "win.layers"), ("_Panele", "win.panels"), ("_Pełny ekran", "win.fullscreen")]),
    ])
}

pub fn context_menu() -> gio::Menu {
    let m = gio::Menu::new();
    for s in [
        section(&[
            ("Wytnij", "win.cut"),
            ("Kopiuj", "win.copy"),
            ("Wklej", "win.paste"),
            ("Usuń", "win.delete"),
            ("Zaznacz wszystko", "win.select-all"),
        ]),
        section(&[
            ("Wydziel jako osobny element", "win.split"),
            ("Kadruj", "win.crop"),
            ("Zmień rozmiar lub pochyl…", "win.resize"),
        ]),
        section(&[
            ("Obróć w prawo", "win.rotate-right"),
            ("Obróć w lewo", "win.rotate-left"),
            ("Odbij w poziomie", "win.flip-h"),
            ("Odbij w pionie", "win.flip-v"),
            ("Odwróć kolory", "win.invert"),
        ]),
    ] {
        m.append_section(None, &s);
    }
    m
}

type Run = fn(&Rc<Win>);

pub fn install(win: &Rc<Win>) {
    let simple: &[(&str, Run)] = &[
        ("new", |w| w.guarded(|w| dialogs::new_image(&w))),
        ("open", |w| w.guarded(|w| w.open_dialog())),
        ("save", |w| {
            let w = w.clone();
            glib::spawn_future_local(async move { w.save(false).await });
        }),
        ("save-as", |w| {
            let w = w.clone();
            glib::spawn_future_local(async move { w.save(true).await });
        }),
        ("print", |w| w.print()),
        ("props", dialogs::properties),
        ("undo", |w| w.edit(|e| e.undo())),
        ("redo", |w| w.edit(|e| e.redo())),
        ("cut", |w| {
            w.copy();
            w.delete();
        }),
        ("copy", |w| w.copy()),
        ("paste", |w| w.paste()),
        ("delete", |w| w.delete()),
        ("select-all", |w| {
            if w.ed.borrow().is_typing() {
                w.edit(|e| e.edit_text(|t, _| t.select_all()));
            } else {
                w.edit(|e| e.select_all());
            }
        }),
        ("copy-to", |w| w.export_selection()),
        ("paste-from", |w| w.paste_from()),
        ("crop", |w| w.edit(|e| e.crop_to_selection())),
        ("zoom-in", |w| w.set_zoom(w.view.step(true), None)),
        ("zoom-out", |w| w.set_zoom(w.view.step(false), None)),
        ("zoom-100", |w| w.set_zoom(1.0, None)),
        ("zoom-fit", |w| {
            w.view.zoom_to_fit();
            w.refresh();
        }),
        ("resize", dialogs::resize),
        ("rotate-right", |w| w.edit(|e| e.turn(Turn::Rotate(1)))),
        ("rotate-left", |w| w.edit(|e| e.turn(Turn::Rotate(3)))),
        ("rotate-180", |w| w.edit(|e| e.turn(Turn::Rotate(2)))),
        ("flip-h", |w| w.edit(|e| e.turn(Turn::FlipH))),
        ("flip-v", |w| w.edit(|e| e.turn(Turn::FlipV))),
        ("invert", |w| w.edit(|e| e.recolor(Bitmap::invert))),
        ("gray", |w| w.edit(|e| e.recolor(Bitmap::grayscale))),
        ("black-white", |w| w.edit(|e| e.recolor(Bitmap::black_white))),
        ("clear", |w| w.edit(|e| e.clear())),
        ("swap-colors", |w| w.edit(|e| e.swap_colors())),
        ("edit-color", |w| w.edit_color(false)),
        ("add-element", |w| {
            w.forget_layer_selection();
            w.edit(|e| e.add_element());
            w.view.area.grab_focus();
        }),
        ("add-layer", |w| {
            w.forget_layer_selection();
            w.edit(|e| e.add_layer());
        }),
        ("split", |w| {
            w.forget_layer_selection();
            w.edit(|e| e.split_selection());
        }),
        ("node-up", |w| w.on_node(|e, n| e.step_node(n, true))),
        ("node-down", |w| w.on_node(|e, n| e.step_node(n, false))),
        ("node-duplicate", |w| w.on_node(|e, n| e.duplicate_node(n))),
        ("node-merge", |w| w.on_node(|e, n| e.merge_down(n))),
        ("node-delete", |w| w.delete_node()),
        ("node-rename", |w| w.rename_node()),
        ("merge-all", |w| w.edit(|e| e.merge_all())),
        ("remove-backdrop", |w| w.edit(|e| e.remove_backdrop())),
        ("shortcuts", dialogs::shortcuts),
        ("about", dialogs::about),
    ];
    for (name, run) in simple {
        let a = gio::SimpleAction::new(name, None);
        let (name, run) = (*name, *run);
        a.connect_activate(clone!(
            #[weak]
            win,
            move |_, _| {
                // Skróty okna głównego wyprzedzają pola tekstowe otwartego okna dialogowego.
                if win.window.visible_dialog().is_some() {
                    win.forward_to_entry(name);
                } else {
                    run(&win);
                }
            }
        ));
        win.window.add_action(&a);
    }

    let c = &win.config;
    let smooth = win.ed.borrow().s.smooth;
    toggle(win, "grid", c.bool("siatka", false), |w, on| {
        w.config.set_bool("siatka", on);
        w.view.grid.set(on);
        w.view.redraw();
        if on && w.view.zoom() < 4.0 {
            w.flash("Siatka pojawia się od powiększenia 400%.");
        }
    });
    toggle(win, "rulers", c.bool("linijki", false), |w, on| {
        w.config.set_bool("linijki", on);
        w.view.show_rulers(on);
    });
    toggle(win, "panels", true, |w, on| {
        w.view.show_panels(on);
        w.show_options();
        w.refresh();
        if !on {
            w.flash("Panele ukryte. Przywróci je klawisz F9.");
        }
    });
    toggle(win, "smooth", smooth, |w, on| {
        w.ed.borrow_mut().s.smooth = on;
        w.view.redraw();
    });
    let separate = win.ed.borrow().s.separate;
    toggle(win, "separate", separate, |w, on| w.ed.borrow_mut().s.separate = on);
    toggle(win, "fill-all", true, |w, on| w.ed.borrow_mut().s.fill_all = on);
    toggle(win, "fill-erase", false, |w, on| w.ed.borrow_mut().s.fill_erase = on);
    // Stan ustawia `refresh`, bo tło zmieniają też okno w kafelku i cofanie.
    let background = gio::SimpleAction::new_stateful("background", Some(glib::VariantTy::STRING), &"biel".to_variant());
    background.connect_activate(clone!(
        #[weak]
        win,
        move |_, v| match v.and_then(|v| v.str()) {
            Some("brak") => win.clear_background(),
            Some("biel") => win.edit(|e| e.set_background(Rgb::WHITE)),
            Some("kolor") => win.edit_background(),
            _ => {}
        }
    ));
    win.window.add_action(&background);
    toggle(win, "layers", win.config.bool("warstwy", true), |w, on| {
        w.config.set_bool("warstwy", on);
        w.panel.root.set_visible(on);
        w.view.layers.set(on);
        w.view.resized();
        w.refresh();
    });
    toggle(win, "transparent", false, |w, on| {
        w.ed.borrow_mut().s.transparent = on;
        w.view.redraw();
    });
    toggle(win, "fullscreen", false, |w, on| w.window.set_fullscreened(on));
    win.window.connect_fullscreened_notify(|w| {
        if let Some(a) = w.lookup_action("fullscreen").and_downcast::<gio::SimpleAction>() {
            a.set_state(&w.is_fullscreen().to_variant());
        }
    });

    let theme = c.text("motyw", "system");
    let a = gio::SimpleAction::new_stateful("theme", Some(glib::VariantTy::STRING), &theme.to_variant());
    apply_theme(&theme);
    a.connect_activate(clone!(
        #[weak]
        win,
        move |a, v| {
            if let Some(t) = v.and_then(|v| v.get::<String>()) {
                a.set_state(&t.to_variant());
                win.config.set_text("motyw", &t);
                apply_theme(&t);
            }
        }
    ));
    win.window.add_action(&a);

    let zoom = gio::SimpleAction::new("zoom-to", Some(glib::VariantTy::DOUBLE));
    zoom.connect_activate(clone!(
        #[weak]
        win,
        move |_, v| {
            if let Some(z) = v.and_then(|v| v.get::<f64>()) {
                win.set_zoom(z, None);
            }
        }
    ));
    win.window.add_action(&zoom);

    let to = gio::SimpleAction::new("move-to-layer", Some(glib::VariantTy::UINT64));
    to.connect_activate(clone!(
        #[weak]
        win,
        move |_, v| {
            if let (Some(l), crate::doc::Node::Element(id)) = (v.and_then(|v| v.get::<u64>()), win.selected_node()) {
                win.edit(|e| e.move_element(id, l, usize::MAX));
            }
        }
    ));
    win.window.add_action(&to);

    let recent = gio::SimpleAction::new("open-recent", Some(glib::VariantTy::STRING));
    recent.connect_activate(clone!(
        #[weak]
        win,
        move |_, v| {
            if let Some(p) = v.and_then(|v| v.get::<String>()).map(PathBuf::from) {
                win.guarded(move |w| w.load_path(&p));
            }
        }
    ));
    win.window.add_action(&recent);
}

fn apply_theme(name: &str) {
    adw::StyleManager::default().set_color_scheme(match name {
        "jasny" => adw::ColorScheme::ForceLight,
        "ciemny" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::Default,
    });
}

/// Akcja przełączana; stan początkowy jest od razu stosowany.
fn toggle(win: &Rc<Win>, name: &str, initial: bool, apply: fn(&Rc<Win>, bool)) {
    let a = gio::SimpleAction::new_stateful(name, None, &initial.to_variant());
    a.connect_change_state(clone!(
        #[weak]
        win,
        move |a, v| {
            if let Some(on) = v.and_then(|v| v.get::<bool>()) {
                a.set_state(&on.to_variant());
                apply(&win, on);
            }
        }
    ));
    win.window.add_action(&a);
    // Linijki są w układzie od razu, więc ich domyślne ukrycie też trzeba zastosować.
    let on_by_default = matches!(name, "smooth" | "panels" | "fill-all" | "layers");
    if initial != on_by_default || name == "rulers" {
        apply(win, initial);
    }
}

impl Win {
    /// Wykonuje zwykłe polecenie edycji w polu tekstowym, które ma fokus.
    fn forward_to_entry(&self, name: &str) {
        let action = match name {
            "cut" => "clipboard.cut",
            "copy" => "clipboard.copy",
            "paste" => "clipboard.paste",
            "select-all" => "selection.select-all",
            "undo" => "text.undo",
            "redo" => "text.redo",
            _ => return,
        };
        if let Some(w) = gtk::prelude::GtkWindowExt::focus(&self.window) {
            w.activate_action(action, None).ok();
        }
    }

    fn clear_background(self: &Rc<Self>) {
        let shown = self.ed.borrow().doc.show_background;
        if shown {
            self.edit(|e| e.toggle_background());
        }
        // Zdjęcie lub logo zasłania cały obraz własnym tłem – bez podpowiedzi
        // wyglądałoby to tak, jakby polecenie nie zadziałało.
        if self.ed.borrow().flatten().is_opaque() {
            let t = adw::Toast::builder().title("Ten obrazek ma własne tło").timeout(8).use_markup(false).build();
            t.set_button_label(Some("Usuń tło"));
            t.set_action_name(Some("win.remove-backdrop"));
            self.toast(t);
        }
    }

    /// Wykonuje polecenie na elemencie lub warstwie wybranej w panelu.
    fn on_node(self: &Rc<Self>, f: fn(&mut crate::editor::Editor, crate::doc::Node)) {
        let n = self.selected_node();
        self.edit(|e| f(e, n));
    }

    pub fn edit_background(self: &Rc<Self>) {
        let win = self.clone();
        glib::spawn_future_local(async move {
            let (r, g, b) = win.ed.borrow().doc.background.unit();
            let d = gtk::ColorDialog::builder().title("Kolor tła").with_alpha(false).modal(true).build();
            let start = gdk::RGBA::new(r as f32, g as f32, b as f32, 1.0);
            if let Ok(c) = d.choose_rgba_future(Some(&win.window), Some(&start)).await {
                let f = |v: f32| (v * 255.0).round() as u8;
                win.edit(|e| e.set_background(Rgb(f(c.red()), f(c.green()), f(c.blue()))));
            }
        });
    }

    /// Zmienia edytor i odświeża okno.
    pub fn edit(self: &Rc<Self>, f: impl FnOnce(&mut crate::editor::Editor)) {
        f(&mut self.ed.borrow_mut());
        self.refresh();
    }

    /// Pyta o niezapisane zmiany, zanim wykona coś, co zastąpi obraz.
    pub fn guarded(self: &Rc<Self>, f: impl FnOnce(Rc<Win>) + 'static) {
        let win = self.clone();
        glib::spawn_future_local(async move {
            if win.confirm_discard().await {
                f(win);
            }
        });
    }

    fn copy(self: &Rc<Self>) {
        let clip = self.window.clipboard();
        let mut ed = self.ed.borrow_mut();
        if ed.is_typing() {
            if let Some(t) = ed.text_mut().filter(|t| !t.selected().is_empty()) {
                clip.set_text(t.selected());
            }
            return;
        }
        let b = ed.copy();
        drop(ed);
        clip.set_texture(&to_texture(&b));
        self.flash(&format!("Skopiowano {} × {} px.", b.w, b.h));
    }

    fn delete(self: &Rc<Self>) {
        let (typing, selected) = (self.ed.borrow().is_typing(), self.ed.borrow().has_selection());
        if typing {
            self.edit(|e| e.edit_text(|t, _| t.insert("")));
        } else if selected {
            self.edit(|e| e.delete_selection());
        } else {
            self.forget_layer_selection();
            self.delete_node();
        }
    }

    fn paste(self: &Rc<Self>) {
        let win = self.clone();
        glib::spawn_future_local(async move {
            let clip = win.window.clipboard();
            if win.ed.borrow().is_typing() {
                if let Ok(Some(t)) = clip.read_text_future().await {
                    win.type_text(&t);
                }
                return;
            }
            if let Ok(Some(t)) = clip.read_texture_future().await {
                win.paste_bitmap(from_texture(&t), "Wklejony obraz");
                return;
            }
            // Plik skopiowany w menedżerze plików też jest dobrym źródłem.
            let files = clip.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT).await;
            let path = files.ok().and_then(|v| v.get::<gdk::FileList>().ok());
            match path.and_then(|l| l.files().first().and_then(|f| f.path())) {
                Some(p) => win.paste_file(&p),
                None => win.flash("W schowku nie ma obrazu."),
            }
        });
    }

    pub fn paste_bitmap(self: &Rc<Self>, b: Bitmap, name: &str) {
        if b.w > crate::bitmap::MAX_SIDE || b.h > crate::bitmap::MAX_SIDE {
            self.error("Nie można wkleić obrazu", "Obraz jest zbyt duży.");
            return;
        }
        let at = self.view.visible_corner();
        self.forget_layer_selection();
        self.edit(|e| e.paste(b, at, name));
    }
}
